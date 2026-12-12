// the list of formats in the README, checked against real files: wav, mp3,
// aiff, flac, ogg and m4a are read, wma is not read, and a file that is not
// audio gives a plain error instead of a panic.
//
// a machine without ffmpeg, or an ffmpeg build without one of the encoders,
// skips that format and says so: the point of the test is to keep the README
// honest on the machine it runs on.
//
// cargo test --test readable

mod support;

use std::path::PathBuf;
use std::process::Command;

use saintmeter::audio::decode::decode;
use support::ffmpeg_or_skip;

/// one second of a 1 khz tone at 44.1 khz, two channels, in the named format.
fn make(bin: &str, name: &str, codec: &[&str]) -> Option<PathBuf> {
    let path = std::env::temp_dir().join(format!("saintmeter-readable-{name}"));
    let _ = std::fs::remove_file(&path);
    let ok = Command::new(bin)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:sample_rate=44100:duration=1",
            "-ac",
            "2",
        ])
        .args(codec)
        .arg(&path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("readable: skipped {name}, this ffmpeg cannot write it");
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(path)
}

#[test]
fn the_formats_the_readme_names_are_read() {
    let Some(bin) = ffmpeg_or_skip("readable") else {
        return;
    };
    let cases: [(&str, &[&str]); 6] = [
        ("a.wav", &["-c:a", "pcm_s16le"]),
        ("a.mp3", &["-c:a", "libmp3lame", "-b:a", "192k"]),
        ("a.aiff", &["-c:a", "pcm_s16be"]),
        ("a.flac", &["-c:a", "flac"]),
        ("a.ogg", &["-c:a", "libvorbis"]),
        ("a.m4a", &["-c:a", "aac", "-b:a", "192k"]),
    ];
    let mut read = 0;
    for (name, codec) in cases {
        let Some(path) = make(&bin, name, codec) else {
            continue;
        };
        let track = decode(&path).unwrap_or_else(|e| panic!("{name} was not read: {e}"));
        assert!(track.frames() > 40_000, "{name} frames {}", track.frames());
        assert_eq!(track.channels, 2, "{name} channels");
        assert!(track.sample_rate > 8000, "{name} rate");
        let _ = std::fs::remove_file(&path);
        read += 1;
    }
    assert!(read >= 3, "only {read} formats could be checked here");
}

#[test]
fn a_wma_file_is_not_read() {
    let Some(bin) = ffmpeg_or_skip("readable") else {
        return;
    };
    let path = std::env::temp_dir().join("saintmeter-readable-a.wma");
    let _ = std::fs::remove_file(&path);
    let ok = Command::new(&bin)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:sample_rate=44100:duration=1",
            "-ac",
            "2",
            "-c:a",
            "wmav2",
        ])
        .arg(&path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("readable: skipped wma, this ffmpeg cannot write it");
        return;
    }
    // the decoder must say no, not panic and not read it half way.
    assert!(decode(&path).is_err(), "wma was read");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_file_that_is_not_audio_is_a_clear_error() {
    let path = std::env::temp_dir().join("saintmeter-readable-notaudio.wav");
    std::fs::write(&path, b"this is not audio at all, only text").unwrap();
    let err = match decode(&path) {
        Ok(_) => panic!("text was read as audio"),
        Err(e) => e,
    };
    assert!(!err.is_empty(), "no reason given");
    let _ = std::fs::remove_file(&path);
}
