//! Public-web lookup from this computer: Wikipedia in the question's
//! language, the search service chosen in Settings, and fetching a page as
//! markdown. Requests reach public addresses only, except the person's own
//! SearXNG server.

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use readabilityrs::{markdown::MarkdownOptions, Readability, ReadabilityOptions};
use reqwest::header::{HeaderValue, ACCEPT, CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use reqwest::{Method, Request};
use serde_json::{json, Value};
use url::{Host, Origin, Position, Url};

use super::{clip_label, ToolOutcome};
use crate::chat::guess_message_lang;
use crate::i18n::AppLocale;
use crate::settings::WebSearch;

const USER_AGENT: &str = concat!(
    "Rebost/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Frontierz-AI/Rebost; info-rebost-app@frontierz.com)"
);

const SEARCH_MAX_CHARS: usize = 6_000;
const PAGE_MAX_CHARS: usize = 8_000;
const HTML_MAX_BYTES: usize = 1_500_000;
const SEARCH_BODY_MAX: usize = 400_000;
const HITS: usize = 5;
const FETCH_HOPS: usize = 5;
const STOPPED: &str = "The lookup was stopped.";
const NOT_ALLOWED: &str = "That URL is not allowed.";

/// A web search planned before it is approved, so the approval names every
/// host the query goes to and the lookup sends exactly that.
pub(super) struct Lookup {
    pub query: String,
    asks: Vec<(Source, Request)>,
}

impl Lookup {
    pub(super) fn plan(query: &str, lang: AppLocale, search: &WebSearch) -> Result<Self, String> {
        let query = query.trim();
        if query.chars().count() < 2 {
            return Err("Write a search query for the public web.".into());
        }
        let mut asks: Vec<(Source, Request)> = editions(lang)
            .into_iter()
            .map(|edition| (Source::Wikipedia, wikipedia_request(edition, query)))
            .collect();
        asks.push(match search {
            WebSearch::You => (Source::You, you_request(query)),
            WebSearch::Brave { key } => (Source::Brave, brave_request(query, key)?),
            WebSearch::Searxng { url } => (Source::Searxng, searxng_request(url, query)?),
        });
        Ok(Self {
            query: query.into(),
            asks,
        })
    }

    /// Where the query goes, as host or host:port.
    pub(super) fn hosts(&self) -> Vec<&str> {
        self.asks
            .iter()
            .map(|(_, request)| &request.url()[Position::BeforeHost..Position::AfterPort])
            .collect()
    }

    pub(super) async fn run(self, cancel: &AtomicBool) -> String {
        let asks = self
            .asks
            .into_iter()
            .map(|(source, request)| source.ask(request, cancel));
        // A stop can also end every request first, as failures.
        match stoppable(cancel, futures_util::future::join_all(asks)).await {
            Ok(parts) if !cancel.load(Ordering::Relaxed) => combine_lookup(parts),
            _ => STOPPED.into(),
        }
    }
}

#[derive(Clone, Copy)]
enum Source {
    Wikipedia,
    You,
    Brave,
    Searxng,
}

impl Source {
    /// The heading of this source's results in the notes the model reads.
    fn label(self, url: &Url) -> String {
        match self {
            Self::Wikipedia => format!("Wikipedia ({})", url.host_str().unwrap_or_default()),
            Self::You => "You.com".into(),
            Self::Brave => "Brave Search".into(),
            Self::Searxng => "SearXNG".into(),
        }
    }

    async fn ask(
        self,
        request: Request,
        cancel: &AtomicBool,
    ) -> (String, Result<Vec<Hit>, String>) {
        let url = request.url().clone();
        (self.label(&url), self.hits(request, &url, cancel).await)
    }

    async fn hits(
        self,
        request: Request,
        url: &Url,
        cancel: &AtomicBool,
    ) -> Result<Vec<Hit>, String> {
        // The person's own SearXNG server may be on their network: its
        // origin, and nothing else, skips the public-address check.
        let private_ok = matches!(self, Self::Searxng).then(|| url.origin());
        let response = send(request, private_ok.as_ref(), cancel).await?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
        let body = read_limited(response, SEARCH_BODY_MAX, cancel).await?;
        match self {
            Self::Wikipedia => Ok(wikipedia_hits(url, &parse_json(&body)?)),
            Self::You => you_hits(&String::from_utf8_lossy(&body)),
            Self::Brave => Ok(hits_at(&parse_json(&body)?, "/web/results", "description")),
            Self::Searxng => Ok(hits_at(&parse_json(&body)?, "/results", "content")),
        }
    }
}

/// The language of a question, whose Wikipedia a lookup asks first: Japanese
/// and Greek by their script, the languages message search knows by their
/// common words, any other as the interface language.
pub(crate) fn question_lang(text: &str, interface: AppLocale) -> AppLocale {
    let letters = || text.chars().filter(|c| c.is_alphabetic());
    if letters().any(|c| matches!(c, '\u{3040}'..='\u{30ff}')) {
        return AppLocale::Ja;
    }
    let greek = letters()
        .filter(|c| matches!(c, '\u{0370}'..='\u{03ff}'))
        .count();
    if greek * 2 > letters().count() {
        return AppLocale::El;
    }
    guess_message_lang(text).map_or(interface, crate::i18n::negotiate)
}

/// Wikipedia editions a lookup asks: the question's language, then English,
/// the largest, which also finds queries the model wrote in English.
fn editions(lang: AppLocale) -> Vec<AppLocale> {
    let mut editions = vec![lang, AppLocale::En];
    editions.dedup();
    editions
}

/// The host comes from the closed list of interface languages, never from
/// text in the question.
fn wikipedia_request(edition: AppLocale, query: &str) -> Request {
    let code = match edition {
        AppLocale::Nb => "no",
        other => other.as_str(),
    };
    let mut url =
        Url::parse(&format!("https://{code}.wikipedia.org/w/api.php")).expect("Wikipedia address");
    url.query_pairs_mut().extend_pairs([
        ("action", "query"),
        ("list", "search"),
        ("srsearch", query),
        ("srlimit", HITS.to_string().as_str()),
        ("srnamespace", "0"),
        ("srprop", "snippet"),
        ("format", "json"),
        ("utf8", "1"),
    ]);
    get(url, "application/json")
}

fn you_request(query: &str) -> Request {
    let call = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "you-search",
            "arguments": { "query": query, "count": HITS }
        }
    });
    let url = Url::parse("https://api.you.com/mcp/free").expect("You.com address");
    let mut request = Request::new(Method::POST, url);
    let headers = request.headers_mut();
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/json, text/event-stream"),
    );
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    *request.body_mut() = Some(call.to_string().into());
    request
}

