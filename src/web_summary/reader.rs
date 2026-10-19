use super::{Summary, Target};
use crate::domain::{Repo, safe_text};
use anyhow::{Result, bail, ensure};
use reqwest::{blocking::Client, cookie::Jar, header, redirect::Policy};
use scraper::{Html, Selector};
use std::{
    collections::BTreeSet,
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use url::Url;
use zeroize::Zeroizing;

const PAGE_LIMIT: usize = 4 * 1024 * 1024;
const RAW_LIMIT: usize = 1024 * 1024;
const TOTAL_LIMIT: usize = 4 * 1024 * 1024;

pub(super) fn raw_url(repo: &Repo, run: u64, path: &str) -> Result<Url> {
    let url = Url::parse("https://github.com")?
        .join(path)
        .map_err(|_| anyhow::anyhow!("Invalid runtime-summary link"))?;
    let prefix = format!("/{repo}/actions/runs/{run}/jobs/");
    let id = url
        .path()
        .strip_prefix(&prefix)
        .and_then(|p| p.strip_suffix("/summary_raw"));
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("github.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && id.is_some_and(|id| !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_digit())
                && id.parse::<u64>().is_ok_and(|n| n > 0)),
        "GitHub returned an unexpected runtime-summary link; nothing was sent to it."
    );
    Ok(url)
}

/// Recognize the authenticated, attempt-qualified page, and consume actual
/// emitted links. Missing markup is a discovery error, not an empty summary.
pub(super) fn discover(repo: &Repo, target: &Target, html: &str) -> Result<Vec<(u64, Url)>> {
    let doc = Html::parse_document(html);
    let selector = |s| Selector::parse(s).expect("static selector");
    let login = doc
        .select(&selector("meta[name='user-login']"))
        .next()
        .and_then(|node| node.value().attr("content"));
    ensure!(
        login.is_some_and(|v| v.eq_ignore_ascii_case(&target.account)),
        "The web session is signed out or uses a different account than gh. Choose the matching browser profile or replace the environment cookie."
    );
    ensure!(
        doc.select(&selector("job-summaries")).count() == 1,
        "GitHub's runtime-summary layout was not recognized. No absence of content can be inferred."
    );
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for item in doc.select(&selector("job-summaries job-summary")) {
        let check = item
            .value()
            .attr("id")
            .and_then(|id| id.strip_prefix("summary-"))
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|id| *id > 0)
            .ok_or_else(|| anyhow::anyhow!("Unrecognized runtime-summary job identity"))?;
        ensure!(seen.insert(check), "Duplicate runtime-summary job identity");
        ensure!(
            target.jobs.iter().any(|(id, _)| *id == check),
            "Runtime-summary jobs do not match the selected run/attempt. Refresh the job listing."
        );
        let links: Vec<_> = item
            .select(&selector("a[href]"))
            .filter_map(|a| a.value().attr("href"))
            .filter(|href| href.contains("summary_raw"))
            .collect();
        ensure!(
            links.len() == 1,
            "Missing or ambiguous raw runtime-summary link"
        );
        result.push((check, raw_url(repo, target.run.id, links[0])?));
        ensure!(
            result.len() <= 32,
            "More than 32 job summaries; this bounded reader cannot load the complete run."
        );
    }
    Ok(result)
}

fn cancelled(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "Summary read cancelled");
    Ok(())
}
fn body(
    response: reqwest::blocking::Response,
    limit: usize,
    cancel: &AtomicBool,
) -> Result<String> {
    ensure!(
        response.content_length().is_none_or(|n| n <= limit as u64),
        "Runtime summary exceeds the bounded read limit"
    );
    let mut response = response.take(limit as u64 + 1);
    let mut bytes = Vec::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        cancelled(cancel)?;
        let n = response
            .read(&mut buffer)
            .map_err(|_| anyhow::anyhow!("Runtime-summary transfer failed"))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
        ensure!(
            bytes.len() <= limit,
            "Runtime summary exceeds the bounded read limit"
        );
    }
    String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("Runtime summary is not valid UTF-8"))
}

/// Client has no public arbitrary-URL method. All requests are fixed github.com
/// HTTPS GETs, redirects disabled, response bodies bounded, cookie jar memory-only.
pub(super) fn fetch(
    repo: &Repo,
    target: &Target,
    secret: Zeroizing<String>,
    cancel: &AtomicBool,
) -> Result<Vec<Summary>> {
    cancelled(cancel)?;
    let origin = Url::parse("https://github.com/")?;
    let jar = Arc::new(Jar::default());
    let header = Zeroizing::new(format!(
        "user_session={}; Secure; HttpOnly; Path=/",
        *secret
    ));
    jar.add_cookie_str(&header, &origin);
    drop(header);
    drop(secret);
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .cookie_provider(jar)
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(8))
        .user_agent("ght/0.1 runtime-summary")
        .build()
        .map_err(|_| anyhow::anyhow!("Could not initialize the GitHub web client"))?;
    let login = client
        .get("https://github.com/login")
        .send()
        .map_err(|_| anyhow::anyhow!("Could not validate the GitHub web session"))?;
    ensure!(
        login.status().as_u16() == 302
            && login
                .headers()
                .get(header::LOCATION)
                .and_then(|h| h.to_str().ok())
                == Some("https://github.com/"),
        "GitHub web session is invalid or requires login/SSO. Sign in again, then reconnect."
    );
    cancelled(cancel)?;
    let page = format!(
        "https://github.com/{repo}/actions/runs/{}/attempts/{}",
        target.run.id, target.run.attempt
    );
    let response = client
        .get(page)
        .header(header::ACCEPT, "text/html")
        .send()
        .map_err(|_| anyhow::anyhow!("Runtime-summary discovery request failed"))?;
    ensure!(
        response.status().as_u16() == 200,
        "GitHub web session cannot read this run/attempt (HTTP {}). This is not proof that its summary is absent.",
        response.status().as_u16()
    );
    let links = discover(repo, target, &body(response, PAGE_LIMIT, cancel)?)?;
    let mut summaries = Vec::new();
    let mut total = 0;
    for (check, url) in links {
        cancelled(cancel)?;
        let response = client
            .get(url)
            .send()
            .map_err(|_| anyhow::anyhow!("Raw runtime-summary request failed"))?;
        if response.status().as_u16() != 200 {
            bail!(
                "Runtime summary became unavailable (HTTP {}). Reconnect or retry; content is not confirmed absent.",
                response.status().as_u16()
            );
        }
        ensure!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|h| h.to_str().ok())
                .is_some_and(|t| t.split(';').next() == Some("text/plain")),
            "GitHub returned an unexpected raw-summary content type"
        );
        let markdown = body(response, RAW_LIMIT, cancel)?;
        total += markdown.len();
        ensure!(
            total <= TOTAL_LIMIT,
            "Run summaries exceed the 4 MiB total read limit"
        );
        let name = target
            .jobs
            .iter()
            .find(|(id, _)| *id == check)
            .unwrap()
            .1
            .clone();
        summaries.push(Summary {
            check,
            name,
            markdown: safe_text(&markdown),
        });
    }
    Ok(summaries)
}
