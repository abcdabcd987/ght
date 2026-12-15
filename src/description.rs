//! PR description images. Only the original source and inert image bytes may
//! cross the snapshot boundary. Rendered GitHub URLs are short-lived read grants.
use crate::domain::PrSummary;
use base64::{Engine, engine::general_purpose::STANDARD};
use scraper::{Html, Selector};
use std::collections::BTreeMap;
use url::Url;

pub const MAX_IMAGES: usize = 8;
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const DEMO_SRC: &str = "cache-read.svg";
pub const DEMO_SVG: &[u8] = include_bytes!("../web/src/cache-read.svg");

pub fn references(body: &str) -> Vec<String> {
    if !body.contains('!') && !body.contains('<') {
        return vec![];
    }
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, pulldown_cmark::Parser::new(body));
    let mut images = Vec::new();
    for src in image_sources(&html).into_iter().filter(|src| {
        upload_id(src).is_some()
            || repository_path(src).is_some()
            || https(src).is_some_and(|url| public_host(&url))
    }) {
        if !images.contains(&src) {
            images.push(src);
            if images.len() == MAX_IMAGES {
                break;
            }
        }
    }
    images
}

pub(crate) fn public_host(url: &Url) -> bool {
    matches!(
        url.host_str(),
        Some(
            "raw.githubusercontent.com"
                | "user-images.githubusercontent.com"
                | "camo.githubusercontent.com"
        )
    )
}

pub(crate) fn repository_path(src: &str) -> Option<&str> {
    let path = src
        .strip_prefix("./")
        .or_else(|| src.strip_prefix('/'))
        .unwrap_or(src);
    (matches!(
        path.rsplit('.').next()?.to_ascii_lowercase().as_str(),
        "svg" | "png" | "webp" | "gif" | "jpeg" | "jpg"
    ) && path.split('/').all(|s| {
        !matches!(s, "" | ".." | ".")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    }))
    .then_some(path)
}

fn image_sources(html: &str) -> Vec<String> {
    let page = Html::parse_fragment(html);
    page.select(&Selector::parse("img[src]").unwrap())
        .filter_map(|i| i.attr("src").map(str::trim))
        .filter(|s| !s.is_empty() && s.len() <= 8192)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn upload_id(src: &str) -> Option<&str> {
    let id = src
        .strip_prefix("https://github.com/user-attachments/assets/")?
        .split(['?', '#'])
        .next()?;
    (id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        }))
    .then_some(id)
}

pub(crate) fn https(src: &str) -> Option<Url> {
    let url = Url::parse(src).ok()?;
    (url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(crate) fn matches_upload(url: &Url, id: &str) -> bool {
    matches!(
        url.host_str(),
        Some("private-user-images.githubusercontent.com" | "user-images.githubusercontent.com")
    ) && url.path().rsplit('/').next().is_some_and(|file| {
        let stem = file.split('.').next().unwrap_or("");
        stem == id || stem.strip_suffix(id).is_some_and(|p| p.ends_with('-'))
    })
}

pub(crate) fn rendered_uploads(pr: &PrSummary, value: &serde_json::Value) -> Vec<Url> {
    let data = &value["data"]["repository"]["pullRequest"];
    if value.get("errors").is_some()
        || data["number"].as_u64() != Some(pr.number)
        || data["headRefOid"].as_str() != Some(&pr.head_sha)
        || data["body"].as_str() != Some(&pr.body)
    {
        return vec![];
    }
    image_sources(data["bodyHTML"].as_str().unwrap_or_default())
        .iter()
        .filter_map(|src| https(src))
        .collect()
}

pub fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(&[255, 216, 255]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    let svg = std::str::from_utf8(bytes).ok()?;
    // Plot generators commonly emit the SVG 1.1 PUBLIC doctype. It is
    // metadata, not permission to parse an entity declaration or load a DTD.
    if svg.contains("<!ENTITY") {
        return None;
    }
    let public_doctype = svg
        .split_once("<!DOCTYPE")
        .and_then(|(_, tail)| tail.split_once('>'))
        .is_some_and(|(d, _)| {
            !d.contains('[') && d.split_whitespace().take(2).eq(["svg", "PUBLIC"])
        });
    let options = roxmltree::ParsingOptions {
        allow_dtd: public_doctype,
        nodes_limit: 50_000,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(svg, options).ok()?;
    doc.root_element()
        .has_tag_name("svg")
        .then_some("image/svg+xml")
}

#[derive(Default)]
pub struct Images(pub(crate) BTreeMap<String, Vec<u8>>);
impl Images {
    pub fn demo() -> Self {
        Self(BTreeMap::from([(DEMO_SRC.to_owned(), DEMO_SVG.to_vec())]))
    }
    pub fn get(&self, src: &str) -> Option<&[u8]> {
        self.0.get(src).map(Vec::as_slice)
    }
    pub(crate) fn embedded(&self, body: &str, mut budget: usize) -> BTreeMap<String, String> {
        let mut data = BTreeMap::new();
        for src in references(body) {
            let Some(bytes) = self.get(&src) else {
                continue;
            };
            let Some(mime) = mime(bytes) else { continue };
            let cost = bytes.len().div_ceil(3) * 4 + 6 * src.len() + 64;
            if cost <= budget {
                data.insert(
                    src,
                    format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
                );
                budget -= cost;
            }
        }
        data
    }
}

#[cfg(test)]
#[path = "../tests/unit/description.rs"]
mod tests;
