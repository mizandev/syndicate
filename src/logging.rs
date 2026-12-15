//! Log files in `<data folder>/logs`, one per day, the last 14 kept.
//!
//! People attach these files to public bug reports, so every line passes through
//! [`redact`] before it is written.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{
    EnvFilter, Layer, fmt::MakeWriter, layer::SubscriberExt, util::SubscriberInitExt,
};

const DAYS_KEPT: usize = 14;

static SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        // name=value and "name":"value", in URLs, forms and JSON.
        r#"(?i)(?P<name>\b(?:access_token|input_token|fb_exchange_token|client_secret|app_secret|api_key|key|token|secret|password)(?:"?\s*=\s*"?|"\s*:\s*"))[^\s&"',;)]+"#,
        r"|(?P<bearer>(?i:bearer)\s+)[^\s\x22',;)]+",
        // Values recognisable on their own: Groq, Google, Cloudflare, OpenAI style, Facebook.
        r"|\b(?:gsk_|AIza|cfut_|cfat_|sk-|EAA)[A-Za-z0-9_\-]{12,}",
    ))
    .expect("the secret pattern is valid")
});

/// Replaces API keys, tokens and passwords with `[hidden]`.
pub fn redact(text: &str) -> String {
    SECRETS
        .replace_all(text, "${name}${bearer}[hidden]")
        .into_owned()
}

/// The folder the log files are in.
pub fn logs_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

struct Redacted<W>(W);

struct RedactedWriter<W>(W);

impl<'a, W: MakeWriter<'a>> MakeWriter<'a> for Redacted<W> {
    type Writer = RedactedWriter<W::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        RedactedWriter(self.0.make_writer())
    }
}

impl<W: Write> Write for RedactedWriter<W> {
    /// tracing-subscriber writes each event whole, so a secret is never split over calls.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .write_all(redact(&String::from_utf8_lossy(buf)).as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// Starts logging to the console (`RUST_LOG`, errors only by default) and to the daily
/// file. The app still runs when the file can't be created.
pub fn init(data_dir: &Path) {
    let dir = logs_dir(data_dir);
    let file = std::fs::create_dir_all(&dir)
        .map_err(|error| error.to_string())
        .and_then(|()| {
            RollingFileAppender::builder()
                .rotation(Rotation::DAILY)
                .filename_prefix("syndicate")
                .filename_suffix("log")
                .max_log_files(DAYS_KEPT)
                .build(&dir)
                .map_err(|error| error.to_string())
        });
    let (file, problem) = match file {
        Ok(file) => (Some(file), None),
        Err(error) => (None, Some(error)),
    };
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(Redacted(io::stdout))
                .with_filter(EnvFilter::from_default_env()),
        )
        .with(file.map(|file| {
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(Redacted(file))
                .with_filter(EnvFilter::new(
                    "warn,gpui::text_system=error,syndicate=info",
                ))
        }))
        .init();

    // Release builds have no console, so a crash would otherwise leave no trace.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("crashed: {info}");
        default_hook(info);
    }));

    if let Some(error) = problem {
        tracing::error!(error, "could not create the log file");
    }
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Syndicate started");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_keys_and_tokens() {
        for (line, secret) in [
            (
                "error for url (https://graph.facebook.com/v26.0/me?fields=id&access_token=EAAB1234xyz)",
                "EAAB1234xyz",
            ),
            ("form client_secret=0a1b2c&x=1", "0a1b2c"),
            (r#"body {"access_token":"abc123","id":"7"}"#, "abc123"),
            ("Authorization: Bearer abc.def-123", "abc.def-123"),
            (
                "bad key gsk_abcdefghijklmnop1234",
                "gsk_abcdefghijklmnop1234",
            ),
            ("used AIzaSyA1234567890abcdef", "AIzaSyA1234567890abcdef"),
        ] {
            let hidden = redact(line);
            assert!(!hidden.contains(secret), "{hidden}");
            assert!(hidden.contains("[hidden]"), "{hidden}");
        }
        assert!(redact("x?access_token=abc&fields=id").ends_with("&fields=id"));
        let message = "Error validating access token: Session has expired on Monday";
        assert_eq!(redact(message), message);
        let plain = "RSS feed request failed url=https://news.google.com/rss/search?q=চাকরি&hl=bn";
        assert_eq!(redact(plain), plain);
    }

    #[test]
    fn the_writer_hides_secrets() {
        let mut out = RedactedWriter(Vec::new());
        out.write_all(b"GET /me?access_token=abc123 failed\n")
            .unwrap();
        assert_eq!(
            String::from_utf8(out.0).unwrap(),
            "GET /me?access_token=[hidden] failed\n"
        );
    }
}
