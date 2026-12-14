//! Scores the article extractor against saved pages from real news sites.
//!
//! ```text
//! cargo run --example article_audit -- --fetch   # download pages that are missing
//! cargo run --example article_audit              # score the extractor
//! ```
//!
//! Pages are saved under `tests/fixtures/articles/` (ignored by git, since they are
//! publishers' content). `raw/` holds what a plain HTTP request gets, which is what the
//! app parses first; `rendered/` holds the page after the browser runs its scripts and is
//! only used to build the expected answer.

use std::path::{Path, PathBuf};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/articles")
}

struct Site {
    name: String,
    url: String,
    /// Hand-checked CSS selector of the article body; `None` when the site blocks readers.
    body: Option<String>,
    /// Part of the main photo's address, checked by hand (the story's own photo, not og:image).
    photo: Option<String>,
}

fn read_sites() -> Vec<Site> {
    let text = std::fs::read_to_string(fixture_dir().join("sites.tsv")).expect("sites.tsv");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut cols = l.split('\t');
            let (name, url, body) = (cols.next()?, cols.next()?, cols.next()?);
            let photo = cols.next().unwrap_or("-").trim();
            Some(Site {
                name: name.trim().into(),
                url: url.trim().into(),
                body: (body.trim() != "-").then(|| body.trim().into()),
                photo: (photo != "-").then(|| photo.into()),
            })
        })
        .collect()
}

async fn fetch_missing() {
    let dir = fixture_dir();
    std::fs::create_dir_all(dir.join("raw")).unwrap();
    std::fs::create_dir_all(dir.join("rendered")).unwrap();
    let client = reqwest::Client::builder()
        .gzip(true)
        .brotli(true)
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()
        .unwrap();
    let browser = syndicate::fetcher::find_local_chromium(None).expect("Edge or Chrome");
    for Site { name, url, .. } in read_sites() {
        let raw = dir.join("raw").join(format!("{name}.html"));
        if !raw.exists() {
            let resp = client
                .get(&url)
                .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36")
                .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
                .header("Accept-Language", "en-US,en;q=0.9")
                .header("Referer", "https://news.google.com/")
                .send()
                .await;
            match resp {
                Ok(r) => {
                    let status = r.status().as_u16();
                    let body = r.text().await.unwrap_or_default();
                    println!("{name}: raw {status}, {} bytes", body.len());
                    std::fs::write(&raw, body).unwrap();
                }
                Err(e) => println!("{name}: raw failed: {e}"),
            }
        }
        let rendered = dir.join("rendered").join(format!("{name}.html"));
        if !rendered.exists() {
            let out = tokio::process::Command::new(&browser)
                .args([
                    "--headless",
                    "--disable-gpu",
                    "--no-sandbox",
                    "--virtual-time-budget=10000",
                    "--dump-dom",
                    &url,
                ])
                .output()
                .await
                .unwrap();
            println!("{name}: rendered {} bytes", out.stdout.len());
            std::fs::write(&rendered, out.stdout).unwrap();
        }
    }
}

