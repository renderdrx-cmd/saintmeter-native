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
    /// none when the track is too short or silent to have a reading.
    pub verdict: Option<Verdict>,
    pub integrated: f64,
    pub true_peak: f64,
    /// the largest sample, dbfs. no interpolation, unlike the true peak.
    pub sample_peak: f64,
    pub momentary_max: f64,
    pub short_term_max: f64,
    pub lra: f64,
    pub lra_low: f64,
    pub lra_high: f64,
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

/// the saved text: a short header, then one section per group of values. a
/// person can read it top to bottom, and every line says what its number is
/// and which unit it is in.
pub fn document(saved: &Saved) -> String {
    let mut out = String::new();
    out.push_str(&format!("saintMeter {}\n\n", env!("CARGO_PKG_VERSION")));
    out.push_str(
        "This file was written by saintMeter, a free loudness meter, after it analysed\n\
         the track named below.\n\n",
    );
    out.push_str("https://github.com/renderdrx-cmd/saintmeter-native\n\n");
    out.push_str(&format!("File: {}\n", saved.name));
    out.push_str(&format!("Saved: {}\n", now()));
    out.push_str(&format!("App: saintMeter {}\n", env!("CARGO_PKG_VERSION")));

    section(&mut out, "TRACK");
    out.push_str(&format!("Genre: {}\n", saved.genre));
    out.push_str(&format!(
        "Target: {} LUFS, plus or minus {} LU\n",
        db(saved.target),
        db(saved.tolerance)
    ));
    out.push_str(&format!("Duration: {} s\n", seconds(saved.duration)));

    section(&mut out, "LOUDNESS");
    out.push_str(&format!("Integrated: {} LUFS\n", db(saved.integrated)));
    out.push_str(&format!(
        "Momentary max: {} LUFS (the loudest 400 ms block)\n",
        db(saved.momentary_max)
    ));
    out.push_str(&format!(
        "Short-term max: {} LUFS (the loudest 3 s window)\n",
        db(saved.short_term_max)
    ));
    if !saved.curve.is_empty() {
        out.push('\n');
        out.push_str("The table below is the integrated value of everything up to that\n");
        out.push_str("second, not a momentary reading.\n\n");
        out.push_str(&format!("{:<9}{}\n", "Time", "Integrated so far"));
        for (i, value) in saved.curve.iter().enumerate() {
            out.push_str(&format!("{:<9}{}\n", clock(i as f64), curve_lufs(*value)));
        }
    }

    section(&mut out, "TRUE PEAK");
    out.push_str(&format!(
        "True Peak: {} dBTP (+{} oversampling)\n",
        db(saved.true_peak),
        oversampling(saved.sample_rate)
    ));
    out.push_str(&format!("Sample Peak: {} dBFS\n", db(saved.sample_peak)));
    out.push_str(&format!(
        "Peak to loudness: {} LU (true peak minus integrated)\n",
        db(saved.true_peak - saved.integrated)
    ));

    section(&mut out, "LRA");
    out.push_str(&format!("LRA: {} LU\n", db(saved.lra)));
    out.push_str(&format!("LRA low: {} LUFS\n", db(saved.lra_low)));
    out.push_str(&format!("LRA high: {} LUFS\n", db(saved.lra_high)));

    section(&mut out, "VERDICT");
    out.push_str(&format!("{}\n", verdict_line(saved)));

    section(&mut out, "REFERENCE");
    match &saved.reference {
        Some(reference) => {
            out.push_str(&format!("File: {}\n", reference.name));
            out.push_str(&format!(
                "Integrated: {} LUFS (main track {})\n",
                db(reference.integrated),
                signed(saved.integrated - reference.integrated)
            ));
            out.push_str(&format!(
                "True Peak: {} dBTP (main track {})\n",
                db(reference.true_peak),
                signed(saved.true_peak - reference.true_peak)
            ));
            out.push_str(&format!(
                "LRA: {} LU (main track {})\n",
                db(reference.lra),
                signed(saved.lra - reference.lra)
            ));
        }
        None => out.push_str("None loaded.\n"),
    }

    section(&mut out, "STREAMING");
    out.push_str(&row(&format!(
        "{:<14}{:<11}{:<10}{}",
        "Service", "Target", "Result", "Clips"
    )));
    for service in SERVICES {
        let change = service_change(service, saved.integrated);
        // where the track lands on that service, and its peak after the move.
        let lands = saved.integrated + change;
        let peak = saved.true_peak + change;
        out.push_str(&row(&format!(
            "{:<14}{:<11}{:<10}{}",
            service.name,
            db(service.target),
            db(lands),
            if peak > 0.0 { "clips" } else { "" }
        )));
    }

    section(&mut out, "ANALYSIS");
    out.push_str("Standard: ITU-R BS.1770-4 loudness and true peak, EBU R128 gating.\n");
    out.push_str("The LFE channel is not counted, as the standard requires.\n");
    out.push_str(&format!("Sample rate: {} Hz\n", saved.sample_rate));
    out.push_str(&format!("Channels: {}\n", saved.channels.max(1)));
    out.push_str(&format!("Block: {BLOCK_MS} ms\n"));
    out.push_str(&format!("Step: {STEP_MS} ms\n"));
    out.push_str(&format!("Short-term window: {SHORT_TERM_S:.1} s\n"));
    out
}

