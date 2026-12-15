//! One authenticated read of the rendered description, not a browser session
//! or an arbitrary image proxy. CDN requests never inherit gh credentials.
use super::*;
use crate::description::{self, Images, MAX_BYTES, https, matches_upload, upload_id};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::blocking::Client;
use std::{io::Read, sync::atomic::Ordering, time::Instant};
use url::Url;

struct Budget<'a> {
    deadline: Instant,
    api: &'a GhApi,
}

impl Budget<'_> {
    fn timeout(&self) -> Option<Duration> {
        if self.api.cancel.load(Ordering::Relaxed) {
            return None;
        }
        Some(
            self.deadline
                .checked_duration_since(Instant::now())?
                .min(Duration::from_secs(8)),
        )
    }
    fn read(&self, endpoint: &str, query: Option<Value>) -> Option<Value> {
        self.api
            .request_with_timeout(endpoint, query, self.timeout()?)
            .ok()
    }
}

impl GitHub<GhApi> {
    pub fn description_images(&self, pr: &PrSummary) -> Images {
        self.read_description_images(pr, &description::references(&pr.body), |_| {})
    }

    pub(crate) fn read_description_images(
        &self,
        pr: &PrSummary,
        sources: &[String],
        mut ready: impl FnMut(Option<&[u8]>),
    ) -> Images {
        let mut images = Images::default();
        if sources.is_empty()
            || !matches!(
                self.api.host.as_str(),
                "github.com" | "git-agent-proxy.perplexity.ai"
            )
        {
            return images;
        }
        let Ok(client) = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(8))
            .user_agent("ght")
            .build()
        else {
            return images;
        };
        let budget = Budget {
            deadline: Instant::now() + Duration::from_secs(30),
            api: &self.api,
        };
        let rendered = if sources.iter().any(|s| upload_id(s).is_some()) {
            budget.read("graphql", Some(json!({
                "query":"query($owner:String!,$name:String!,$number:Int!) { repository(owner:$owner,name:$name) { pullRequest(number:$number) { number headRefOid body bodyHTML } } }",
                "variables":{"owner":self.repo.owner(),"name":self.repo.name(),"number":pr.number}
            }))).map(|data|description::rendered_uploads(pr,&data)).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut remaining = 12 * 1024 * 1024;
        for src in sources {
            if budget.timeout().is_none() || remaining == 0 {
                break;
            }
            let bytes = if let Some(id) = upload_id(src) {
                // Match the asset UUID, never HTML order, title, or alt text.
                let signed = rendered.iter().find(|u| matches_upload(u, id));
                signed
                    .and_then(|url| fetch(&client, &budget, url.clone(), Some(id)))
                    .or_else(|| {
                        fetch(
                            &client,
                            &budget,
                            https(&format!("https://github.com/user-attachments/assets/{id}"))?,
                            Some(id),
                        )
                    })
            } else if let Some(url) = https(src).filter(description::public_host) {
                fetch(&client, &budget, url, None)
            } else {
                self.repository_image(pr, src, &budget)
            };
            if let Some(bytes) = bytes
                && bytes.len() <= remaining
                && description::mime(&bytes).is_some()
            {
                remaining -= bytes.len();
                ready(Some(&bytes));
                images.0.insert(src.clone(), bytes);
            } else {
                ready(None);
            }
        }
        images
    }

    fn repository_image(&self, pr: &PrSummary, src: &str, budget: &Budget<'_>) -> Option<Vec<u8>> {
        let path = description::repository_path(src)?;
        if pr.head_sha.len() != 40 || !pr.head_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let file = budget.read(
            &self.endpoint(&format!("contents/{path}?ref={}", pr.head_sha)),
            None,
        )?;
        if file["type"] != "file"
            || file["path"] != path
            || file["size"].as_u64()? > MAX_BYTES as u64
        {
            return None;
        }
        let file = if file["encoding"] == "none" {
            let sha = file["sha"].as_str()?;
            if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let blob = budget.read(&self.endpoint(&format!("git/blobs/{sha}")), None)?;
            if blob["sha"] != sha || blob["size"] != file["size"] {
                return None;
            }
            blob
        } else {
            file
        };
        if file["encoding"] != "base64" {
            return None;
        }
        STANDARD
            .decode(file["content"].as_str()?.replace('\n', ""))
            .ok()
    }
}

fn fetch(client: &Client, budget: &Budget<'_>, url: Url, upload: Option<&str>) -> Option<Vec<u8>> {
    let mut response = client
        .get(url.clone())
        .timeout(budget.timeout()?)
        .send()
        .ok()?;
    if response.status().is_redirection() {
        let id = upload?;
        if url.host_str() != Some("github.com") {
            return None;
        }
        let next = https(response.headers().get("location")?.to_str().ok()?)?;
        if !matches_upload(&next, id) {
            return None;
        }
        response = client.get(next).timeout(budget.timeout()?).send().ok()?;
    }
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|n| n > MAX_BYTES as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_BYTES).then_some(bytes)
}
