// the engine must agree with `ffmpeg -af ebur128=peak=true` on the same file:
// integrated and lra within 0.1 lu, true peak within 0.1 db.

mod support;

use saintmeter::loudness;
use support::*;

fn check(name: &str, samples: &[f32]) {
    let Some(bin) = ffmpeg_or_skip(name) else {
        return;
    };
    let dir = temp_dir(name);
    let wav = dir.join(format!("{name}.wav"));
    write_wav(&wav, samples, CHANNELS, RATE);

    let ours = loudness::analyze(samples, CHANNELS, RATE);
    let theirs = measure_ffmpeg(&bin, &wav);

    println!(
        "{name}: ours i {:.2} lra {:.2} tp {:.2} | ffmpeg i {:.2} lra {:.2} tp {:.2}",
        ours.integrated, ours.lra, ours.true_peak, theirs.integrated, theirs.lra, theirs.true_peak
    );

    let di = (ours.integrated - theirs.integrated).abs();
    let dl = (ours.lra - theirs.lra).abs();
    let dp = (ours.true_peak - theirs.true_peak).abs();
    assert!(di <= 0.1, "{name}: integrated off by {di:.3} lu");
    assert!(dl <= 0.1, "{name}: lra off by {dl:.3} lu");
    assert!(dp <= 0.1, "{name}: true peak off by {dp:.3} db");

    clean(&dir);
}

#[test]
fn sine_minus_6() {
    check("sine", &tone());
}

#[test]
fn pink_noise() {
    check("pink", &pink());
}

#[test]
fn quiet_dynamic() {
    check("dynamic", &dynamic());
}

#[test]
fn loud_limited() {
    check("limited", &limited());
}

#[test]
fn intersample_peaks() {
    check("intersample", &intersample());
}

/// a 44.1 khz file, where 192 khz is not an integer oversample.
#[test]
fn sine_at_44100() {
    let Some(bin) = ffmpeg_or_skip("sine 44.1k") else {
        return;
    };
    let dir = temp_dir("44100");
    // 50 ms fades, so neither engine picks up its own start transient.
    let mut samples = Vec::new();
    let frames = 44_100 * 10;
    for i in 0..frames {
        let t = i as f64 / 44_100.0;
        let env = (t / 0.05).min(1.0).min(((10.0 - t) / 0.05).min(1.0));
        let v = ((std::f64::consts::TAU * 12_000.0 * t + 0.6).sin() * 0.5 * env) as f32;
        samples.push(v);
        samples.push(v);
    }
    let wav = dir.join("a.wav");
    write_wav(&wav, &samples, 2, 44_100);
    let ours = loudness::analyze(&samples, 2, 44_100);
    let theirs = measure_ffmpeg(&bin, &wav);
    println!(
        "44.1k: ours i {:.2} tp {:.2} | ffmpeg i {:.2} tp {:.2}",
        ours.integrated, ours.true_peak, theirs.integrated, theirs.true_peak
    );
    assert!((ours.integrated - theirs.integrated).abs() <= 0.1);
    assert!((ours.lra - theirs.lra).abs() <= 0.1);
    // a plain 0.5 sine peaks at -6.02. ffmpeg reads about 0.2 low here, because
    // its 44.1 to 192 khz converter droops a little at this ratio.
    assert!(
        (ours.true_peak + 6.02).abs() <= 0.1,
        "true peak {}",
        ours.true_peak
    );
    clean(&dir);
}
