// true peak per bs.1770-4: interpolate to 192 khz and take the largest value.
// every phase is gain normalised, so low frequencies are not pulled down.

use std::f64::consts::PI;

/// half the taps of the interpolation kernel. a sharp, long kernel keeps
/// clipped corners, where the peak hides, in step with ffmpeg.
const TAPS: isize = 64;

/// kaiser shape for the kernel.
const BETA: f64 = 9.0;

/// a small lift of the top of the band, the same shape ffmpeg's resampler has.
/// without it a hard clipped corner reads 0.15 db low against ffmpeg, with a
/// lift on the whole band a tone reads high instead. this keeps both in step.
const LIFT: f64 = 0.03;

/// target rate, the same as ffmpeg's ebur128 filter.
const TARGET: f64 = 192_000.0;

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let px = PI * x;
        px.sin() / px
    }
}

/// zeroth order bessel of the first kind, by its series.
fn i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    for k in 1..30 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
    }
    sum
}

/// kaiser window over [-taps, taps].
fn window(x: f64) -> f64 {
    if x.abs() > TAPS as f64 {
        return 0.0;
    }
    let r = x / TAPS as f64;
    i0(BETA * (1.0 - r * r).max(0.0).sqrt()) / i0(BETA)
}

pub fn sample_peak(samples: &[f32]) -> f64 {
    samples
        .iter()
        .fold(0.0f64, |acc, s| acc.max(s.abs() as f64))
}

/// true peak in dbtp. -inf for silence.
pub fn true_peak(samples: &[f32], channels: usize, samplerate: u32) -> f64 {
    let channels = channels.max(1);
    let frames = samples.len() / channels;
    if frames == 0 {
        return f64::NEG_INFINITY;
    }
    let peak = samples
        .iter()
        .fold(0.0f64, |acc, s| acc.max(s.abs() as f64));
    if peak <= 0.0 {
        return f64::NEG_INFINITY;
    }
    // nothing to interpolate beyond 192 khz, ffmpeg leaves the rate alone there.
    if samplerate as f64 >= TARGET {
        return 20.0 * peak.log10();
    }

    let ratio = TARGET / samplerate as f64;
    let out_frames = (frames as f64 * ratio) as usize + 1;
    let mut best = peak;
    let gate = peak * 0.6;

    for c in 0..channels {
        let at = |i: isize| -> f64 {
            if i < 0 || i >= frames as isize {
                0.0
            } else {
                samples[i as usize * channels + c] as f64
            }
        };
        for n in 0..out_frames {
            let pos = n as f64 / ratio;
            let i0 = pos.floor() as isize;
            // only positions with the full kernel. at the file edges the
            // kernel is one sided, and normalising a partial sum would push a
            // short click at the start above the real peak.
            if i0 - TAPS < 0 || i0 + TAPS >= frames as isize {
                continue;
            }
            // skip quiet spots: a local max below the gate cannot beat the
            // sample peak, so no need to interpolate there.
            let mut local = 0.0f64;
            for k in -4..=4 {
                local = local.max(at(i0 + k).abs());
            }
            if local < gate {
                continue;
            }
            let mut sum = 0.0;
            let mut weights = 0.0;
            for k in -TAPS..=TAPS {
                let dx = pos - (i0 + k) as f64;
                let w = sinc(dx) * window(dx) * (1.0 + LIFT * (PI * dx).cos());
                sum += at(i0 + k) * w;
                weights += w;
            }
            // per phase normalisation: this is the trap. without it the
            // interpolated peak reads up to 1.4 db low.
            if weights.abs() > 1e-12 {
                sum /= weights;
            }
            best = best.max(sum.abs());
        }
    }
    20.0 * best.log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, amp: f64, rate: f64, frames: usize, phase: f64) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f64 / rate;
                ((std::f64::consts::TAU * freq * t + phase).sin() * amp) as f32
            })
            .collect()
    }

    #[test]
    fn sine_at_quarter_rate_does_not_read_low() {
        // 12 khz at 48 khz hits the samples off-peak. interpolation must find
        // the full amplitude, not the sample peak.
        let amp = 0.5;
        let samples = sine(12_000.0, amp, 48_000.0, 48_000, std::f64::consts::FRAC_PI_4);
        let sample = 20.0 * sample_peak(&samples).log10();
        let tp = true_peak(&samples, 1, 48_000);
        let expected = 20.0 * amp.log10();
        assert!(
            (tp - expected).abs() < 0.2,
            "tp {tp} expected {expected} sample {sample}"
        );
        assert!(tp > sample + 0.5, "tp {tp} sample {sample}");
    }

    #[test]
    fn a_step_at_the_start_does_not_raise_the_peak() {
        // starts at full amplitude: the one sided kernel must not overshoot.
        let samples = sine(12_000.0, 0.5, 44_100.0, 44_100, 0.0);
        let tp = true_peak(&samples, 1, 44_100);
        let expected = 20.0 * 0.5f64.log10();
        assert!(tp <= expected + 0.1, "tp {tp} expected {expected}");
    }

    #[test]
    fn silence_is_negative_infinity() {
        assert_eq!(true_peak(&vec![0.0f32; 1000], 2, 48_000), f64::NEG_INFINITY);
    }
}
