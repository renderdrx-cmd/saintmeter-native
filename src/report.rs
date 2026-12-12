// the report and feedback mail, the saved text file, and the one place that
// hands a link to the os. no dependency: the shell knows the browser and the
// mail app.

use crate::loudness::peak::PEAK_RATE;
use crate::loudness::{BLOCK_MS, SHORT_TERM_S, STEP_MS};
use crate::model::{SERVICES, Verdict, service_change};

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

/// what the saved text needs: every value the app shows on either tab, and
/// nothing of the audio.
pub struct Saved<'a> {
    pub name: &'a str,
    pub genre: &'a str,
    pub target: f64,
    pub tolerance: f64,
    pub verdict: Verdict,
    pub integrated: f64,
    pub true_peak: f64,
    pub lra: f64,
    pub duration: f64,
    pub sample_rate: u32,
    pub channels: usize,
    /// integrated lufs every second: the line the chart draws.
    pub curve: &'a [f32],
    pub reference: Option<Reference<'a>>,
}

/// the reference track, when one is loaded.
pub struct Reference<'a> {
    pub name: &'a str,
    pub integrated: f64,
    pub true_peak: f64,
    pub lra: f64,
}

/// the saved text: plain lines of a name and a value, under small headers.
/// every number the two tabs show, and nothing a machine has to read.
pub fn document(saved: &Saved) -> String {
    let mut out = format!("saintmeter {}\n\n", env!("CARGO_PKG_VERSION"));

    out.push_str("track\n");
    out.push_str(&format!("file: {}\n", saved.name));
    out.push_str(&format!("date: {}\n", today()));
    out.push_str(&format!("genre: {}\n", saved.genre));
    out.push_str(&format!(
        "target: {} lufs, plus or minus {}\n",
        db(saved.target),
        db(saved.tolerance)
    ));

    out.push_str("\nloudness\n");
    out.push_str(&format!("integrated: {} lufs\n", db(saved.integrated)));
    if !saved.curve.is_empty() {
        out.push_str("curve (1 s)\n");
        for (i, value) in saved.curve.iter().enumerate() {
            out.push_str(&format!("{}: {} lufs\n", clock(i as f64), curve_db(*value)));
        }
    }

    out.push_str("\ntrue peak\n");
    out.push_str(&format!("value: {} dbtp\n", db(saved.true_peak)));

    out.push_str("\nlra\n");
    out.push_str(&format!("value: {} lu\n", db(saved.lra)));

    out.push_str("\nverdict\n");
    out.push_str(&format!("result: {}\n", saved.verdict));
    out.push_str(&format!(
        "difference: {} lu\n",
        signed(saved.integrated - saved.target)
    ));

    if let Some(reference) = &saved.reference {
        out.push_str(&format!("\nreference\nfile: {}\n", reference.name));
        out.push_str(&format!(
            "integrated: {} lufs ({})\n",
            db(reference.integrated),
            signed(saved.integrated - reference.integrated)
        ));
        out.push_str(&format!(
            "true peak: {} dbtp ({})\n",
            db(reference.true_peak),
            signed(saved.true_peak - reference.true_peak)
        ));
        out.push_str(&format!(
            "lra: {} lu ({})\n",
            db(reference.lra),
            signed(saved.lra - reference.lra)
        ));
    }

    out.push_str("\nstreaming\n");
    for service in SERVICES {
        let change = service_change(service, saved.integrated);
        // where the track lands on that service, and its peak after the move.
        let lands = saved.integrated + change;
        let peak = saved.true_peak + change;
        out.push_str(&format!(
            "{}: {} lufs, change {}, clips: {}\n",
            service.name,
            db(lands),
            moved(change),
            yes_no(peak > 0.0)
        ));
    }

    out.push_str("\nanalysis\n");
    out.push_str(&format!("sample rate: {} hz\n", saved.sample_rate));
    out.push_str(&format!("channels: {}\n", saved.channels.max(1)));
    out.push_str(&format!("duration: {} s\n", seconds(saved.duration)));
    out.push_str(&format!("block: {BLOCK_MS} ms\n"));
    out.push_str(&format!("step: {STEP_MS} ms\n"));
    out.push_str(&format!("short term window: {SHORT_TERM_S} s\n"));
    out.push_str(&format!(
        "true peak oversampling: {:.1}x to {} khz\n",
        PEAK_RATE as f64 / saved.sample_rate.max(1) as f64,
        PEAK_RATE / 1000
    ));
    out
}

/// one decimal, or an en dash when there is nothing to show.
fn db(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.1}")
    } else {
        "\u{2013}".to_string()
    }
}

fn signed(value: f64) -> String {
    if value.is_finite() {
        format!("{value:+.1}")
    } else {
        "\u{2013}".to_string()
    }
}

fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

/// the change a service makes, as its row of the table shows it.
fn moved(change: f64) -> String {
    if change.abs() < 0.05 {
        "none".to_string()
    } else {
        signed(change)
    }
}

/// one decimal, or an en dash where the curve has no reading yet.
fn curve_db(value: f32) -> String {
    if value.is_finite() && value > f32::MIN {
        format!("{value:.1}")
    } else {
        "\u{2013}".to_string()
    }
}

