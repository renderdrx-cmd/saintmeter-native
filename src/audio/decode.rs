// decode with symphonia. wav, aiff, caf, flac, mp3, m4a/aac, alac, ogg vorbis.
// wma is not supported.

use std::fs::File;
use std::path::{Path, PathBuf};

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// file types the open dialog offers.
pub const EXTENSIONS: &[&str] = &[
    "wav", "aif", "aiff", "caf", "flac", "mp3", "m4a", "aac", "ogg",
];

pub struct Track {
    pub name: String,
    pub path: PathBuf,
    pub sample_rate: u32,
    pub channels: usize,
    /// interleaved f32 samples at the file's own rate.
    pub samples: Vec<f32>,
}

impl Track {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1)
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate.max(1) as f64
    }
}

pub fn decode(path: &Path) -> Result<Track, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;

    let mut samples: Vec<f32> = Vec::new();
    let mut sample_rate = 0u32;
    let mut channels = 0usize;

    {
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| "no audio track".to_string())?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| "no audio parameters".to_string())?;

        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| e.to_string())?;

        loop {
            let packet = match format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => break,
                Err(Error::IoError(_)) => break,
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != track_id {
                continue;
            }
            match decoder.decode(&packet) {
                Ok(buf) => {
                    if sample_rate == 0 {
                        sample_rate = buf.spec().rate();
                        channels = buf.spec().channels().count();
                    }
                    let start = samples.len();
                    samples.resize(start + buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut samples[start..]);
                }
                Err(Error::DecodeError(_)) => continue,
                Err(Error::IoError(_)) => break,
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    if samples.is_empty() || channels == 0 || sample_rate == 0 {
        return Err("no samples".to_string());
    }

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());

    Ok(Track {
        name,
        path: path.to_path_buf(),
        sample_rate,
        channels,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("saintmeter-{}-{name}", std::process::id()));
        p
    }

    /// 16 bit pcm wav, so the test needs no external tool.
    fn write_wav(path: &Path, rate: u32, channels: u16, frames: usize) {
        let bits = 16u16;
        let block = channels * bits / 8;
        let data_len = frames as u32 * block as u32;
        let mut buf = Vec::new();
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_len).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&channels.to_le_bytes());
        buf.extend_from_slice(&rate.to_le_bytes());
        buf.extend_from_slice(&(rate * block as u32).to_le_bytes());
        buf.extend_from_slice(&block.to_le_bytes());
        buf.extend_from_slice(&bits.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..frames {
            let phase = i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU;
            let v = (phase.sin() * 0.5 * 32767.0) as i16;
            for _ in 0..channels {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        std::fs::write(path, buf).unwrap();
    }

    #[test]
    fn decodes_a_wav() {
        let path = temp_file("tone.wav");
        write_wav(&path, 48_000, 2, 4_800);
        let track = decode(&path).unwrap();
        assert_eq!(track.sample_rate, 48_000);
        assert_eq!(track.channels, 2);
        assert_eq!(track.frames(), 4_800);
        assert!((track.duration() - 0.1).abs() < 1e-6);
        let peak = track.samples.iter().fold(0f32, |a, s| a.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.01, "peak {peak}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_a_bad_file() {
        let path = temp_file("bad.wav");
        std::fs::write(&path, b"not audio at all").unwrap();
        assert!(decode(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn wma_is_not_offered() {
        assert!(!EXTENSIONS.contains(&"wma"));
        assert!(EXTENSIONS.contains(&"m4a"));
        assert!(EXTENSIONS.contains(&"aiff"));
        assert!(EXTENSIONS.contains(&"caf"));
    }
}