fn norm(s: &str) -> String {
    s.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Editorial footers that are inside the body container but are not the story.
fn is_footer_noise(p: &str) -> bool {
    let l = p.to_lowercase();
    [
        "guidelines for submission",
        "all rights reserved",
        "সর্বস্বত্ব সংরক্ষিত",
        "আরও পড়ুন",
        "follow us on",
    ]
    .iter()
    .any(|n| l.contains(n))
}

struct Truth {
    /// Every headline the page shows (h1s and og:title); matching any one counts.
    titles: Vec<String>,
    og_image: Option<String>,
    paragraphs: Vec<String>,
}

fn truth(html: &str, body: &str) -> Truth {
    use scraper::{Html, Selector};
    let doc = Html::parse_document(html);
    let sel = |q: &str| Selector::parse(q).unwrap();
    let meta = |q: &str| {
        doc.select(&sel(q))
            .next()
            .and_then(|e| e.value().attr("content"))
            .map(|v| v.replace("&amp;", "&"))
    };
    let mut titles: Vec<String> = doc
        .select(&sel("h1"))
        .map(|e| norm(&e.text().collect::<String>()))
        .filter(|t| t.chars().count() > 10)
        .collect();
    titles.extend(meta("meta[property='og:title']").map(|t| norm(&t)));
    let mut paragraphs = Vec::new();
    for container in doc.select(&sel(body)) {
        for p in container.select(&sel("p")) {
            let t = norm(&p.text().collect::<String>());
            if t.chars().count() >= 25 && !is_footer_noise(&t) && !paragraphs.contains(&t) {
                paragraphs.push(t);
            }
        }
    }
    Truth {
        titles,
        og_image: meta("meta[property='og:image']"),
        paragraphs,
    }
}

struct Score {
    title: f64,
    image: f64,
    recall: f64,
    clean: f64,
}

impl Score {
    fn total(&self) -> f64 {
        self.title * 15.0 + self.image * 15.0 + self.recall * 45.0 + self.clean * 25.0
    }
}

fn score(t: &Truth, photo: Option<&str>, got: &syndicate::extraction::ExtractedArticle) -> Score {
    let title = got.title.as_deref().map(norm).unwrap_or_default();
    let title_ok = !title.is_empty()
        && t.titles
            .iter()
            .any(|w| *w == title || w.starts_with(&title));
    let image_ok = match (photo, &got.lead_image) {
        (Some(want), Some(have)) => have.contains(want),
        (None, _) => true,
        _ => false,
    };
    let text = norm(&got.article_text);
    let total: usize = t.paragraphs.iter().map(|p| p.len()).sum();
    let found: usize = t
        .paragraphs
        .iter()
        .filter(|p| text.contains(p.as_str()))
        .map(|p| p.len())
        .sum();
    let mut rest = text.clone();
    for p in &t.paragraphs {
        rest = rest.replacen(p.as_str(), " ", 1);
    }
    let noise = norm(&rest).len();
    Score {
        title: title_ok as u8 as f64,
        image: image_ok as u8 as f64,
        recall: if total == 0 {
            0.0
        } else {
            found as f64 / total as f64
        },
        clean: if text.is_empty() {
            0.0
        } else {
            1.0 - (noise as f64 / text.len() as f64).min(1.0)
        },
    }
}

fn audit(verbose: bool) {
    let dir = fixture_dir();
    println!(
        "{:<18} {:>6} {:>6} {:>7} {:>6} {:>6}",
        "site", "title", "image", "recall", "clean", "SCORE"
    );
    let mut sum = 0.0;
    let mut n = 0;
    for site in read_sites() {
        let Some(body) = &site.body else {
            println!(
                "{:<18} blocked by a bot check; the app reports it instead of guessing",
                site.name
            );
            continue;
        };
        let read = |kind: &str| {
            std::fs::read_to_string(dir.join(kind).join(format!("{}.html", site.name)))
                .unwrap_or_default()
        };
        let (raw, rendered) = (read("raw"), read("rendered"));
        let t = truth(&rendered, body);
        // The app parses the plain response, and the browser copy only when that is blocked.
        let input = if syndicate::fetcher::is_waf_challenge(&raw) || raw.is_empty() {
            &rendered
        } else {
            &raw
        };
        let got = syndicate::extraction::extract_article(input, &site.url).unwrap_or_default();
        let s = score(&t, site.photo.as_deref(), &got);
        let total = s.total();
        sum += total;
        n += 1;
        println!(
            "{:<18} {:>6.0} {:>6.0} {:>6.0}% {:>5.0}% {:>6.0}",
            site.name,
            s.title * 100.0,
            s.image * 100.0,
            s.recall * 100.0,
            s.clean * 100.0,
            total
        );
        if verbose {
            println!(
                "   want title: {:?}\n   got  title: {:?}",
                t.titles, got.title
            );
            println!(
                "   want photo: {:?} (og:image {:?})\n   got  photo: {:?}",
                site.photo, t.og_image, got.lead_image
            );
            let text = norm(&got.article_text);
            for p in t.paragraphs.iter().filter(|p| !text.contains(p.as_str())) {
                println!("   missing: {}", p.chars().take(90).collect::<String>());
            }
            let mut rest = text.clone();
            for p in &t.paragraphs {
                rest = rest.replacen(p.as_str(), " | ", 1);
            }
            println!(
                "   extra: {}",
                norm(&rest).chars().take(600).collect::<String>()
            );
        }
    }
    println!("average {:.0} over {n} sites", sum / n.max(1) as f64);
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    // `--url <address>`: fetch one live page the way the app does and show what it gets.
    if let Some(i) = args.iter().position(|a| a == "--url") {
        let url = &args[i + 1];
        let client = reqwest::Client::builder()
            .gzip(true)
            .brotli(true)
            .build()
            .unwrap();
        let (fetched, article) = syndicate::ingestion::fetch_article(&client, url, None).await;
        println!("via {} (HTTP {})", fetched.tier_used, fetched.status);
        match article {
            Ok(a) => println!(
                "title: {:?}\nimage: {:?}\n{} paragraphs, {} characters\n\n{}",
                a.title,
                a.lead_image,
                a.article_text.split("\n\n").count(),
                a.article_text.chars().count(),
                a.article_text.chars().take(400).collect::<String>()
            ),
            Err(e) => println!("failed: {e:#}"),
        }
        return;
    }
    if args.iter().any(|a| a == "--fetch") {
        fetch_missing().await;
    }
    audit(args.iter().any(|a| a == "-v"));
}