/// a heading in capitals with a thin line of dashes under it, and a blank
/// line above.
fn section(out: &mut String, name: &str) {
    out.push('\n');
    out.push_str(name);
    out.push('\n');
    for _ in 0..name.chars().count() {
        out.push('-');
    }
    out.push('\n');
}

/// one row of the streaming table, without the spaces that would trail a short
/// last column.
fn row(line: &str) -> String {
    format!("{}\n", line.trim_end())
}

/// the verdict as a sentence, with the distance to the target. a track with
/// no reading gets no verdict.
fn verdict_line(saved: &Saved) -> String {
    let Some(verdict) = saved.verdict else {
        let reason = if saved.duration < 0.4 {
            "the file is too short for one 400 ms block"
        } else {
            "every block was below the -70 LUFS gate"
        };
        return format!("Verdict: no reading, {reason}");
    };
    let diff = saved.integrated - saved.target;
    let word = match verdict {
        Verdict::Ok => "on target",
        Verdict::BitQuiet => "a little quiet",
        Verdict::TooQuiet => "quiet",
        Verdict::BitLoud => "a little loud",
        Verdict::TooLoud => "loud",
    };
    let distance = if verdict == Verdict::Ok {
        format!("{} LU from the target", signed(diff))
    } else if diff < 0.0 {
        format!("{} LU below the target", db(diff))
    } else {
        format!("{} LU above the target", db(diff))
    };
    format!("Verdict: {word}, {distance}")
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

/// the true peak rate over the rate of the file, as the app reads it.
fn oversampling(sample_rate: u32) -> String {
    format!(
        "{:.1}x to {} kHz",
        PEAK_RATE as f64 / sample_rate.max(1) as f64,
        PEAK_RATE / 1000
    )
}

/// one decimal with its unit, or an en dash where the curve has no reading
/// yet.
fn curve_lufs(value: f32) -> String {
    if value.is_finite() && value > f32::MIN {
        format!("{value:.1} LUFS")
    } else {
        "\u{2013} LUFS".to_string()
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
            verdict: Some(Verdict::from_diff(0.3, 1.5)),
            integrated: -8.2,
            true_peak: -0.4,
            sample_peak: -0.6,
            momentary_max: -6.4,
            short_term_max: -7.1,
            lra: 5.4,
            lra_low: -12.0,
            lra_high: -6.6,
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
        assert!(text.starts_with(&format!("saintMeter {}\n\n", env!("CARGO_PKG_VERSION"))));
        assert!(text.contains(
            "This file was written by saintMeter, a free loudness meter, after it analysed\n\
             the track named below.\n"
        ));
        assert!(text.contains("https://github.com/renderdrx-cmd/saintmeter-native\n"));
        for line in [
            "File: mix.wav",
            "TRACK",
            "-----",
            "Genre: techno",
            "Target: -8.5 LUFS, plus or minus 1.5 LU",
            "Duration: 225.00 s",
            "LOUDNESS",
            "--------",
            "Integrated: -8.2 LUFS",
            "Momentary max: -6.4 LUFS (the loudest 400 ms block)",
            "Short-term max: -7.1 LUFS (the loudest 3 s window)",
            "The table below is the integrated value of everything up to that",
            "second, not a momentary reading.",
            "Time     Integrated so far",
            "0:00     -8.2 LUFS",
            "0:01     -8.4 LUFS",
            "0:02     -8.0 LUFS",
            "TRUE PEAK",
            "---------",
            "True Peak: -0.4 dBTP (+4.0x to 192 kHz oversampling)",
            "Sample Peak: -0.6 dBFS",
            "Peak to loudness: 7.8 LU (true peak minus integrated)",
            "LRA",
            "---",
            "LRA: 5.4 LU",
            "LRA low: -12.0 LUFS",
            "LRA high: -6.6 LUFS",
            "VERDICT",
            "-------",
            "Verdict: on target, +0.3 LU from the target",
            "REFERENCE",
            "---------",
            "File: ref.wav",
            "Integrated: -14.0 LUFS (main track +5.8)",
            "True Peak: -1.0 dBTP (main track +0.6)",
            "LRA: 6.0 LU (main track -0.6)",
            "STREAMING",
            "---------",
            "Service       Target     Result    Clips",
            "ANALYSIS",
            "--------",
            "Standard: ITU-R BS.1770-4 loudness and true peak, EBU R128 gating.",
            "The LFE channel is not counted, as the standard requires.",
            "Sample rate: 48000 Hz",
            "Channels: 2",
            "Block: 400 ms",
            "Step: 100 ms",
            "Short-term window: 3.0 s",
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "missing {line:?} in\n{text}"
            );
        }
        // the app line carries the version of this build.
        assert!(text.contains(&format!("App: saintMeter {}\n", env!("CARGO_PKG_VERSION"))));
        // spotify turns this one down: -8.2 to -14, with no clip.
        let spotify = text.lines().find(|l| l.starts_with("spotify")).unwrap();
        assert_eq!(&spotify[14..19], "-14.0", "{spotify:?}");
        assert_eq!(&spotify[25..30], "-14.0", "{spotify:?}");
        // no row of this table clips.
        assert!(!text.contains("clips"));
        // every heading is in capitals, with a blank line above it and a line
        // of dashes under it.
        for heading in [
            "TRACK",
            "LOUDNESS",
            "TRUE PEAK",
            "LRA",
            "VERDICT",
            "REFERENCE",
            "STREAMING",
            "ANALYSIS",
        ] {
            let dashes = "-".repeat(heading.len());
            assert!(
                text.contains(&format!("\n\n{heading}\n{dashes}\n")),
                "no heading {heading:?} in\n{text}"
            );
        }
        // the table lines up: every row starts its target and result at the
        // same column, with spaces and no tabs.
        for name in [
            "spotify",
            "apple music",
            "youtube",
            "tidal",
            "amazon music",
            "deezer",
        ] {
            let row = text
                .lines()
                .find(|l| l.starts_with(name))
                .unwrap_or_else(|| panic!("no row for {name} in\n{text}"));
            assert_eq!(&row[14..15], "-", "column of the target {row:?}");
            assert_eq!(&row[25..26], "-", "column of the result {row:?}");
            assert_eq!(row.len(), row.trim_end().len(), "trailing space {row:?}");
        }
        // no tabs, no csv, no markup.
        assert!(!text.contains('\t'));
        assert!(!text.contains('"'));
        assert!(!text.contains('|'));
        assert!(!text.contains('#'));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn the_saved_text_works_without_a_reference() {
        let saved = Saved {
            name: "a.flac",
            genre: "jazz",
            target: -12.5,
            tolerance: 1.5,
            verdict: Some(Verdict::from_diff(-4.0, 1.5)),
            integrated: -16.5,
            true_peak: -0.2,
            sample_peak: -0.5,
            momentary_max: -15.0,
            short_term_max: -15.6,
            lra: 9.0,
            lra_low: -20.0,
            lra_high: -11.0,
            duration: 61.5,
            sample_rate: 44_100,
            channels: 1,
            curve: &[],
            reference: None,
        };
        let text = document(&saved);
        // the section stays, and says there is nothing in it.
        assert!(text.contains("\n\nREFERENCE\n---------\nNone loaded.\n"));
        assert!(text.contains("Verdict: quiet, -4.0 LU below the target"));
        // spotify turns a quiet track up: -16.5 to -14, peak 2.3 above 0.
        let spotify = text.lines().find(|l| l.starts_with("spotify")).unwrap();
        assert_eq!(&spotify[35..], "clips", "{spotify:?}");
        // a rate that is no exact multiple keeps one decimal.
        assert!(text.contains("True Peak: -0.2 dBTP (+4.4x to 192 kHz oversampling)"));
        // no curve, no empty list under it.
        assert!(!text.contains("Time     Integrated so far"));
    }

    #[test]
    fn a_missing_number_is_a_dash_not_zero() {
        let saved = Saved {
            name: "none.wav",
            genre: "pop",
            target: -9.5,
            tolerance: 1.5,
            verdict: None,
            integrated: f64::NEG_INFINITY,
            true_peak: f64::NEG_INFINITY,
            sample_peak: f64::NEG_INFINITY,
            momentary_max: f64::NEG_INFINITY,
            short_term_max: f64::NEG_INFINITY,
            lra: f64::NEG_INFINITY,
            lra_low: f64::NEG_INFINITY,
            lra_high: f64::NEG_INFINITY,
            duration: 0.0,
            sample_rate: 44_100,
            channels: 2,
            curve: &[f32::MIN, -3.0],
            reference: None,
        };
        let text = document(&saved);
        assert!(text.contains("Integrated: \u{2013} LUFS"));
        // a file with no reading gets no verdict, and no zero for lra.
        assert!(text.contains("Verdict: no reading, the file is too short for one 400 ms block"));
        assert!(text.contains("LRA: \u{2013} LU"));
        assert!(text.contains("Momentary max: \u{2013} LUFS"));
        assert!(text.contains("spotify       -14.0      \u{2013}\n"));
        // a point of the curve with no reading yet is a dash too.
        assert!(text.contains("0:00     \u{2013} LUFS"));
        assert!(text.contains("0:01     -3.0 LUFS"));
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
