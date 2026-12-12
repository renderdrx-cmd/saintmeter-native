// the update: one question to github, on its own thread, so the meter never
// waits for the network. when the answer is a newer build, the file for this
// platform is downloaded, checked against the digest of the release, and put
// in place of the running one. this process then leaves, and the new build
// starts.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::sha256;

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
    Installing {
        version: String,
        url: String,
    },
    /// the download or the swap did not work: the old build still runs.
    Stopped {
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
            Update::Installing { version, .. } => format!("installing {version}"),
            Update::Stopped { .. } => "could not update".to_string(),
            Update::Failed => "could not check".to_string(),
        }
    }

    /// the release page, when there is one to open.
    pub fn url(&self) -> Option<&str> {
        match self {
            Update::Newer { url, .. }
            | Update::Installing { url, .. }
            | Update::Stopped { url } => Some(url),
            _ => None,
        }
    }
}

/// what the api said about the newest release, as far as this build cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub page: String,
    /// the file for this build, when the release has one.
    pub asset: Option<Asset>,
}

/// one file on the release page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    /// sha256:hex, as the api reports it.
    pub digest: Option<String>,
}

/// the line for the panel, and the release to install when there is one.
pub struct Answer {
    pub update: Update,
    pub release: Option<Release>,
}

/// ask github for the latest release and compare it with this build.
pub fn check() -> Answer {
    let body = match latest() {
        Ok(Some(body)) => body,
        // no release yet is not a failure: nothing can be newer.
        Ok(None) => return stop(Update::Current),
        Err(()) => return stop(Update::Failed),
    };
    let Some(tag) = field(&body, "tag_name") else {
        return stop(Update::Failed);
    };
    if !newer(&tag, env!("CARGO_PKG_VERSION")) {
        return stop(Update::Current);
    }
    let version = if tag.starts_with('v') {
        tag.clone()
    } else {
        format!("v{tag}")
    };
    let page = format!("{PAGE}{tag}");
    let release = Release {
        version: version.clone(),
        page: page.clone(),
        asset: find_asset(&assets(&body)),
    };
    Answer {
        update: Update::Newer { version, url: page },
        release: Some(release),
    }
}

fn stop(update: Update) -> Answer {
    Answer {
        update,
        release: None,
    }
}

/// the tag of the newest release, or its body. curl is on windows and mac
/// already, so no http client has to come with the app.
fn latest() -> Result<Option<String>, ()> {
    let mut cmd = Command::new("curl");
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

/// the answer of the api: the body, no release yet, or a failure.
fn parse(text: &str) -> Result<Option<String>, ()> {
    let (body, code) = text.rsplit_once('\n').ok_or(())?;
    match code.trim() {
        "200" => Ok(Some(body.to_string())),
        // an empty repository answers 404 for the latest release.
        "404" => Ok(None),
        _ => Err(()),
    }
}

/// the string after `"key":` in a json body. a parser for a few fields, not
/// for the web.
fn field(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))?;
    let rest = &json[at..];
    let rest = &rest[rest.find(':')? + 1..];
    let rest = rest.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// the quoted string right at the start of this slice.
fn leading_string(slice: &str) -> Option<String> {
    let rest = slice.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// the files of the release, in the order the api lists them.
fn assets(body: &str) -> Vec<Asset> {
    let Some(at) = body.find("\"assets\"") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // every asset object starts with its name, and holds its digest and its
    // link after it, so one slice per name is enough.
    for slice in body[at..].split("\"name\":").skip(1) {
        let Some(name) = leading_string(slice) else {
            continue;
        };
        let Some(url) = field(slice, "browser_download_url") else {
            continue;
        };
        out.push(Asset {
            name,
            url,
            digest: field(slice, "digest"),
        });
    }
    out
}

/// the file names this build wants, newest naming scheme first.
fn wanted() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some("-windows-x64.exe")
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            Some("-macos-arm64.zip")
        } else {
            Some("-macos-x64.zip")
        }
    } else {
        None
    }
}

fn find_asset(assets: &[Asset]) -> Option<Asset> {
    wanted().and_then(|want| pick(assets, want))
}

