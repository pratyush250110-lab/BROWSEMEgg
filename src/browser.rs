use crate::model::{BlockKind, BrowserPage, PageLink, TextBlock};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use scraper::{Html, Selector};
use std::time::Duration;
use url::Url;

const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_BLOCKS: usize = 180;
const MAX_LINKS: usize = 100;

pub fn build_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("BROWSEMEgg/0.1 (lightweight Rust browser)")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(2)
        .build()
        .expect("failed to initialize the HTTP client")
}

pub async fn fetch_page(
    client: reqwest::Client,
    address: String,
) -> Result<BrowserPage, String> {
    let mut response = client
        .get(&address)
        .header(ACCEPT, "text/html, text/plain;q=0.9")
        .send()
        .await
        .map_err(|error| format!("Could not connect: {error}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!("The website returned HTTP {status}"));
    }

    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if !content_type.is_empty()
        && !content_type.contains("text/html")
        && !content_type.contains("text/plain")
        && !content_type.contains("application/xhtml+xml")
    {
        return Err(format!(
            "This lightweight engine cannot display '{content_type}'. Use Download for files."
        ));
    }

    let mut body = Vec::with_capacity(64 * 1024);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Page download failed: {error}"))?
    {
        if body.len() + chunk.len() > MAX_PAGE_BYTES {
            return Err("Page is larger than the 2 MiB text-mode limit.".to_owned());
        }
        body.extend_from_slice(&chunk);
    }

    let final_url = response.url().clone();
    let source = String::from_utf8_lossy(&body);

    if content_type.contains("text/plain") {
        return Ok(parse_plain_text(final_url, &source));
    }

    Ok(parse_html(final_url, &source))
}

fn parse_plain_text(url: Url, source: &str) -> BrowserPage {
    let blocks = source
        .lines()
        .filter_map(|line| {
            let text = clean_text(line);
            if text.is_empty() {
                None
            } else {
                Some(TextBlock {
                    kind: BlockKind::Paragraph,
                    text: text.chars().take(4_000).collect(),
                })
            }
        })
        .take(MAX_BLOCKS)
        .collect();

    BrowserPage {
        title: url.host_str().unwrap_or("Text page").to_owned(),
        url: url.to_string(),
        blocks,
        links: Vec::new(),
    }
}

fn parse_html(url: Url, source: &str) -> BrowserPage {
    let document = Html::parse_document(source);
    let title_selector = Selector::parse("title").expect("valid title selector");
    let block_selector =
        Selector::parse("h1, h2, h3, h4, p, li, pre, blockquote")
            .expect("valid content selector");
    let link_selector = Selector::parse("a[href]").expect("valid link selector");

    let title = document
        .select(&title_selector)
        .next()
        .map(|element| clean_text(&element.text().collect::<Vec<_>>().join(" ")))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| url.host_str().unwrap_or("Untitled page").to_owned());

    let mut blocks = Vec::new();
    for element in document.select(&block_selector).take(MAX_BLOCKS) {
        let text = clean_text(&element.text().collect::<Vec<_>>().join(" "));
        if text.is_empty() {
            continue;
        }

        let kind = match element.value().name() {
            "h1" => BlockKind::Heading1,
            "h2" => BlockKind::Heading2,
            "h3" | "h4" => BlockKind::Heading3,
            "li" => BlockKind::ListItem,
            "pre" => BlockKind::Code,
            "blockquote" => BlockKind::Quote,
            _ => BlockKind::Paragraph,
        };

        blocks.push(TextBlock {
            kind,
            text: text.chars().take(6_000).collect(),
        });
    }

    let mut links: Vec<PageLink> = Vec::new();
    for element in document.select(&link_selector).take(MAX_LINKS * 3) {
        let Some(href) = element.value().attr("href") else {
            continue;
        };
        let Ok(destination) = url.join(href) else {
            continue;
        };
        if !matches!(destination.scheme(), "http" | "https") {
            continue;
        }

        let text = clean_text(&element.text().collect::<Vec<_>>().join(" "));
        if text.is_empty() {
            continue;
        }

        let destination = destination.to_string();
        if links.iter().any(|link| link.url == destination) {
            continue;
        }
        links.push(PageLink {
            text: text.chars().take(180).collect(),
            url: destination,
        });
        if links.len() >= MAX_LINKS {
            break;
        }
    }

    BrowserPage {
        url: url.to_string(),
        title,
        blocks,
        links,
    }
}

fn clean_text(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}