fn brave_request(query: &str, key: &str) -> Result<Request, String> {
    let mut url =
        Url::parse("https://api.search.brave.com/res/v1/web/search").expect("Brave address");
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("count", &HITS.to_string());
    let mut key = HeaderValue::from_str(key)
        .map_err(|_| "The Brave Search key in Settings is not valid.".to_string())?;
    key.set_sensitive(true);
    let mut request = get(url, "application/json");
    request.headers_mut().insert("x-subscription-token", key);
    Ok(request)
}

fn searxng_request(base: &str, query: &str) -> Result<Request, String> {
    let invalid = || "The SearXNG address in Settings is not valid.".to_string();
    let mut url = Url::parse(base).map_err(|_| invalid())?;
    url.path_segments_mut()
        .map_err(|()| invalid())?
        .pop_if_empty()
        .push("search");
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("format", "json");
    Ok(get(url, "application/json"))
}

fn get(url: Url, accept: &'static str) -> Request {
    let mut request = Request::new(Method::GET, url);
    request
        .headers_mut()
        .insert(ACCEPT, HeaderValue::from_static(accept));
    request
}

pub(super) async fn read_web_page(raw_url: &str, cancel: &AtomicBool) -> ToolOutcome {
    let raw = raw_url.trim();
    if raw.is_empty() {
        return ToolOutcome::reply("Need a web page URL.");
    }
    if cancel.load(Ordering::Relaxed) {
        return ToolOutcome::reply(STOPPED);
    }
    match fetch_markdown(raw, cancel).await {
        Ok(text) => ToolOutcome::reply(text),
        Err(message) => ToolOutcome::reply(message),
    }
}

