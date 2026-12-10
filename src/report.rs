// the report and feedback mail, and the one place that hands a link to the os.
// no dependency: the shell knows the browser and the mail app.

/// where reports and feedback go.
pub const MAIL: &str = "renderdrx@gmail.com";

/// a prefilled mail to the author. false when the os cannot open one.
pub fn mail(subject: &str, body: &str) -> bool {
    let link = format!(
        "mailto:{MAIL}?subject={}&body={}",
        encode(subject),
        encode(body)
    );
    open_url(&link)
}

/// open a link with the default handler.
pub fn open_url(url: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let wide = |text: &str| -> Vec<u16> {
            use std::os::windows::ffi::OsStrExt;
            std::ffi::OsStr::new(text)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                window: isize,
                verb: *const u16,
                file: *const u16,
                params: *const u16,
                dir: *const u16,
                show: i32,
            ) -> isize;
        }
        let verb = wide("open");
        let file = wide(url);
        // the shell answers 32 or less when nothing can take the link.
        let code = unsafe {
            ShellExecuteW(
                0,
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        code > 32
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::process::Command::new("open")
            .arg(url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
}

/// the report body: room for what happened, then the technical part. no lufs,
/// no peak, no lra, no genre, no target, no file name.
pub fn body(theme: &str, track: Option<&str>) -> String {
    let track = track.map(extension).unwrap_or_else(|| "none".to_string());
    format!(
        "what happened:\n\n\n\n\ntechnical:\n\
         app v{}\nbuild {}\nos {}\narch {}\ntheme {}\ntime {}\ntrack {}\n",
        env!("CARGO_PKG_VERSION"),
        env!("SAINTMETER_BUILD"),
        os(),
        arch(),
        theme,
        now(),
        track,
    )
}

/// only the extension, never the file name.
fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => ext.to_lowercase(),
        _ => "none".to_string(),
    }
}

fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        other => other,
    }
}

/// the os name and version, as far as the os tells us for free.
fn os() -> String {
    let version = os_version();
    let name = std::env::consts::OS;
    if version.is_empty() {
        name.to_string()
    } else {
        format!("{name} {version}")
    }
}

#[cfg(target_os = "windows")]
fn os_version() -> String {
    use std::os::windows::process::CommandExt;
    let out = match std::process::Command::new("cmd")
        .args(["/C", "ver"])
        .creation_flags(0x0800_0000)
        .stderr(std::process::Stdio::null())
        .output()
    {
        Ok(out) => out,
        Err(_) => return String::new(),
    };
    // "microsoft windows [version 10.0.26100.1742]" -> "10.0.26100"
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let version = text
        .split("version ")
        .nth(1)
        .map(|rest| rest.split(']').next().unwrap_or("").trim().to_string())
        .unwrap_or_default();
    let mut parts = version.split('.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(major), Some(minor), Some(build)) if !major.is_empty() => {
            format!("{major}.{minor}.{build}")
        }
        _ => version,
    }
}

#[cfg(not(target_os = "windows"))]
fn os_version() -> String {
    std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default()
}

/// the time in utc, to the minute.
fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (year, month, day) = crate::history::civil_from_days(secs.div_euclid(86_400));
    let hour = secs.rem_euclid(86_400) / 3600;
    let minute = secs.rem_euclid(3600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} utc")
}

/// percent encode, so the shell gets one clean link.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_has_room_and_the_facts() {
        let text = body("dark", Some("/music/a track.FLAC"));
        assert!(
            text.starts_with("what happened:\n\n\n\n\ntechnical:\n"),
            "{text}"
        );
        assert!(text.contains(&format!("app v{}", env!("CARGO_PKG_VERSION"))));
        assert!(text.contains(&format!("build {}", env!("SAINTMETER_BUILD"))));
        assert!(text.contains("arch "));
        assert!(text.contains("theme dark"));
        assert!(text.contains("time "));
        assert!(text.contains("track flac"));
        // nothing about the track itself.
        assert!(!text.contains("a track"));
        assert!(!text.to_lowercase().contains("lufs"));
        assert!(!text.to_lowercase().contains("genre"));
        assert!(!text.to_lowercase().contains("/music"));
    }

    #[test]
    fn the_track_is_only_its_extension() {
        assert_eq!(extension("song.wav"), "wav");
        assert_eq!(extension("song.MP3"), "mp3");
        assert_eq!(extension("noext"), "none");
        assert_eq!(extension("trailing."), "none");
        assert!(body("light", None).contains("track none"));
    }

    #[test]
    fn links_are_encoded() {
        assert_eq!(encode("saintmeter report"), "saintmeter%20report");
        assert_eq!(encode("a\nb"), "a%0Ab");
        assert_eq!(encode("1+2&3"), "1%2B2%263");
        assert_eq!(encode("ok-safe.tilde~"), "ok-safe.tilde~");
        let link = format!(
            "mailto:{MAIL}?subject={}&body={}",
            encode("saintmeter feedback"),
            encode("")
        );
        assert_eq!(
            link,
            "mailto:renderdrx@gmail.com?subject=saintmeter%20feedback&body="
        );
    }

    #[test]
    fn the_time_is_readable() {
        let stamp = now();
        assert_eq!(stamp.len(), "2026-12-10 15:20 utc".len(), "{stamp}");
        assert!(stamp.ends_with(" utc"));
    }
}
