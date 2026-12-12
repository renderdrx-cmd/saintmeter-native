// playback with cpal. the decoded track is converted once to the output
// device rate and channel count, then the callback reads it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use super::Track;

struct Shared {
    data: Vec<f32>,
    channels: usize,
    rate: u32,
    /// read position in frames.
    pos: AtomicU64,
    playing: AtomicBool,
}

impl Shared {
    fn frames(&self) -> usize {
        self.data.len() / self.channels.max(1)
    }

    fn duration(&self) -> f64 {
        self.frames() as f64 / self.rate.max(1) as f64
    }

    fn time(&self) -> f64 {
        self.pos.load(Ordering::Relaxed) as f64 / self.rate.max(1) as f64
    }
}

pub struct Player {
    stream: Option<cpal::Stream>,
    shared: Option<Arc<Shared>>,
    error: Option<String>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        Self {
            stream: None,
            shared: None,
            error: None,
        }
    }

    pub fn has_track(&self) -> bool {
        self.shared.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.shared
            .as_ref()
            .map(|s| s.playing.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    pub fn time(&self) -> f64 {
        self.shared.as_ref().map(|s| s.time()).unwrap_or(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.shared.as_ref().map(|s| s.duration()).unwrap_or(0.0)
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// start or stop. does nothing when there is no output device.
    pub fn toggle(&mut self) {
        if let Some(shared) = &self.shared {
            if shared.playing.load(Ordering::Relaxed) {
                shared.playing.store(false, Ordering::Relaxed);
            } else {
                // restart from the top when the last play reached the end.
                if shared.pos.load(Ordering::Relaxed) as usize >= shared.frames() {
                    shared.pos.store(0, Ordering::Relaxed);
                }
                shared.playing.store(true, Ordering::Relaxed);
            }
        }
    }

    /// move the play position to `seconds`. a seek to the end stops there,
    /// the way a player does, and a seek inside the track leaves the running
    /// state as it is.
    pub fn seek(&mut self, seconds: f64) {
        let Some(shared) = &self.shared else {
            return;
        };
        let frames = shared.frames();
        if frames == 0 {
            return;
        }
        let rate = shared.rate.max(1) as f64;
        let at = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        let pos = ((at * rate).round() as u64).min(frames as u64);
        shared.pos.store(pos, Ordering::Relaxed);
        if pos as usize >= frames {
            shared.playing.store(false, Ordering::Relaxed);
        }
    }

    /// start from where the position is. a track that stands at the end goes
    /// back to the top first.
    pub fn play(&mut self) {
        if let Some(shared) = &self.shared {
            if shared.pos.load(Ordering::Relaxed) as usize >= shared.frames() {
                shared.pos.store(0, Ordering::Relaxed);
            }
            shared.playing.store(true, Ordering::Relaxed);
        }
    }

    /// drop the track: nothing to play until a new file loads.
    pub fn clear(&mut self) {
        self.stream = None;
        self.shared = None;
    }

    pub fn stop(&mut self) {
        if let Some(shared) = &self.shared {
            shared.playing.store(false, Ordering::Relaxed);
            shared.pos.store(0, Ordering::Relaxed);
        }
    }

    /// make a new output stream for this track. keeps the old one if the new
    /// one fails, so playback of the old track still works.
    pub fn load(&mut self, track: &Track) {
        self.error = None;
        let host = cpal::default_host();
        let device = match host.default_output_device() {
            Some(d) => d,
            None => {
                self.error = Some("no audio output".to_string());
                return;
            }
        };
        let supported = match device.default_output_config() {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let channels = supported.channels() as usize;
        let rate = supported.sample_rate();
        let config = supported.config();
        let data = to_output(track, channels, rate);
        if data.is_empty() {
            self.error = Some("file not readable".to_string());
            return;
        }
        let shared = Arc::new(Shared {
            data,
            channels,
            rate,
            pos: AtomicU64::new(0),
            playing: AtomicBool::new(false),
        });

        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, shared.clone()),
            SampleFormat::I16 => build::<i16>(&device, config, shared.clone()),
            SampleFormat::U16 => build::<u16>(&device, config, shared.clone()),
            SampleFormat::I32 => build::<i32>(&device, config, shared.clone()),
            SampleFormat::F64 => build::<f64>(&device, config, shared.clone()),
            other => {
                self.error = Some(format!("audio output format {other} not supported"));
                return;
            }
        };

        match stream {
            Ok(stream) => {
                self.stream = Some(stream);
                self.shared = Some(shared);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let cb = shared.clone();
    let stream = device.build_output_stream::<T, _, _>(
        config,
        move |out: &mut [T], _| {
            let channels = cb.channels.max(1);
            let frames = cb.frames();
            let playing = cb.playing.load(Ordering::Relaxed);
            let mut pos = cb.pos.load(Ordering::Relaxed) as usize;
            for frame in out.chunks_mut(channels) {
                if playing && pos < frames {
                    let base = pos * channels;
                    for (c, sample) in frame.iter_mut().enumerate() {
                        *sample = T::from_sample(cb.data[base + c]);
                    }
                    pos += 1;
                } else {
                    for sample in frame.iter_mut() {
                        *sample = T::from_sample(0.0f32);
                    }
                }
            }
            cb.pos.store(pos as u64, Ordering::Relaxed);
            if playing && pos >= frames {
                cb.playing.store(false, Ordering::Relaxed);
                cb.pos.store(frames as u64, Ordering::Relaxed);
            }
        },
        // a device that drops out says nothing on screen: the app keeps the
        // numbers and the track, and asks for no attention.
        |_err| {},
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

/// convert the track to the output rate and channel count with linear interpolation.
fn to_output(track: &Track, out_channels: usize, out_rate: u32) -> Vec<f32> {
    let in_channels = track.channels.max(1);
    let in_rate = track.sample_rate.max(1) as f64;
    let frames = track.samples.len() / in_channels;
    if frames == 0 || out_channels == 0 {
        return Vec::new();
    }
    let out_frames = ((frames as f64) * out_rate as f64 / in_rate).ceil() as usize + 1;
    let mut out = Vec::with_capacity(out_frames * out_channels);
    let step = in_rate / out_rate as f64;
    for i in 0..out_frames {
        let src = i as f64 * step;
        let i0 = (src.floor() as usize).min(frames - 1);
        let i1 = (i0 + 1).min(frames - 1);
        let frac = (src - i0 as f64) as f32;
        for c in 0..out_channels {
            let sc = c.min(in_channels - 1);
            let a = track.samples[i0 * in_channels + sc];
            let b = track.samples[i1 * in_channels + sc];
            out.push(a + (b - a) * frac);
        }
    }
    out
}
