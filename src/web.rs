//! Explicit, opt-in web queries. Never called for ordinary local search.
use quickfind_core::Entry;
use reqwest::{blocking::Client, Url};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider { Exa, Tavily, Brave, Parallel }
impl Provider {
    fn key(self) -> &'static str {
        match self { Self::Exa => "EXA_API_KEY", Self::Tavily => "TAVILY_API_KEY",
            Self::Brave => "BRAVE_API_KEY", Self::Parallel => "PARALLEL_API_KEY" }
    }
    pub fn parse(query: &str) -> Option<(Self, &str)> {
        let (prefix, rest) = query.trim().split_once(char::is_whitespace)?;
        let provider = match prefix { "exa:" => Self::Exa, "tavily:" => Self::Tavily,
            "brave:" => Self::Brave, "parallel:" => Self::Parallel, _ => return None };
        let rest = rest.trim();
        if rest.is_empty() { None } else { Some((provider, rest)) }
    }
}

pub fn search(provider: Provider, query: &str) -> Result<Vec<Entry>, String> {
    if query.chars().count() > 2000 { return Err("Web query too long.".into()); }
    let key = std::env::var(provider.key()).ok().filter(|k| !k.trim().is_empty())
        .ok_or_else(|| format!("Set {} in your environment before launching Fynix.", provider.key()))?;
    let client = Client::builder().timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none())
        .build().map_err(|_| "Unable to initialize HTTPS client.")?;
    let request = match provider {
        Provider::Exa => client.post("https://api.exa.ai/search").header("x-api-key", &key)
            .json(&json!({"query":query,"numResults":8,"type":"auto"})),
        Provider::Tavily => client.post("https://api.tavily.com/search").bearer_auth(&key)
            .json(&json!({"query":query,"max_results":8,"search_depth":"basic"})),
        Provider::Brave => client.get("https://api.search.brave.com/res/v1/web/search")
            .header("X-Subscription-Token", &key).query(&[("q",query),("count","8")]),
        Provider::Parallel => client.post("https://api.parallel.ai/v1/search").header("x-api-key", &key)
            .json(&json!({"search_queries":[query],"mode":"basic","advanced_settings":{"max_results":8}})),
    };
    let response = request.send().map_err(|_| "Web request failed or timed out.")?;
    if !response.status().is_success() { return Err(format!("Search provider returned HTTP {}.", response.status())); }
    // Bound the response body; don't deserialize an unbounded upstream payload.
    use std::io::Read;
    let mut body = Vec::new();
    response.take(2_097_153).read_to_end(&mut body).map_err(|_| "Could not read web response.")?;
    if body.len() > 2_097_152 { return Err("Web response exceeded 2 MiB.".into()); }
    let value: Value = serde_json::from_slice(&body).map_err(|_| "Invalid web response.")?;
    parse_results(provider, &value)
}
fn parse_results(provider: Provider, value: &Value) -> Result<Vec<Entry>, String> {
    let list = if provider == Provider::Brave { &value["web"]["results"] } else { &value["results"] };
    let list = list.as_array().ok_or("Provider response does not contain results.")?;
    let mut seen = std::collections::HashSet::new();
    let mut hits = Vec::new();
    for item in list.iter().take(50) {
        let Some(raw) = item["url"].as_str() else { continue };
        let Ok(url) = Url::parse(raw) else { continue };
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none()
            || !url.username().is_empty() || url.password().is_some() { continue; }
        let url = url.to_string();
        if !seen.insert(url.clone()) { continue; }
        let title = item["title"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&url);
        let title = title.chars().filter(|c| !c.is_control()).take(240).collect();
        hits.push(Entry::web(title, url));
        if hits.len() >= 8 { break; }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn explicit_prefix() {
        assert!(Provider::parse("normal filename").is_none());
        assert!(Provider::parse("exa:").is_none());
        for (prefix, provider, key) in [
            ("exa", Provider::Exa, "EXA_API_KEY"), ("tavily", Provider::Tavily, "TAVILY_API_KEY"),
            ("brave", Provider::Brave, "BRAVE_API_KEY"), ("parallel", Provider::Parallel, "PARALLEL_API_KEY"),
        ] {
            assert_eq!(Provider::parse(&format!("{prefix}: rust")), Some((provider, "rust")));
            assert_eq!(provider.key(), key);
        }
    }
    #[test] fn normalizes_and_rejects_unsafe_urls() {
        let fixture = json!({"web":{"results":[{"url":"https://example.com","title":"Example"},{"url":"https://example.com/"},{"url":"file:///C:/secret"},{"url":"https://user:pw@example.com"}]}});
        let results = parse_results(Provider::Brave, &fixture).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "Example");
    }
}
