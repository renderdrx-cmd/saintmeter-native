// the update check: one question to github, on its own thread, so the meter
// never waits for the network. nothing is downloaded, nothing is installed.

use std::process::Stdio;

const API: &str = "https://api.github.com/repos/renderdrx-cmd/saintmeter-native/releases/latest";
const PAGE: &str = "https://github.com/renderdrx-cmd/saintmeter-native/releases/tag/";

/// the answer of the last check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Update {
    #[default]
    Checking,
    Current,
    Newer {
        version: String,
        url: String,
    },
    Failed,
}

impl Update {
    /// the small line under the row.
    pub fn text(&self) -> String {
        match self {
            Update::Checking => "checking".to_string(),
            Update::Current => "up to date".to_string(),
            Update::Newer { version, .. } => format!("{version} available"),
            Update::Failed => "could not check".to_string(),
        }
    }

    /// the release page, when there is a newer one.
    pub fn url(&self) -> Option<&str> {
        match self {
            Update::Newer { url, .. } => Some(url),
            _ => None,
        }
    }
}

/// ask github for the latest release and compare it with this build.
pub fn check() -> Update {
    let tag = match latest() {
        Ok(Some(tag)) => tag,
        // no release yet is not a failure: nothing can be newer.
        Ok(None) => return Update::Current,
        Err(()) => return Update::Failed,
    };
    if !newer(&tag, env!("CARGO_PKG_VERSION")) {
        return Update::Current;
    }
    let version = if tag.starts_with('v') {
        tag.clone()
    } else {
        format!("v{tag}")
    };
    Update::Newer {
        url: format!("{PAGE}{tag}"),
        version,
    }
}

/// the tag of the newest release. curl is on windows and mac already, so no
/// http client has to come with the app.
fn latest() -> Result<Option<String>, ()> {
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--location",
        "--max-time",
        "8",
        "--header",
        "accept: application/vnd.github+json",
        // the status code comes last, on its own line.
        "--write-out",
        "\n%{http_code}",
        API,
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // no console window flashes up.
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    let text = String::from_utf8(out.stdout).map_err(|_| ())?;
    parse(&text)
}

/// the answer of the api: a tag, no release yet, or a failure.
fn parse(text: &str) -> Result<Option<String>, ()> {
    let (body, code) = text.rsplit_once('\n').ok_or(())?;
    match code.trim() {
        "200" => Ok(Some(field(body, "tag_name").ok_or(())?)),
        // an empty repository answers 404 for the latest release.
        "404" => Ok(None),
        _ => Err(()),
    }
}

/// the string after `"key":` in a json body. a parser for ten bytes, not for
/// the web.
fn field(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))?;
    let rest = &json[at..];
    let rest = &rest[rest.find(':')? + 1..];
    let rest = rest.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// is `latest` newer than `current`? a leading v and short versions are fine.
pub fn newer(latest: &str, current: &str) -> bool {
    parts(latest) > parts(current)
}

fn parts(version: &str) -> [u32; 3] {
    let mut out = [0u32; 3];
    let version = version.trim().trim_start_matches(['v', 'V']);
    for (i, part) in version.split('.').take(3).enumerate() {
        out[i] = part
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tag_comes_out_of_the_json() {
        let body = r#"{"url":"https://api.github.com/repos/x/y/releases/1","tag_name":"v0.2.0","name":"0.2.0"}"#;
        assert_eq!(field(body, "tag_name").as_deref(), Some("v0.2.0"));
        assert_eq!(field(body, "nope"), None);
        assert_eq!(field("not json", "tag_name"), None);
    }

    #[test]
    fn the_answer_of_the_api_is_read() {
        let ok = "{\n \"tag_name\": \"v0.2.0\"\n}\n200";
        assert_eq!(parse(ok), Ok(Some("v0.2.0".to_string())));
        let none = "{\n \"message\": \"Not Found\"\n}\n404";
        assert_eq!(parse(none), Ok(None));
        assert_eq!(parse("nonsense"), Err(()));
        assert_eq!(parse("{\n}\n500"), Err(()));
        assert_eq!(parse("{\n}\n200"), Err(()));
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(newer("v0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("v0.0.9", "0.1.0"));
        assert!(!newer("v0.1.0", "0.1.0-beta"));
    }

    #[test]
    fn the_line_says_what_happened() {
        assert_eq!(Update::Checking.text(), "checking");
        assert_eq!(Update::Current.text(), "up to date");
        assert_eq!(Update::Failed.text(), "could not check");
        let newer = Update::Newer {
            version: "v0.2.0".to_string(),
            url: "https://example.com".to_string(),
        };
        assert_eq!(newer.text(), "v0.2.0 available");
        assert_eq!(newer.url(), Some("https://example.com"));
        assert_eq!(Update::Current.url(), None);
    }
}
