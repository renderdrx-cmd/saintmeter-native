// every format goes through the real decoder: flac, mp3 and m4a are made here,
// decoded by the app, and the result must measure the same as ffmpeg measures
// on the decoded samples.

mod support;

use saintmeter::audio::decode;
use saintmeter::loudness;
use support::*;

fn try_format(name: &str, ext: &str, args: &[&str]) {
    let Some(bin) = ffmpeg_or_skip(name) else {
        return;
    };
    let dir = temp_dir(name);
    let source = dir.join("source.wav");
    let samples = pink();
    write_wav(&source, &samples, CHANNELS, RATE);

    let encoded = dir.join(format!("encoded.{ext}"));
    encode(&bin, &source, &encoded, args);

    let track = match decode::decode(&encoded) {
        Ok(track) => track,
        Err(e) => panic!("{name}: decode failed: {e}"),
    };
    assert_eq!(track.sample_rate, RATE, "{name}: sample rate");
    assert_eq!(track.channels, CHANNELS, "{name}: channels");
    let expected = samples.len() as f64 / CHANNELS as f64 / RATE as f64;
    assert!(
        (track.duration() - expected).abs() < 0.2,
        "{name}: duration {} expected {expected}",
        track.duration()
    );

    // measure the decoded samples both ways, so a decoder difference cannot
    // hide an engine difference.
    let plain = dir.join("decoded.wav");
    write_wav(&plain, &track.samples, track.channels, track.sample_rate);
    let ours = loudness::analyze(&track.samples, track.channels, track.sample_rate);
    let theirs = measure_ffmpeg(&bin, &plain);
    println!(
        "{name}: i {:.2} vs {:.2}, tp {:.2} vs {:.2}",
        ours.integrated, theirs.integrated, ours.true_peak, theirs.true_peak
    );
    assert!(
        (ours.integrated - theirs.integrated).abs() <= 0.1,
        "{name}: integrated {} vs {}",
        ours.integrated,
        theirs.integrated
    );
    assert!(
        (ours.true_peak - theirs.true_peak).abs() <= 0.1,
        "{name}: true peak {} vs {}",
        ours.true_peak,
        theirs.true_peak
    );

    clean(&dir);
}

#[test]
fn flac() {
    try_format("flac", "flac", &["-c:a", "flac"]);
}

#[test]
fn mp3() {
    try_format("mp3", "mp3", &["-c:a", "libmp3lame", "-b:a", "192k"]);
}

#[test]
fn m4a() {
    try_format("m4a", "m4a", &["-c:a", "aac", "-b:a", "192k"]);
}
