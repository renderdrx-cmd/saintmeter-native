// audit only: no assertions of its own beyond "it ran". prints our numbers next
// to ffmpeg's ebur128 on reference signals, so the audit report can cite both.
//
// cargo test --test audit_reference -- --nocapture

mod support;

use std::process::Command;

use saintmeter::loudness::{self, peak};
use support::*;

/// ffmpeg's summary, as text, so "-inf" and "nan" do not break the read.
fn ffmpeg_numbers(bin: &str, path: &std::path::Path) -> (String, String, String, String) {
    let out = Command::new(bin)
        .args(["-hide_banner", "-nostdin", "-nostats", "-i"])
        .arg(path)
        .args(["-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()
        .expect("ffmpeg did not run");
    let text = String::from_utf8_lossy(&out.stderr).to_string();
    let mut i = "-".to_string();
    let mut lra = "-".to_string();
    let mut peak = "-".to_string();
    let mut m = "-".to_string();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("I:") {
            i = rest.split_whitespace().next().unwrap_or("-").to_string();
        } else if let Some(rest) = line.strip_prefix("LRA:") {
            lra = rest.split_whitespace().next().unwrap_or("-").to_string();
        } else if let Some(rest) = line.strip_prefix("Peak:") {
            peak = rest.split_whitespace().next().unwrap_or("-").to_string();
        } else if line.contains("M:") && line.contains("LUFS") {
            // the verbose timeline, when it is there: keep the largest M.
            let part = line.split("M:").nth(1).unwrap_or("");
            let value = part.split_whitespace().next().unwrap_or("");
            if let Ok(v) = value.parse::<f64>() {
                let best = m.parse::<f64>().unwrap_or(f64::NEG_INFINITY);
                m = format!("{:.2}", v.max(best));
            }
        }
    }
    (i, lra, peak, m)
}

fn db(x: f64) -> String {
    if x.is_finite() {
        format!("{x:.2}")
    } else {
        "-inf".to_string()
    }
}

fn stereo_tone(freq: f64, dbfs: f64, seconds: f64, phase: f64) -> Vec<f32> {
    let amp = 10f64.powf(dbfs / 20.0);
    let frames = (RATE as f64 * seconds) as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * freq * t + phase).sin() * amp) as f32;
        out.push(v);
        out.push(v);
    }
    out
}

fn report(name: &str, samples: &[f32], channels: usize, rate: u32) {
    let Some(bin) = ffmpeg() else {
        println!("{name}: no ffmpeg");
        return;
    };
    let dir = temp_dir(name);
    let wav = dir.join("a.wav");
    write_wav(&wav, samples, channels, rate);
    let ours = loudness::analyze(samples, channels, rate);
    let ours_sp = 20.0 * peak::sample_peak(samples).log10();
    let (their_i, their_lra, their_tp, their_m) = ffmpeg_numbers(&bin, &wav);
    println!(
        "{:<22} ours  I {:>8}  LRA {:>6} ({:>7} to {:>7})  TP {:>8}  SP {:>8} | ffmpeg I {:>8}  LRA {:>6}  TP {:>8}  M {:>8}",
        name,
        db(ours.integrated),
        db(ours.lra),
        db(ours.lra_low),
        db(ours.lra_high),
        db(ours.true_peak),
        db(ours_sp),
        their_i,
        their_lra,
        their_tp,
        their_m
    );
    clean(&dir);
}

/// the k-weighting coefficients at 48 khz against table 1 of bs.1770-4, and the
/// exact numbers behind a few display values.
#[test]
fn coefficients_and_rounding() {
    let (b, a) = saintmeter::loudness::filter::coefficients(48_000.0);
    // bs.1770-4 table 1: the stage 1 shelf and the stage 2 high pass, 48 khz.
    let want_b = [1.53512485958697, -2.69169618940638, 1.19839281085285];
    let want_a = [1.0, -1.69065929318241, 0.73248077421585];
    println!("ours shelf b {:?}", &b[..3]);
    println!("ours shelf a {:?}", &a[..3]);
    println!("bs.1770 b {:?}", want_b);
    println!("bs.1770 a {:?}", want_a);
    // the combined fourth order filter cannot be read straight off, so the
    // shelf and rlb are checked through their response instead.
    println!(
        "combined b (4th order) {:?}\ncombined a (4th order) {:?}",
        b, a
    );

    let tone = stereo_tone(1000.0, -23.0, 10.0, 0.0);
    let ours = loudness::analyze(&tone, 2, RATE);
    println!(
        "-23 tone: integrated {:.4} -> shown {:.1} | true peak {:.4} -> shown {:.1}",
        ours.integrated, ours.integrated, ours.true_peak, ours.true_peak
    );
    let full = loudness::analyze(&stereo_tone(1000.0, 0.0, 10.0, 0.0), 2, RATE);
    println!(
        "0 dbfs tone: integrated {:.4} -> shown {:.1} | true peak {:.4} -> shown {:.1}",
        full.integrated, full.integrated, full.true_peak, full.true_peak
    );
}

