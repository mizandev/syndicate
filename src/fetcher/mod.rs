pub mod url_resolver;
pub mod web_fetcher;

pub use url_resolver::{is_google_news_url, resolve_google_news_url};
pub use web_fetcher::{
    FetchResult, HeadlessProfile, fetch_with_local_fallback, find_local_chromium, is_waf_challenge,
};
