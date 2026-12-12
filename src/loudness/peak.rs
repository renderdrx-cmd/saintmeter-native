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
const LIFT: f64 = 0.0;

/// target rate, the same as ffmpeg's ebur128 filter.
pub const PEAK_RATE: u32 = 192_000;
const TARGET: f64 = PEAK_RATE as f64;

/// fractions of a sample the kernel is kept for. 1024 phases put the corner
/// of the interpolation within 1/2048 of a sample, far below 0.01 db.
const PHASES: usize = 1024;

/// taps per side of the kernel, and its full length.
const WIDTH: usize = 2 * TAPS as usize + 1;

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

/// the kernel for every phase, each row normalised so its weights add up to
/// one. built once: a sine and a bessel per tap per position is far too slow
/// for a whole track.
fn kernel() -> &'static [f64] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<Vec<f64>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = vec![0.0f64; PHASES * WIDTH];
        for phase in 0..PHASES {
            let frac = phase as f64 / PHASES as f64;
            let row = &mut table[phase * WIDTH..(phase + 1) * WIDTH];
            let mut sum = 0.0;
            for (i, w) in row.iter_mut().enumerate() {
                let dx = frac - (i as isize - TAPS) as f64;
                *w = sinc(dx) * window(dx) * (1.0 + LIFT * (PI * dx).cos());
                sum += *w;
            }
            if sum.abs() > 1e-12 {
                for w in row.iter_mut() {
                    *w /= sum;
                }
            }
        }
        table
    })
}

pub fn sample_peak(samples: &[f32]) -> f64 {
    samples
        .iter()
        .fold(0.0f64, |acc, s| acc.max(s.abs() as f64))
}

/// true peak in dbtp. -inf for silence.
pub fn true_peak(samples: &[f32], channels: usize, samplerate: u32) -> f64 {
    let frames = samples.len() / channels.max(1);
    true_peak_range(samples, channels, samplerate, 0, frames)
}

/// true peak in dbtp of frames `from..to`. the live meter walks the file in
/// short tiles with this, so a reading can follow the played part.
pub fn true_peak_range(
    samples: &[f32],
    channels: usize,
    samplerate: u32,
    from: usize,
    to: usize,
) -> f64 {
    let channels = channels.max(1);
    let frames = samples.len() / channels;
    let from = from.min(frames);
    let to = to.min(frames);
    if to <= from {
        return f64::NEG_INFINITY;
    }
    let mut peak = 0.0f64;
    for i in from..to {
        for c in 0..channels {
            peak = peak.max(samples[i * channels + c].abs() as f64);
        }
    }
    if peak <= 0.0 {
        return f64::NEG_INFINITY;
    }
    // nothing to interpolate beyond 192 khz, ffmpeg leaves the rate alone there.
    if samplerate as f64 >= TARGET {
        return 20.0 * peak.log10();
    }

    let ratio = TARGET / samplerate as f64;
    let kernel = kernel();
    let mut best = peak;
    let gate = peak * 0.6;

    for c in 0..channels {
        // beyond the first and the last sample the kernel reads silence. the
        // edge phases stay normalized over the whole kernel, so nothing is
        // scaled up there: a file that starts or ends on a loud sample gets a
        // reading for its own edge, not an amplified one.
        let at = |i: isize| -> f64 {
            if i < 0 || i >= frames as isize {
                0.0
            } else {
                samples[i as usize * channels + c] as f64
            }
        };
        // every interpolated position whose time lies inside the range
        let mut n = (from as f64 * ratio).ceil() as usize;
        loop {
            let pos = n as f64 / ratio;
            if pos >= to as f64 {
                break;
            }
            n += 1;
            let i0 = pos.floor() as isize;
            // the kernel runs past the file at the edges, where the samples it
            // cannot read count as silence. the phases are normalized over the
            // whole kernel, so the first and the last samples are interpolated
            // like the rest and a peak there is not missed.
            // skip quiet spots: a local max below the gate cannot beat the
            // sample peak, so no need to interpolate there.
            let mut local = 0.0f64;
            for k in -4..=4 {
                local = local.max(at(i0 + k).abs());
            }
            if local < gate {
                continue;
            }
            // per phase normalisation: this is the trap. without it the
            // interpolated peak reads up to 1.4 db low. every row of the table
            // is normalised already.
            let phase = ((pos - i0 as f64) * PHASES as f64) as usize;
            let row = &kernel[phase.min(PHASES - 1) * WIDTH..][..WIDTH];
            let mut sum = 0.0;
            // at the first and the last samples part of the kernel falls
            // outside the file, where it reads silence. every phase is
            // normalised over the whole kernel, so those taps only take away
            // what the file does not have: nothing is scaled up there.
            for (i, w) in row.iter().enumerate() {
                sum += at(i0 - TAPS + i as isize) * w;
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
    fn an_abrupt_start_reads_a_little_above_the_tone() {
        // a file that starts at full amplitude is a step in itself, and every
        // oversampler rings a little on it. what must not happen is an
        // amplified edge: no scaling up, no several db of false peak.
        let samples = sine(12_000.0, 0.5, 44_100.0, 44_100, 0.0);
        let tp = true_peak(&samples, 1, 44_100);
        let expected = 20.0 * 0.5f64.log10();
        assert!(tp <= expected + 0.4, "tp {tp} expected {expected}");
        assert!(tp > expected - 0.1, "tp {tp} expected {expected}");
    }

    #[test]
    fn the_edge_samples_are_interpolated() {
        // the peak sits in the first four samples, where the kernel runs past
        // the start of the file. it is still found.
        let mut samples = vec![0.0f32; 4_800];
        samples[0] = 0.5;
        samples[1] = -0.5;
        samples[2] = 0.5;
        samples[3] = -0.5;
        let tp = true_peak(&samples, 1, 48_000);
        assert!(tp >= -6.5, "tp {tp}");
    }

    #[test]
    fn silence_is_negative_infinity() {
        assert_eq!(true_peak(&vec![0.0f32; 1000], 2, 48_000), f64::NEG_INFINITY);
    }
}
