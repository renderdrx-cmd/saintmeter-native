// shared helpers for the integration tests: test signals, a wav writer and
// a runner for ffmpeg. no outside audio files are used anywhere.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

/// 32 bit float wav: the samples reach both engines unchanged.
pub fn write_wav(path: &Path, samples: &[f32], channels: usize, rate: u32) {
    let channels = channels as u16;
    let block = channels * 4;
    let data_len = (samples.len() * 4) as u32;
    let mut buf = Vec::with_capacity(data_len as usize + 44);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&3u16.to_le_bytes()); // ieee float
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&rate.to_le_bytes());
    buf.extend_from_slice(&(rate * block as u32).to_le_bytes());
    buf.extend_from_slice(&block.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, buf).unwrap();
}

pub fn temp_dir(name: &str) -> PathBuf {
    // KEEP=1 leaves the files behind, for when a number needs a close look.
    if std::env::var("KEEP").as_deref() == Ok("1") {
        let dir = std::env::temp_dir().join("saintmeter-tests").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        return dir;
    }
    let dir = std::env::temp_dir().join(format!("saintmeter-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sine_into(out: &mut Vec<f32>, freq: f64, dbfs: f64, seconds: f64, phase: f64, channels: usize) {
    let amp = 10f64.powf(dbfs / 20.0);
    let frames = (RATE as f64 * seconds) as usize;
    for i in 0..frames {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * freq * t + phase).sin() * amp) as f32;
        for _ in 0..channels {
            out.push(v);
        }
    }
}

/// 1 khz sine at -6 dbfs.
pub fn tone() -> Vec<f32> {
    let mut out = Vec::new();
    sine_into(&mut out, 1000.0, -6.0, 10.0, 0.0, CHANNELS);
    out
}

/// pink noise, deterministic, about -20 dbfs rms.
pub fn pink() -> Vec<f32> {
    let mut out = Vec::new();
    let mut state = 0x1234_5678u32;
    let mut b = [0.0f64; 7];
    for i in 0..RATE as usize * 10 {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let white = (state as f64 / u32::MAX as f64) * 2.0 - 1.0;
        // paul kellet's pink filter.
        b[0] = 0.99886 * b[0] + white * 0.0555179;
        b[1] = 0.99332 * b[1] + white * 0.0750759;
        b[2] = 0.96900 * b[2] + white * 0.1538520;
        b[3] = 0.86650 * b[3] + white * 0.3104856;
        b[4] = 0.55000 * b[4] + white * 0.5329522;
        b[5] = -0.7616 * b[5] - white * 0.0168980;
        let v = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.5362;
        b[6] = white * 0.115926;
        // a slow level drift, so the range is a real number and not a rounding
        // edge on both sides.
        let env = 0.6 + 0.4 * (std::f64::consts::TAU * i as f64 / (RATE as f64 * 3.0)).sin();
        let v = (v * 0.16 * env).clamp(-1.0, 1.0) as f32;
        for _ in 0..CHANNELS {
            out.push(v);
        }
    }
    out
}

/// ten one second sections, quiet to loud, so the range is real.
pub fn dynamic() -> Vec<f32> {
    let levels = [
        -45.0, -30.0, -22.0, -35.0, -18.0, -40.0, -28.0, -20.0, -38.0, -25.0,
    ];
    let mut out = Vec::new();
    for (i, db) in levels.iter().enumerate() {
        sine_into(&mut out, 500.0 + i as f64 * 50.0, *db, 1.0, 0.0, CHANNELS);
    }
    out
}

/// a sine pushed 8 db into a hard limiter: loud, and full of harmonics.
pub fn limited() -> Vec<f32> {
    let mut out = Vec::new();
    let frames = RATE as usize * 10;
    for i in 0..frames {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * 1000.0 * t).sin() * 2.5).clamp(-1.0, 1.0) as f32;
        for _ in 0..CHANNELS {
            out.push(v);
        }
    }
    out
}

/// near nyquist tones with an offset phase: the samples miss the peaks, so
/// true peak must be higher than sample peak.
pub fn intersample() -> Vec<f32> {
    let mut out = Vec::new();
    for i in 0..10 {
        let phase = 0.3 + i as f64 * 0.4;
        sine_into(&mut out, 12_000.0, -3.0, 0.5, phase, CHANNELS);
        sine_into(&mut out, 11_900.0, -3.0, 0.5, phase + 1.0, CHANNELS);
    }
    out
}

/// remove a test folder unless KEEP=1.
pub fn clean(dir: &Path) {
    if std::env::var("KEEP").as_deref() != Ok("1") {
        let _ = std::fs::remove_dir_all(dir);
    }
}

pub fn ffmpeg() -> Option<String> {
    if let Ok(path) = std::env::var("FFMPEG")
        && Path::new(&path).exists()
    {
        return Some(path);
    }
    let path = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let ok = Command::new(path)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    ok.then(|| path.to_string())
}

/// the parity tests need ffmpeg. ci sets this, so a missing ffmpeg fails there
/// instead of passing quietly.
pub fn ffmpeg_or_skip(test: &str) -> Option<String> {
    match ffmpeg() {
        Some(bin) => Some(bin),
        None => {
            assert!(
                std::env::var("SAINTMETER_REQUIRE_FFMPEG").as_deref() != Ok("1"),
                "{test}: ffmpeg is required but was not found"
            );
            eprintln!("{test}: skipped, ffmpeg not found");
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Measured {
    pub integrated: f64,
    pub lra: f64,
    pub true_peak: f64,
}

/// run ffmpeg's ebur128 filter and read its summary.
pub fn measure_ffmpeg(bin: &str, path: &Path) -> Measured {
    let out = Command::new(bin)
        .args(["-hide_banner", "-nostdin", "-nostats", "-i"])
        .arg(path)
        .args(["-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()
        .expect("ffmpeg did not run");
    let text = String::from_utf8_lossy(&out.stderr);
    let mut m = Measured {
        integrated: f64::NAN,
        lra: f64::NAN,
        true_peak: f64::NAN,
    };
    for line in text.lines() {
        let line = line.trim();
        let (key, value) = match line.split_once(':') {
            Some(pair) => pair,
            None => continue,
        };
        let value: f64 = value
            .split_whitespace()
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(f64::NAN);
        match key {
            "I" => m.integrated = value,
            "LRA" => m.lra = value,
            "Peak" => m.true_peak = value,
            _ => {}
        }
    }
    assert!(
        m.integrated.is_finite() && m.lra.is_finite() && m.true_peak.is_finite(),
        "could not read the ffmpeg summary for {path:?}:\n{text}"
    );
    m
}

/// encode with ffmpeg, for the format tests.
pub fn encode(bin: &str, from: &Path, to: &Path, args: &[&str]) {
    let out = Command::new(bin)
        .args(["-hide_banner", "-nostdin", "-y", "-i"])
        .arg(from)
        .args(args)
        .arg(to)
        .output()
        .expect("ffmpeg did not run");
    assert!(
        out.status.success(),
        "ffmpeg encode failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(to.exists(), "ffmpeg made no file at {to:?}");
}