async fn stoppable<T>(cancel: &AtomicBool, fut: impl Future<Output = T>) -> Result<T, String> {
    tokio::select! {
        _ = wait_cancelled(cancel) => Err(STOPPED.into()),
        result = fut => Ok(result),
    }
}

async fn wait_cancelled(cancel: &AtomicBool) {
    while !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

struct Hit {
    title: String,
    url: String,
    blurb: String,
}

fn combine_lookup(parts: Vec<(String, Result<Vec<Hit>, String>)>) -> String {
    let mut body = String::from("# Online lookup\n");
    let mut any_ok = false;
    let mut any_content = false;
    let mut failed = Vec::new();
    for (label, result) in parts {
        match result {
            Ok(hits) => {
                any_ok = true;
                if hits.is_empty() {
                    continue;
                }
                any_content = true;
                body.push_str(&crate::limits::clip_chars(
                    &format!("\n## {label}\n{}", format_hits(&hits)),
                    SEARCH_MAX_CHARS / 3,
                ));
            }
            Err(error) => {
                log::warn!("search_web {label}: {error}");
                failed.push(label);
            }
        }
    }
    if !any_ok {
        return "None of the online sources could be reached. Answer from what you have.".into();
    }
    if !any_content {
        let mut msg = "Online lookup found nothing useful. Answer from what you have.".to_string();
        if !failed.is_empty() {
            msg.push_str(&format!(" Unreachable: {}.", failed.join(", ")));
        }
        return msg;
    }
    if !failed.is_empty() {
        body.push_str(&format!("\nUnreachable: {}.\n", failed.join(", ")));
    }
    body.push_str(
        "\nThese are public web notes, not Shelf sources. Do not cite them as [S1]. \
Name the site or page title in prose.\n",
    );
    crate::limits::clip_chars(&body, SEARCH_MAX_CHARS)
}

fn format_hits(hits: &[Hit]) -> String {
    let mut out = String::new();
    for hit in hits {
        out.push_str(&format!("- **{}** — {}\n", hit.title, hit.url));
        if !hit.blurb.is_empty() {
            out.push_str(&format!("  {}\n", hit.blurb));
        }
    }
    out
}

/// Up to [`HITS`] results from the array at `pointer`, skipping any without
/// a title or a link.
fn hits_from(json: &Value, pointer: &str, hit: impl Fn(&Value) -> Option<Hit>) -> Vec<Hit> {
    json.pointer(pointer)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(hit)
        .filter(|hit| !hit.title.is_empty() && !hit.url.is_empty())
        .take(HITS)
        .collect()
}

/// Results with `title`, `url` and a snippet under `blurb`.
fn hits_at(json: &Value, pointer: &str, blurb: &str) -> Vec<Hit> {
    hits_from(json, pointer, |item| {
        Some(Hit {
            title: text(item, "title"),
            url: text(item, "url"),
            blurb: text(item, blurb),
        })
    })
}

/// Search results link to articles on the edition that was asked.
fn wikipedia_hits(api: &Url, json: &Value) -> Vec<Hit> {
    hits_from(json, "/query/search", |item| {
        let title = text(item, "title");
        let mut url = api.clone();
        url.set_query(None);
        url.path_segments_mut()
            .ok()?
            .clear()
            .extend(["wiki", &title.replace(' ', "_")]);
        Some(Hit {
            url: url.into(),
            blurb: text(item, "snippet"),
            title,
        })
    })
}

fn you_hits(body: &str) -> Result<Vec<Hit>, String> {
    let rpc = parse_mcp_sse(body).ok_or("empty reply")?;
    if let Some(message) = rpc.pointer("/error/message").and_then(Value::as_str) {
        return Err(message.into());
    }
    let text = rpc
        .pointer("/result/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // Refusals, such as a rate limit, come back as the text of an error result.
    if rpc.pointer("/result/isError") == Some(&Value::Bool(true)) {
        return Err(text.into());
    }
    let payload: Value = serde_json::from_str(text).map_err(|_| "bad reply")?;
    Ok(hits_at(&payload, "/results/web", "description"))
}

fn text(item: &Value, field: &str) -> String {
    item.get(field)
        .and_then(Value::as_str)
        .map(strip_tags)
        .unwrap_or_default()
}

fn parse_json(body: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(body).map_err(|_| "bad reply".into())
}

fn parse_mcp_sse(body: &str) -> Option<Value> {
    let trimmed = body.trim();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed).ok();
    }
    let mut found = None;
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(data) {
            if value.get("result").is_some() || value.get("error").is_some() {
                found = Some(value);
            }
        }
    }
    found
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_basic_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_basic_entities(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

async fn fetch_markdown(raw: &str, cancel: &AtomicBool) -> Result<String, String> {
    let mut current = parse_public_url(raw)?;
    for _ in 0..FETCH_HOPS {
        let request = get(
            current.clone(),
            "text/html,application/xhtml+xml;q=0.9,text/plain;q=0.8",
        );
        let response = send(request, None, cancel).await?;
        let status = response.status();
        if status.is_redirection() {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|loc| current.join(loc).ok())
                .ok_or_else(|| "That page redirected somewhere Rebost cannot open.".to_string())?;
            current = parse_public_url(next.as_str())?;
            continue;
        }
        if !status.is_success() {
            return Err(format!("That page returned HTTP {}.", status.as_u16()));
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_ascii_lowercase();
        if content_type.contains("json")
            || content_type.contains("pdf")
            || content_type.contains("image/")
            || content_type.contains("audio/")
            || content_type.contains("video/")
            || content_type.contains("octet-stream")
        {
            return Err("That URL is not a web page Rebost can read.".into());
        }
        let bytes = read_limited(response, HTML_MAX_BYTES, cancel).await?;
        let html = String::from_utf8_lossy(&bytes);
        let markdown = html_to_markdown(current.as_str(), &html);
        if markdown.trim().is_empty() {
            return Err("That page had no readable text.".into());
        }
        let host = current.host_str().unwrap_or("page");
        let mut out = format!("# Page: {host}\nURL: {current}\n\n{markdown}\n");
        out.push_str(
            "\nThis is a public web page, not a Shelf source. Do not cite it as [S1]. \
Name the page in prose.\n",
        );
        return Ok(crate::limits::clip_chars(&out, PAGE_MAX_CHARS));
    }
    Err("That page redirected too many times.".into())
}

fn html_to_markdown(page_url: &str, html: &str) -> String {
    let options = ReadabilityOptions::builder()
        .output_markdown(true)
        .char_threshold(80)
        .sanitize_content(true)
        .build();
    if let Ok(parser) = Readability::new(html, Some(page_url), Some(options)) {
        if let Some(article) = parser.parse() {
            let mut md = article.markdown_content.unwrap_or_default();
            if md.trim().is_empty() {
                md = article.text_content.unwrap_or_default();
            }
            let title = article.title.unwrap_or_default();
            if !title.is_empty() && !md.contains(&title) {
                md = format!("# {title}\n\n{md}");
            }
            return strip_data_urls(&md);
        }
    }
    let fallback = readabilityrs::markdown::html_to_markdown(
        html,
        &MarkdownOptions {
            sanitize_urls: true,
            ..MarkdownOptions::default()
        },
    );
    strip_data_urls(&fallback)
}

fn strip_data_urls(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(start) = rest.find("](data:") {
        out.push_str(&rest[..start]);
        out.push_str("](");
        rest = &rest[start + 2..];
        if let Some(end) = rest.find(')') {
            rest = &rest[end..];
        } else {
            break;
        }
    }
    out.push_str(rest);
    out
}

pub(super) fn page_label(raw_url: &str) -> Option<String> {
    let url = parse_public_url(raw_url).ok()?;
    let host = url.host_str()?.trim();
    if host.is_empty() {
        None
    } else {
        Some(clip_label(host))
    }
}

fn parse_public_url(raw: &str) -> Result<Url, String> {
    let candidate = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    let url = Url::parse(&candidate).map_err(|_| "That is not a valid URL.".to_string())?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("Only http and https pages can be opened.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(NOT_ALLOWED.into());
    }
    let port_ok = match url.port() {
        None => true,
        Some(80) if url.scheme() == "http" => true,
        Some(443) if url.scheme() == "https" => true,
        _ => false,
    };
    if !port_ok {
        return Err(NOT_ALLOWED.into());
    }
    Ok(url)
}

/// Sends `request` only to addresses checked to be public, or to the origin
/// `private_ok`. The connection goes to the addresses that were checked, so
/// DNS can't change between check and connect, and redirects are not
/// followed.
async fn send(
    request: Request,
    private_ok: Option<&Origin>,
    cancel: &AtomicBool,
) -> Result<reqwest::Response, String> {
    let addrs = stoppable(cancel, checked_addrs(request.url(), private_ok)).await??;
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .redirect(Policy::none())
        .resolve_to_addrs(request.url().host_str().unwrap_or_default(), &addrs)
        .build()
        .map_err(|_| "unreachable".to_string())?;
    stoppable(cancel, client.execute(request))
        .await?
        .map_err(net_err)
}

async fn checked_addrs(url: &Url, private_ok: Option<&Origin>) -> Result<Vec<SocketAddr>, String> {
    let open = private_ok == Some(&url.origin());
    let port = url.port_or_known_default().ok_or(NOT_ALLOWED)?;
    let addrs: Vec<SocketAddr> = match url.host().ok_or(NOT_ALLOWED)? {
        Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
        Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
        Host::Domain(name) if !open && is_private_name(name) => return Err(NOT_ALLOWED.into()),
        Host::Domain(name) => tokio::net::lookup_host((name, port))
            .await
            .map_err(|_| "unreachable".to_string())?
            .collect(),
    };
    if addrs.is_empty() {
        return Err("unreachable".into());
    }
    if !open && addrs.iter().any(|addr| is_blocked_ip(addr.ip())) {
        return Err(NOT_ALLOWED.into());
    }
    Ok(addrs)
}

fn is_private_name(name: &str) -> bool {
    name == "localhost"
        || [".localhost", ".local", ".internal"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || v.is_documentation()
                || v.octets()[0] == 0
                || (v.octets()[0] == 100 && v.octets()[1] & 0b1100_0000 == 64)
        }
        IpAddr::V6(v) => {
            if let Some(mapped) = v.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(mapped));
            }
            v.is_loopback()
                || v.is_unique_local()
                || v.is_unicast_link_local()
                || v.is_unspecified()
                || v.is_multicast()
        }
    }
}

