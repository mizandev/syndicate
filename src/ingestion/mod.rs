pub mod discovery;
pub mod google_news;

pub use google_news::{
    GoogleNewsBuiltUrl, GoogleNewsModifiers, GoogleNewsOptions, build_google_news_url,
    encode_google_news_query, resolve_locale,
};