/// seconds as m:ss, for the curve.
fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// two decimals for a length in seconds.
fn seconds(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.2}")
    } else {
        "\u{2013}".to_string()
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
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let hour = secs.rem_euclid(86_400) / 3600;
    let minute = secs.rem_euclid(3600) / 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02} utc")
}

/// the date of today, in utc, as yyyy-mm-dd.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// days since 1970-01-01 to a gregorian date, howard hinnant's algorithm.
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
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
    fn the_saved_text_has_every_value_and_nothing_of_the_audio() {
        let saved = Saved {
            name: "mix.wav",
            genre: "techno",
            target: -8.5,
            tolerance: 1.5,
            verdict: Verdict::from_diff(0.3, 1.5),
            integrated: -8.2,
            true_peak: -0.4,
            lra: 5.4,
            duration: 225.0,
            sample_rate: 48_000,
            channels: 2,
            curve: &[-8.2, -8.4, -8.0],
            reference: Some(Reference {
                name: "ref.wav",
                integrated: -14.0,
                true_peak: -1.0,
                lra: 6.0,
            }),
        };
        let text = document(&saved);
        assert!(text.starts_with(&format!("saintmeter {}\n\n", env!("CARGO_PKG_VERSION"))));
        for line in [
            "track",
            "file: mix.wav",
            "genre: techno",
            "target: -8.5 lufs, plus or minus 1.5",
            "loudness",
            "integrated: -8.2 lufs",
            "curve (1 s)",
            "0:00: -8.2 lufs",
            "0:01: -8.4 lufs",
            "0:02: -8.0 lufs",
            "true peak",
            "value: -0.4 dbtp",
            "lra",
            "value: 5.4 lu",
            "verdict",
            "result: ok",
            "difference: +0.3 lu",
            "reference",
            "file: ref.wav",
            "integrated: -14.0 lufs (+5.8)",
            "true peak: -1.0 dbtp (+0.6)",
            "lra: 6.0 lu (-0.6)",
            "streaming",
            // spotify turns this one down: -8.2 to -14 is -5.8
            "spotify: -14.0 lufs, change -5.8, clips: no",
            "apple music: -16.0 lufs, change -7.8, clips: no",
            "youtube: -14.0 lufs, change -5.8, clips: no",
            "deezer: -15.0 lufs, change -6.8, clips: no",
            "analysis",
            "sample rate: 48000 hz",
            "channels: 2",
            "duration: 225.00 s",
            "block: 400 ms",
            "step: 100 ms",
            "short term window: 3 s",
            "true peak oversampling: 4.0x to 192 khz",
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "missing {line:?} in\n{text}"
            );
        }
        // every group has its small header, in the order the app reads them.
        for header in [
            "track",
            "loudness",
            "true peak",
            "lra",
            "verdict",
            "reference",
            "streaming",
            "analysis",
        ] {
            assert!(
                text.contains(&format!("\n{header}\n")),
                "no header {header:?} in\n{text}"
            );
        }
        // one line per value, no commas between fields, no csv.
        assert!(!text.contains('"'));
        assert!(!text.contains('{'));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn the_saved_text_works_without_a_reference() {
        let saved = Saved {
            name: "a.flac",
            genre: "jazz",
            target: -12.5,
            tolerance: 1.5,
            verdict: Verdict::from_diff(-4.0, 1.5),
            integrated: -16.5,
            true_peak: -0.2,
            lra: 9.0,
            duration: 61.5,
            sample_rate: 44_100,
            channels: 1,
            curve: &[],
            reference: None,
        };
        let text = document(&saved);
        assert!(!text.contains("reference"));
        assert!(text.contains("result: too quiet"));
        // spotify turns a quiet track up: -16.5 to -14, peak 1.3 above 0
        assert!(text.contains("spotify: -14.0 lufs, change +2.5, clips: yes"));
        // a rate that is no exact multiple keeps one decimal.
        assert!(text.contains("true peak oversampling: 4.4x to 192 khz"));
        // no curve, no empty group.
        assert!(!text.contains("curve"));
    }

    #[test]
    fn a_missing_number_is_a_dash_not_zero() {
        let saved = Saved {
            name: "none.wav",
            genre: "pop",
            target: -9.5,
            tolerance: 1.5,
            verdict: Verdict::from_diff(f64::NEG_INFINITY, 1.5),
            integrated: f64::NEG_INFINITY,
            true_peak: f64::NEG_INFINITY,
            lra: f64::NEG_INFINITY,
            duration: 0.0,
            sample_rate: 44_100,
            channels: 2,
            curve: &[f32::MIN, -3.0],
            reference: None,
        };
        let text = document(&saved);
        assert!(text.contains("integrated: \u{2013} lufs"));
        assert!(text.contains("spotify: \u{2013} lufs, change \u{2013}, clips: no"));
        // a point of the curve with no reading yet is a dash too.
        assert!(text.contains("0:00: \u{2013} lufs"));
        assert!(text.contains("0:01: -3.0 lufs"));
    }

    #[test]
    fn dates_from_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(1), (1970, 1, 2));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
        assert_eq!(today().len(), 10);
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