#[test]
fn edge_signals() {
    // nyquist: alternate samples, the true peak is ambiguous there.
    let mut nyquist = Vec::new();
    for i in 0..RATE as usize * 3 {
        let v = if i % 2 == 0 { 0.5f32 } else { -0.5 };
        nyquist.push(v);
        nyquist.push(v);
    }
    report("nyquist 24k", &nyquist, 2, RATE);

    // a dc offset on top of a tone: the high pass must remove the dc.
    let mut dc = Vec::new();
    for i in 0..RATE as usize * 5 {
        let t = i as f64 / RATE as f64;
        let v = (0.5 + (std::f64::consts::TAU * 1000.0 * t).sin() * 0.5 * 0.0708) as f32;
        dc.push(v);
        dc.push(v);
    }
    report("dc offset + tone", &dc, 2, RATE);

    // an fs/4 tone that starts at sample zero: the peak of the first cycle is
    // inside the first samples, where the kernel has no room.
    let mut start = Vec::new();
    for i in 0..RATE as usize / 5 {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * 12_000.0 * t + std::f64::consts::FRAC_PI_4).sin() * 0.5)
            as f32;
        start.push(v);
        start.push(v);
    }
    report("peak at sample zero", &start, 2, RATE);

    // the peak of the whole file sits in the last samples.
    let mut end = start.clone();
    end.resize(start.len() + RATE as usize / 5 * 2, 0.0);
    report("peak then silence", &end, 2, RATE);

    // a tone that starts at full level at sample zero, the way a track with no
    // fade in starts: the file itself is a step there.
    let mut abrupt = Vec::new();
    for i in 0..44_100 {
        let t = i as f64 / 44_100.0;
        let v = ((std::f64::consts::TAU * 12_000.0 * t).sin() * 0.5) as f32;
        abrupt.push(v);
        abrupt.push(v);
    }
    report("abrupt start 44.1k", &abrupt, 2, 44_100);
}