async fn read_limited(
    response: reqwest::Response,
    max_bytes: usize,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|n| n as usize > max_bytes)
    {
        return Err("That reply was too large.".into());
    }
    let mut out = Vec::new();
    let mut stream = response.bytes_stream();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        let Some(chunk) = stream.next().await else {
            break;
        };
        let chunk = chunk.map_err(net_err)?;
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err("That reply was too large.".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn net_err(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "timed out".into()
    } else {
        "unreachable".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(title: &str) -> Hit {
        Hit {
            title: title.into(),
            url: format!("https://fr.wikipedia.org/wiki/{title}"),
            blurb: String::new(),
        }
    }

    #[test]
    fn question_language_comes_from_the_question_then_the_interface() {
        let lang = |text| question_lang(text, AppLocale::Fi);
        assert_eq!(lang("Quina és la població de Girona?"), AppLocale::Ca);
        assert_eq!(
            lang("¿Qué dice la ley de protección de datos?"),
            AppLocale::Es
        );
        assert_eq!(lang("What is the population of Girona?"), AppLocale::En);
        assert_eq!(lang("日本の首都はどこですか"), AppLocale::Ja);
        assert_eq!(lang("Ποια είναι η πρωτεύουσα της Ελλάδας;"), AppLocale::El);
        assert_eq!(lang("Suomen pääkaupunki"), AppLocale::Fi);
        assert_eq!(
            question_lang("What does π mean?", AppLocale::De),
            AppLocale::De
        );
    }

    #[test]
    fn wikipedia_follows_the_question_and_keeps_english_second() {
        assert_eq!(editions(AppLocale::Ca), [AppLocale::Ca, AppLocale::En]);
        assert_eq!(editions(AppLocale::En), [AppLocale::En]);
        let lookup =
            Lookup::plan(" teoria de la relativitat ", AppLocale::Ca, &WebSearch::You).unwrap();
        assert_eq!(lookup.query, "teoria de la relativitat");
        assert_eq!(
            lookup.hosts(),
            ["ca.wikipedia.org", "en.wikipedia.org", "api.you.com"]
        );
        let api = lookup.asks[0].1.url();
        assert_eq!(api.path(), "/w/api.php");
        assert!(api
            .query_pairs()
            .any(|(key, value)| key == "srsearch" && value == "teoria de la relativitat"));
    }

    #[test]
    fn wikipedia_hosts_come_from_the_language_list() {
        let host = |lang| {
            Lookup::plan("query", lang, &WebSearch::You)
                .unwrap()
                .hosts()[0]
                .to_string()
        };
        assert_eq!(host(AppLocale::Nb), "no.wikipedia.org");
        assert_eq!(host(AppLocale::Ja), "ja.wikipedia.org");
        assert_eq!(host(AppLocale::El), "el.wikipedia.org");
    }

    #[test]
    fn short_queries_are_not_planned() {
        assert!(Lookup::plan(" a ", AppLocale::En, &WebSearch::You).is_err());
    }

    #[test]
    fn you_com_request_is_an_mcp_tool_call() {
        let request = you_request("paris weather");
        assert_eq!(request.method(), Method::POST);
        assert_eq!(request.url().as_str(), "https://api.you.com/mcp/free");
        assert_eq!(
            request.headers()[ACCEPT],
            "application/json, text/event-stream"
        );
        let body = request.body().and_then(reqwest::Body::as_bytes).unwrap();
        let call: Value = serde_json::from_slice(body).unwrap();
        assert_eq!(call["method"], "tools/call");
        assert_eq!(
            call["params"]["arguments"],
            json!({ "query": "paris weather", "count": 5 })
        );
    }

    #[test]
    fn brave_request_carries_the_key_only_in_its_header() {
        let search = WebSearch::Brave {
            key: "BSA-secret".into(),
        };
        let lookup = Lookup::plan("rust ownership", AppLocale::En, &search).unwrap();
        assert_eq!(lookup.hosts(), ["en.wikipedia.org", "api.search.brave.com"]);
        let request = &lookup.asks[1].1;
        assert_eq!(request.method(), Method::GET);
        assert_eq!(
            request.url().as_str(),
            "https://api.search.brave.com/res/v1/web/search?q=rust+ownership&count=5"
        );
        let key = &request.headers()["x-subscription-token"];
        assert_eq!(key, "BSA-secret");
        assert!(key.is_sensitive());
        assert!(!format!("{request:?}").contains("BSA-secret"));
    }

    #[test]
    fn searxng_request_goes_to_the_configured_server() {
        let search = WebSearch::Searxng {
            url: "http://192.168.1.20:8888/searx/".into(),
        };
        let lookup = Lookup::plan("rust", AppLocale::En, &search).unwrap();
        assert_eq!(lookup.hosts(), ["en.wikipedia.org", "192.168.1.20:8888"]);
        assert_eq!(
            lookup.asks[1].1.url().as_str(),
            "http://192.168.1.20:8888/searx/search?q=rust&format=json"
        );
        let bare = searxng_request("https://searx.example.org", "rust").unwrap();
        assert_eq!(
            bare.url().as_str(),
            "https://searx.example.org/search?q=rust&format=json"
        );
    }

    #[test]
    fn wikipedia_hits_link_to_the_edition_asked() {
        let api = Url::parse("https://ca.wikipedia.org/w/api.php?action=query").unwrap();
        let hits = wikipedia_hits(
            &api,
            &json!({ "query": { "search": [{
                "title": "Sagrada Família",
                "snippet": "Basílica de <span class=\"searchmatch\">Barcelona</span>."
            }] } }),
        );
        assert_eq!(
            hits[0].url,
            "https://ca.wikipedia.org/wiki/Sagrada_Fam%C3%ADlia"
        );
        assert_eq!(hits[0].blurb, "Basílica de Barcelona.");
    }

    #[test]
    fn brave_and_searxng_results_become_hits() {
        let brave = hits_at(
            &json!({ "web": { "results": [{
                "title": "Rust",
                "url": "https://www.rust-lang.org/",
                "description": "A <strong>language</strong> empowering everyone."
            }] } }),
            "/web/results",
            "description",
        );
        assert_eq!(brave[0].blurb, "A language empowering everyone.");
        let searxng = hits_at(
            &json!({ "results": [
                { "title": "Rust", "url": "https://www.rust-lang.org/", "content": "Fast." },
                { "title": "", "url": "https://example.com/" }
            ] }),
            "/results",
            "content",
        );
        assert_eq!(searxng.len(), 1);
        assert_eq!(
            format_hits(&searxng),
            "- **Rust** — https://www.rust-lang.org/\n  Fast.\n"
        );
    }

    #[test]
    fn you_com_mcp_sse_json_payload() {
        let sse = concat!(
            "event: message\n",
            "data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\"}\n\n",
            "event: message\n",
            r#"data: {"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"results\":{\"web\":[{\"title\":\"Example Domain\",\"url\":\"https://example.com\",\"description\":\"Example blurb\",\"snippets\":[\"skip me\"]}]}}"}]}}"#,
            "\n\n"
        );
        let hits = you_hits(sse).unwrap();
        assert_eq!(hits[0].title, "Example Domain");
        assert_eq!(hits[0].url, "https://example.com");
        assert_eq!(hits[0].blurb, "Example blurb");
        let limited = r#"data: {"result":{"content":[{"type":"text","text":"Error: Rate limited by You.com API."}],"isError":true},"jsonrpc":"2.0","id":1}"#;
        assert_eq!(
            you_hits(limited).err().as_deref(),
            Some("Error: Rate limited by You.com API.")
        );
    }

    #[test]
    fn notes_name_the_source_that_answered() {
        let text = combine_lookup(vec![
            (
                "Wikipedia (fr.wikipedia.org)".into(),
                Ok(vec![hit("Paris")]),
            ),
            ("Wikipedia (en.wikipedia.org)".into(), Ok(Vec::new())),
            ("Brave Search".into(), Err("HTTP 401".into())),
        ]);
        assert!(text.contains("## Wikipedia (fr.wikipedia.org)\n- **Paris**"));
        assert!(!text.contains("en.wikipedia.org"));
        assert!(text.contains("Unreachable: Brave Search."));
        assert!(text.contains("Do not cite them as [S1]"));
    }

    #[test]
    fn combine_all_down_is_a_clear_miss() {
        let text = combine_lookup(vec![
            ("Wikipedia (en.wikipedia.org)".into(), Err("down".into())),
            ("You.com".into(), Err("down".into())),
        ]);
        assert!(text.contains("None of the online sources could be reached"));
    }

    #[test]
    fn combine_empty_hits_is_a_clear_miss() {
        let text = combine_lookup(vec![
            ("Wikipedia (en.wikipedia.org)".into(), Ok(Vec::new())),
            ("You.com".into(), Err("down".into())),
        ]);
        assert!(text.contains("Online lookup found nothing useful"));
        assert!(text.contains("Unreachable: You.com."));
    }

    #[tokio::test]
    async fn loopback_and_metadata_hosts_are_refused() {
        for raw in [
            "http://127.0.0.1/secret",
            "https://[::1]/",
            "http://169.254.169.254/latest/meta-data/",
            "http://localhost/",
            "http://printer.local/",
        ] {
            let url = Url::parse(raw).unwrap();
            assert_eq!(
                checked_addrs(&url, None).await.unwrap_err(),
                NOT_ALLOWED,
                "{raw}"
            );
        }
    }

    #[tokio::test]
    async fn only_the_configured_searxng_origin_skips_the_check() {
        let searxng = Url::parse("http://localhost:8888/searx/").unwrap().origin();
        for (raw, allowed) in [
            ("http://localhost:8888/searx/search?q=rust", true),
            ("http://localhost:8889/", false),
            ("https://localhost:8888/", false),
            ("http://127.0.0.1:8888/", false),
            ("http://printer.local:8888/", false),
        ] {
            let url = Url::parse(raw).unwrap();
            let checked = checked_addrs(&url, Some(&searxng)).await;
            assert_eq!(checked.is_ok(), allowed, "{raw}");
            assert!(checked_addrs(&url, None).await.is_err(), "{raw}");
        }
    }

    #[tokio::test]
    async fn searxng_on_this_computer_answers_but_other_sources_cannot_reach_it() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let body = r#"{"results":[{"title":"Rust","url":"https://www.rust-lang.org/","content":"Fast."}]}"#;
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let _ = socket.read(&mut [0u8; 4096]).await;
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let cancel = AtomicBool::new(false);
        let request = searxng_request(&base, "rust").unwrap();
        let (label, hits) = Source::Searxng.ask(request, &cancel).await;
        assert_eq!(label, "SearXNG");
        assert_eq!(hits.unwrap()[0].title, "Rust");
        let elsewhere = get(Url::parse(&base).unwrap(), "application/json");
        let (_, refused) = Source::Brave.ask(elsewhere, &cancel).await;
        assert_eq!(refused.err().as_deref(), Some(NOT_ALLOWED));
        server.abort();
    }

    #[tokio::test]
    async fn public_ip_literal_is_pinned_for_connect() {
        let url = Url::parse("https://1.1.1.1/").unwrap();
        let addrs = checked_addrs(&url, None).await.unwrap();
        assert_eq!(addrs, [SocketAddr::from(([1, 1, 1, 1], 443))]);
    }

    #[tokio::test]
    async fn search_stops_without_waiting_on_the_network() {
        let cancel = AtomicBool::new(true);
        let started = std::time::Instant::now();
        let lookup = Lookup::plan("paris weather", AppLocale::Fr, &WebSearch::You).unwrap();
        assert_eq!(lookup.run(&cancel).await, STOPPED);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn private_urls_are_rejected() {
        assert!(parse_public_url("http://127.0.0.1/secret").is_ok());
        assert!(is_blocked_ip("127.0.0.1".parse().unwrap()));
        assert!(is_blocked_ip("10.0.0.4".parse().unwrap()));
        assert!(is_blocked_ip("192.168.1.1".parse().unwrap()));
        assert!(is_blocked_ip("169.254.169.254".parse().unwrap()));
        assert!(is_blocked_ip("::1".parse().unwrap()));
        assert!(!is_blocked_ip("1.1.1.1".parse().unwrap()));
        assert!(parse_public_url("file:///etc/passwd").is_err());
        assert!(parse_public_url("https://example.com:8080/").is_err());
        assert!(parse_public_url("https://user:pass@example.com/").is_err());
    }

    #[test]
    fn html_article_becomes_markdown_without_chrome() {
        let html = r#"<html><body>
            <nav>Skip me</nav>
            <article><h1>Office zebra</h1><p>The zebra lives in the east wing.</p></article>
            <footer>Ads</footer>
        </body></html>"#;
        let md = html_to_markdown("https://example.com/zebra", html);
        assert!(md.to_lowercase().contains("zebra"));
        assert!(!md.contains("<p>"));
        assert!(!md.contains("<nav>"));
    }

    #[test]
    fn page_label_uses_the_host() {
        assert_eq!(
            page_label("https://en.wikipedia.org/wiki/Paris").as_deref(),
            Some("en.wikipedia.org")
        );
        assert_eq!(page_label(""), None);
    }
}