/// the asset whose name ends with this, if the release has it.
fn pick(assets: &[Asset], want: &str) -> Option<Asset> {
    assets
        .iter()
        .find(|asset| asset.name.ends_with(want))
        .cloned()
}

/// the update did not happen. there is nothing more to know: the panel shows
/// one short line and keeps the old build running.
#[derive(Debug, Clone, Copy)]
pub struct NotInstalled;

/// download the file, check its digest and put it in place. this returns only
/// when something went wrong: on success the new build runs and this process
/// is gone.
pub fn install(release: &Release) -> Result<(), NotInstalled> {
    let asset = release.asset.as_ref().ok_or(NotInstalled)?;
    let dir = std::env::temp_dir().join(format!("saintmeter-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|_| NotInstalled)?;
    let file = dir.join("download");
    let out = install_in(&file, asset).map_err(|()| NotInstalled);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn install_in(file: &Path, asset: &Asset) -> Result<(), ()> {
    download(&asset.url, file)?;
    let bytes = std::fs::read(file).map_err(|_| ())?;
    // a file that does not match the digest of the release is thrown away.
    if !digest_ok(&bytes, asset.digest.as_deref()) {
        return Err(());
    }
    replace(file, asset)
}

/// the sha256 the api reports has to be the sha256 of the file we got.
fn digest_ok(bytes: &[u8], digest: Option<&str>) -> bool {
    // no digest, no install.
    let Some(digest) = digest else {
        return false;
    };
    let Some(want) = digest.strip_prefix("sha256:") else {
        return false;
    };
    want.eq_ignore_ascii_case(&sha256::hex(bytes))
}

fn download(url: &str, file: &Path) -> Result<(), ()> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--max-time",
        "300",
        "--output",
    ])
    .arg(file)
    .arg(url)
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|_| ())?;
    if out.status.success() && file.exists() {
        Ok(())
    } else {
        Err(())
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// the app a running build belongs to, on mac: .../saintmeter.app.
#[cfg(target_os = "macos")]
fn bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.ancestors().nth(3)?;
    bundle
        .to_string_lossy()
        .ends_with(".app")
        .then(|| bundle.to_path_buf())
}

#[cfg(target_os = "windows")]
fn replace(file: &Path, _asset: &Asset) -> Result<(), ()> {
    let exe = std::env::current_exe().map_err(|_| ())?;
    let old = with_suffix(&exe, ".old");
    // a leftover of an earlier update, if deleting it failed back then.
    let _ = std::fs::remove_file(&old);
    // the running exe cannot be overwritten, but it can be renamed aside.
    std::fs::rename(&exe, &old).map_err(|_| ())?;
    if std::fs::rename(file, &exe).is_err() {
        let _ = std::fs::rename(&old, &exe);
        return Err(());
    }
    // the download is in place now, so its folder can go before this process
    // leaves and nothing removes it any more.
    if let Some(dir) = file.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
    match Command::new(&exe).spawn() {
        Ok(_) => {
            let _ = std::fs::remove_file(&old);
            std::process::exit(0);
        }
        Err(_) => {
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::rename(&old, &exe);
            Err(())
        }
    }
}

#[cfg(target_os = "macos")]
fn replace(file: &Path, _asset: &Asset) -> Result<(), ()> {
    let exe = std::env::current_exe().map_err(|_| ())?;
    let bundle = bundle(&exe).ok_or(())?;
    let dir = file.parent().ok_or(())?;
    let unpacked = dir.join("unpacked");
    // ditto is part of macos: it unpacks the zip with its permissions intact.
    let out = Command::new("ditto")
        .args(["-x", "-k"])
        .arg(file)
        .arg(&unpacked)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    let fresh = unpacked.join("saintmeter.app");
    if !fresh.is_dir() {
        return Err(());
    }
    let old = with_suffix(&bundle, ".old");
    let _ = std::fs::remove_dir_all(&old);
    // a folder without the right may not be written: that is a stop, not a
    // broken app.
    std::fs::rename(&bundle, &old).map_err(|_| ())?;
    if std::fs::rename(&fresh, &bundle).is_err() {
        let _ = std::fs::rename(&old, &bundle);
        return Err(());
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
    let run = bundle.join("Contents").join("MacOS").join("saintmeter");
    match Command::new(&run).spawn() {
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&old);
            std::process::exit(0);
        }
        Err(_) => {
            let _ = std::fs::remove_dir_all(&bundle);
            let _ = std::fs::rename(&old, &bundle);
            Err(())
        }
    }
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn replace(_file: &Path, _asset: &Asset) -> Result<(), ()> {
    Err(())
}