#[test]
fn reference_signals() {
    // 1. silence.
    report(
        "silence 10s",
        &vec![0.0f32; RATE as usize * 10 * 2],
        2,
        RATE,
    );

    // 2. ebu 3341 case 1: 1 khz, peak -23 dbfs, both channels.
    report(
        "tone -23 stereo",
        &stereo_tone(1000.0, -23.0, 5.0, 0.0),
        2,
        RATE,
    );

    // 3. the same tone as a one channel file.
    let mono: Vec<f32> = stereo_tone(1000.0, -23.0, 5.0, 0.0)
        .chunks(2)
        .map(|pair| pair[0])
        .collect();
    report("tone -23 mono", &mono, 1, RATE);

    let mut left_only = Vec::new();
    for (i, s) in stereo_tone(1000.0, -23.0, 5.0, 0.0).iter().enumerate() {
        left_only.push(if i % 2 == 0 { *s } else { 0.0 });
    }
    report("tone -23 left only", &left_only, 2, RATE);

    // 4. full scale.
    report(
        "tone 0 dbfs stereo",
        &stereo_tone(1000.0, 0.0, 5.0, 0.0),
        2,
        RATE,
    );

    // 5. one sample at full scale, in an otherwise silent file.
    let mut impulse = vec![0.0f32; RATE as usize * 3 * 2];
    impulse[RATE as usize * 2] = 1.0;
    report("impulse full scale", &impulse, 2, RATE);

    // 6. fs/4 tone with a 45 degree phase: every sample misses the peak.
    report(
        "intersample fs/4 48k",
        &stereo_tone(12_000.0, -6.0, 5.0, std::f64::consts::FRAC_PI_4),
        2,
        RATE,
    );

    // the same at 44.1 khz, where 192 khz is not an integer multiple.
    let mut s44 = Vec::new();
    for i in 0..44_100 * 5 {
        let t = i as f64 / 44_100.0;
        let v = ((std::f64::consts::TAU * 11_025.0 * t + std::f64::consts::FRAC_PI_4).sin() * 0.5)
            as f32;
        s44.push(v);
        s44.push(v);
    }
    report("intersample fs/4 44k", &s44, 2, 44_100);

    // 7. very short files.
    report("tone 0.2 s", &stereo_tone(1000.0, -23.0, 0.2, 0.0), 2, RATE);
    report(
        "tone 0.45 s",
        &stereo_tone(1000.0, -23.0, 0.45, 0.0),
        2,
        RATE,
    );

    // 8. a 15 lu step, for lra.
    let mut step = stereo_tone(1000.0, -20.0, 4.0, 0.0);
    step.extend(stereo_tone(1000.0, -35.0, 4.0, 0.0));
    report("lra step 15 lu", &step, 2, RATE);

    // 9. quiet intro, loud body.
    let mut intro = stereo_tone(1000.0, -60.0, 10.0, 0.0);
    intro.extend(stereo_tone(1000.0, -9.0, 10.0, 0.0));
    report("quiet intro loud", &intro, 2, RATE);

    // 10. huge range: -60 then -3.
    let mut wide = stereo_tone(1000.0, -60.0, 10.0, 0.0);
    wide.extend(stereo_tone(1000.0, -3.0, 10.0, 0.0));
    report("range 57 lu", &wide, 2, RATE);

    // 11. a hard clipped sine.
    let mut clipped = Vec::new();
    for i in 0..RATE as usize * 5 {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * 1000.0 * t).sin() * 2.5).clamp(-1.0, 1.0) as f32;
        clipped.push(v);
        clipped.push(v);
    }
    report("clipped sine", &clipped, 2, RATE);

    // 12. 5.1 with a loud lfe: bs.1770 does not count the lfe.
    let mut six = Vec::new();
    for i in 0..RATE as usize * 5 {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * 1000.0 * t).sin() * 0.1) as f32;
        let lfe = ((std::f64::consts::TAU * 60.0 * t).sin() as f32) * 0.9;
        six.extend_from_slice(&[v, v, v, lfe, v, v]);
    }
    report("5.1 loud lfe", &six, 6, RATE);

    // 12b. 7.1: a tone in the last pair only (the back surrounds).
    let mut eight = vec![0.0f32; RATE as usize * 5 * 8];
    for i in 0..RATE as usize * 5 {
        let t = i as f64 / RATE as f64;
        let v = ((std::f64::consts::TAU * 1000.0 * t).sin() * 0.1) as f32;
        eight[i * 8 + 6] = v;
        eight[i * 8 + 7] = v;
    }
    report("7.1 back surrounds", &eight, 8, RATE);

    // 13. 96 khz, where 192 khz is a 2x oversample.
    let mut s96 = Vec::new();
    for i in 0..96_000 * 3 {
        let t = i as f64 / 96_000.0;
        let v = ((std::f64::consts::TAU * 1000.0 * t + 0.7).sin() * 0.25) as f32;
        s96.push(v);
        s96.push(v);
    }
    report("tone 96k", &s96, 2, 96_000);

    // 14. what the app says about a file too short for one block, and about
    // silence: both give an integrated of -inf, which the verdict reads as
    // "too quiet".
    use saintmeter::model::Verdict;
    let v = Verdict::from_diff(f64::NEG_INFINITY, 1.5);
    println!("verdict for a -inf reading: {v:?} ({})", v.word());

    // 15. the momentary and short-term maxima of a steady tone, and of a track
    // with a loud part in it.
    let tone = stereo_tone(1000.0, -23.0, 10.0, 0.0);
    let a = loudness::analyze(&tone, 2, RATE);
    println!(
        "-23 tone: momentary max {:.2} LUFS, short-term max {:.2} LUFS",
        a.momentary_max, a.short_term_max
    );
    let mut stepped = stereo_tone(1000.0, -30.0, 5.0, 0.0);
    stepped.extend(stereo_tone(1000.0, -12.0, 5.0, 0.0));
    let b = loudness::analyze(&stepped, 2, RATE);
    println!(
        "-30 then -12: momentary max {:.2} LUFS, short-term max {:.2} LUFS, LRA {:.2} LU ({:.2} to {:.2})",
        b.momentary_max, b.short_term_max, b.lra, b.lra_low, b.lra_high
    );
}
