//! "Report a Problem" and "Suggest a Feature": opens the matching GitHub issue form in the
//! browser with the app and Windows versions filled in. Nothing is sent until the user
//! submits the form on GitHub.

/// `repository` in Cargo.toml. Empty in a build without one.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feedback {
    Problem,
    Feature,
}

/// The issue form's address, or `None` while no repository is set. The field names match
/// the `id`s in `.github/ISSUE_TEMPLATE`.
pub fn issue_url(repository: &str, kind: Feedback, os: &str) -> Option<String> {
    let base = repository.trim().trim_end_matches('/');
    if base.is_empty() {
        return None;
    }
    let template = match kind {
        Feedback::Problem => "bug_report.yml",
        Feedback::Feature => "feature_request.yml",
    };
    url::Url::parse_with_params(
        &format!("{base}/issues/new"),
        [
            ("template", template),
            ("version", env!("CARGO_PKG_VERSION")),
            ("os", os),
        ],
    )
    .ok()
    .map(String::from)
}

/// For example "Microsoft Windows [Version 10.0.19045.6456]".
pub fn os_version() -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !text.is_empty() {
                return text;
            }
        }
    }
    std::env::consts::OS.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_the_matching_form_with_versions() {
        let url = issue_url("https://github.com/a/b/", Feedback::Problem, "Windows 10").unwrap();
        assert!(url.starts_with("https://github.com/a/b/issues/new?template=bug_report.yml&"));
        assert!(url.contains(concat!("version=", env!("CARGO_PKG_VERSION"))));
        assert!(url.ends_with("os=Windows+10"));
        assert_eq!(issue_url("", Feedback::Feature, "x"), None);
    }

    /// GitHub only fills a field in when the address uses its id.
    #[test]
    fn the_issue_forms_have_the_fields_the_app_fills_in() {
        for form in [
            include_str!("../.github/ISSUE_TEMPLATE/bug_report.yml"),
            include_str!("../.github/ISSUE_TEMPLATE/feature_request.yml"),
        ] {
            assert!(form.contains("id: version"));
            assert!(form.contains("id: os"));
        }
    }
}