/// a leftover of an earlier update, next to the running build. best effort,
/// and only the file this app made itself. the old process is still alive for
/// a moment after it starts the new one, so this is tried a few times on its
/// own thread, and never holds up the window.
pub fn clean_up() {
    std::thread::spawn(|| {
        // the empty folders of earlier updates, when their run is over.
        clean_temp();
        for _ in 0..15 {
            if remove_leftover() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });
}

/// every `saintmeter-update-*` folder in the temp folder that holds nothing
/// and is older than a minute. a run that ended well can leave the name of
/// its download behind, and nothing removes it after that.
pub fn clean_temp() {
    clean_temp_in(&std::env::temp_dir(), std::time::Duration::from_secs(60));
}

fn clean_temp_in(dir: &Path, older_than: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with("saintmeter-update-")
        {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        // a folder this run still uses is newer than the limit and stays.
        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
            continue;
        };
        if now.duration_since(modified).unwrap_or_default() < older_than {
            continue;
        }
        // only a folder with nothing in it: a download is never thrown away.
        let empty = std::fs::read_dir(&path)
            .map(|mut items| items.next().is_none())
            .unwrap_or(false);
        if empty {
            let _ = std::fs::remove_dir(&path);
        }
    }
}

#[cfg(target_os = "windows")]
fn remove_leftover() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let old = with_suffix(&exe, ".old");
    !old.exists() || std::fs::remove_file(&old).is_ok()
}

