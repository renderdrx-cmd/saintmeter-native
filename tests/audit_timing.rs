// audit only: how long the numbers take for a long track, and how soon the
// first of them can be shown. prints, asserts nothing about the result.
//
// cargo test --release --test audit_timing -- --nocapture

use std::process::Command;
use std::time::Instant;

use saintmeter::loudness::{Meter, Work};

#[test]
fn analysis_time_for_a_ten_minute_track() {
    for rate in [44_100u32, 48_000] {
        let frames = rate as usize * 600;
        let mut samples = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f64 / rate as f64;
            let v = ((std::f64::consts::TAU * 1000.0 * t).sin() * 0.25) as f32;
            samples.push(v);
            samples.push(v);
        }
        let start = Instant::now();
        let mut work = Work::start(&samples, 2, rate);
        let started = start.elapsed();
        let start = Instant::now();
        work.progress(&samples);
        let first = start.elapsed();
        let part = work.meter().full();
        println!(
            "{rate} hz, 10 min stereo: sums in {:.2} s, first part in {:.2} s ({:.1} lufs for \
             {:.1} s of track), whole file in {:.2} s",
            started.as_secs_f64(),
            (started + first).as_secs_f64(),
            part.integrated,
            part.duration,
            started.as_secs_f64() + first.as_secs_f64()
        );
        let start = Instant::now();
        while !work.done() {
            work.progress(&samples);
        }
        let done = start.elapsed();
        let meter = work.meter();
        let full = meter.full();
        let line = meter.line(1.0);
        let read = start.elapsed();
        println!(
            "    rest in {:.2} s, total {:.2} s, integrated {:.2}, true peak {:.2}, {} curve points",
            done.as_secs_f64(),
            (started + first + done).as_secs_f64(),
            full.integrated,
            full.true_peak,
            line.len()
        );

        // the old path: one call, no steps.
        let start = Instant::now();
        let one = Meter::new(&samples, 2, rate);
        let whole = start.elapsed();
        let old = one.full();
        println!(
            "    Meter::new in {:.2} s, integrated {:.2}, true peak {:.2}, same {:.4}",
            whole.as_secs_f64(),
            old.integrated,
            old.true_peak,
            (old.integrated - full.integrated).abs() + (old.true_peak - full.true_peak).abs()
        );
        let _ = read;
    }
}

/// the whole way the app goes: decode a 10 minute file, then the first number
/// and the end of the measure. this is the number a user sees on the clock.
#[test]
fn decode_and_first_number_for_a_ten_minute_file() {
    for (rate, name) in [(48_000, "48k"), (44_100, "44k")] {
        let path = std::env::temp_dir().join(format!("saintmeter-audit-ten-min-{name}.wav"));
        let status = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(format!(
                "sine=frequency=1000:sample_rate={rate}:duration=600"
            ))
            .args(["-ac", "2", "-c:a", "pcm_f32le"])
            .arg(&path)
            .status()
            .expect("ffmpeg did not run");
        assert!(status.success(), "ffmpeg failed");

        let start = Instant::now();
        let track = saintmeter::audio::decode::decode(&path).expect("decode");
        let decoded = start.elapsed();
        let mut work = Work::start(&track.samples, track.channels, track.sample_rate);
        work.progress(&track.samples);
        let first = start.elapsed();
        let part = work.meter().full();
        while !work.done() {
            work.progress(&track.samples);
        }
        let whole = start.elapsed();
        let full = work.meter().full();
        println!(
            "{rate} hz, 10 min stereo file: decode {:.2} s, first number {:.2} s ({:.2} lufs over \
             {:.0} s), whole track {:.2} s, integrated {:.2}, peak {:.2}, peak early {:.2}",
            decoded.as_secs_f64(),
            first.as_secs_f64(),
            part.integrated,
            part.duration,
            whole.as_secs_f64(),
            full.integrated,
            full.true_peak,
            part.true_peak
        );
        let _ = std::fs::remove_file(&path);
    }
}