#[cfg(target_os = "macos")]
fn remove_leftover() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let Some(bundle) = bundle(&exe) else {
        return true;
    };
    let old = with_suffix(&bundle, ".old");
    !old.exists() || std::fs::remove_dir_all(&old).is_ok()
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn remove_leftover() -> bool {
    true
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

    const RELEASE: &str = r#"{"url":"https://api.github.com/repos/x/y/releases/1","tag_name":"v0.2.0","name":"0.2.0","assets":[{"url":"https://api.github.com/repos/x/y/releases/assets/1","name":"saintmeter-0.2.0-windows-x64.exe","size":12,"digest":"sha256:aa","browser_download_url":"https://example.com/a.exe"},{"url":"https://api.github.com/repos/x/y/releases/assets/2","name":"saintmeter-0.2.0-windows-x64.zip","digest":"sha256:bb","browser_download_url":"https://example.com/a.zip"},{"url":"https://api.github.com/repos/x/y/releases/assets/3","name":"saintmeter-0.2.0-macos-arm64.zip","digest":"sha256:cc","browser_download_url":"https://example.com/m1.zip"},{"url":"https://api.github.com/repos/x/y/releases/assets/4","name":"saintmeter-0.2.0-macos-x64.zip","digest":"sha256:dd","browser_download_url":"https://example.com/mi.zip"}]}"#;

    #[test]
    fn the_tag_comes_out_of_the_json() {
        assert_eq!(field(RELEASE, "tag_name").as_deref(), Some("v0.2.0"));
        assert_eq!(field(RELEASE, "nope"), None);
        assert_eq!(field("not json", "tag_name"), None);
    }

    #[test]
    fn the_assets_of_the_release_are_read() {
        let list = assets(RELEASE);
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].name, "saintmeter-0.2.0-windows-x64.exe");
        assert_eq!(list[0].url, "https://example.com/a.exe");
        assert_eq!(list[0].digest.as_deref(), Some("sha256:aa"));
    }

    #[test]
    fn a_missing_digest_is_none_and_not_a_wrong_one() {
        let body = r#"{"assets":[{"name":"x.exe","digest":null,"browser_download_url":"https://e/x.exe"}]}"#;
        assert_eq!(assets(body)[0].digest, None);
    }

    #[test]
    fn the_right_file_is_picked_for_each_build() {
        let list = assets(RELEASE);
        let exe = pick(&list, "-windows-x64.exe").unwrap();
        assert_eq!(exe.name, "saintmeter-0.2.0-windows-x64.exe");
        let arm = pick(&list, "-macos-arm64.zip").unwrap();
        assert_eq!(arm.name, "saintmeter-0.2.0-macos-arm64.zip");
        let intel = pick(&list, "-macos-x64.zip").unwrap();
        assert_eq!(intel.name, "saintmeter-0.2.0-macos-x64.zip");
        assert!(pick(&list, "-linux-x64").is_none());
    }

    #[test]
    fn the_answer_of_the_api_is_read() {
        let ok = format!("{}\n200", RELEASE);
        assert!(parse(&ok).unwrap().unwrap().contains("v0.2.0"));
        let none = "{\n \"message\": \"Not Found\"\n}\n404";
        assert_eq!(parse(none), Ok(None));
        assert_eq!(parse("nonsense"), Err(()));
        assert_eq!(parse("{\n}\n500"), Err(()));
        assert_eq!(parse("{\n}\n200"), Ok(Some("{\n}".to_string())));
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
        let installing = Update::Installing {
            version: "v0.2.0".to_string(),
            url: "https://example.com".to_string(),
        };
        assert_eq!(installing.text(), "installing v0.2.0");
        let stopped = Update::Stopped {
            url: "https://example.com".to_string(),
        };
        assert_eq!(stopped.text(), "could not update");
        assert_eq!(stopped.url(), Some("https://example.com"));
    }

    #[test]
    fn a_good_digest_passes_and_a_bad_one_does_not() {
        let bytes = b"a new build";
        let good = format!("sha256:{}", sha256::hex(bytes));
        assert!(digest_ok(bytes, Some(&good)));
        // the api writes lowercase, but the check does not care about case.
        assert!(digest_ok(
            bytes,
            Some(&good.to_uppercase().replace("SHA256:", "sha256:"))
        ));
        assert!(!digest_ok(bytes, Some("sha256:0000")));
        assert!(!digest_ok(bytes, Some("md5:1234")));
        assert!(!digest_ok(bytes, None));
    }

    #[test]
    fn an_empty_update_folder_is_removed_once_it_is_old_enough() {
        let root = std::env::temp_dir().join(format!("saintmeter-clean-{}", std::process::id()));
        std::fs::create_dir_all(root.join("saintmeter-update-1")).unwrap();
        std::fs::create_dir_all(root.join("saintmeter-update-2")).unwrap();
        std::fs::write(root.join("saintmeter-update-2").join("download"), b"x").unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();

        // young folders stay, so the update of this run is never touched.
        clean_temp_in(&root, std::time::Duration::from_secs(60));
        assert!(root.join("saintmeter-update-1").exists());

        // an empty one goes, and one with a file in it does not.
        clean_temp_in(&root, std::time::Duration::ZERO);
        assert!(!root.join("saintmeter-update-1").exists());
        assert!(root.join("saintmeter-update-2").exists());
        assert!(root.join("other").exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_wrong_digest_stops_before_anything_is_put_in_place() {
        let dir = std::env::temp_dir().join(format!("saintmeter-baddigest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let asset = Asset {
            name: "saintmeter-9.9.9-windows-x64.exe".to_string(),
            url: format!("file:///{}", dir.join("source").display()),
            digest: Some("sha256:00".to_string()),
        };
        std::fs::write(dir.join("source"), b"not the build").unwrap();
        let release = Release {
            version: "v9.9.9".to_string(),
            page: "https://example.com".to_string(),
            asset: Some(asset),
        };
        // the file downloads, then fails the check: nothing is replaced.
        assert!(install(&release).is_err());
        assert!(!std::fs::read_dir(&dir).unwrap().any(|e| {
            let name = e.unwrap().file_name();
            name.to_string_lossy().ends_with(".old")
        }));
        std::fs::remove_dir_all(&dir).ok();
    }
}
