// BS.1770-4 / EBU R128 loudness. the block sizes, gates and percentiles match
// libavfilter/ebur128.c, so ffmpeg reports the same numbers on the same file.

pub mod filter;
pub mod peak;

use filter::KWeight;

/// absolute gate, lufs.
pub const ABSOLUTE_GATE: f64 = -70.0;

/// relative gate for integrated loudness, lu.
const INTEGRATED_GATE: f64 = -10.0;

/// relative gate for loudness range, lu.
const RANGE_GATE: f64 = -20.0;

/// 400 ms block, 100 ms step.
const BLOCK_CHUNKS: usize = 4;

/// 3 s short-term window.
const RANGE_CHUNKS: usize = 30;
/// lra uses every 100 ms step. ffmpeg does the same, checked against its own
/// summary on a stepped signal.
const RANGE_STEP: usize = 1;

/// the first short-term window needs a full 3 s.
const RANGE_FIRST_END: usize = RANGE_CHUNKS;

#[derive(Clone, Copy, Debug)]
pub struct Analysis {
    /// integrated loudness, lufs. -inf when the file is silent.
    pub integrated: f64,
    /// loudness range, lu.
    pub lra: f64,
    /// true peak, dbtp. -inf when the file is silent.
    pub true_peak: f64,
    pub duration: f64,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            integrated: f64::NEG_INFINITY,
            lra: 0.0,
            true_peak: f64::NEG_INFINITY,
            duration: 0.0,
        }
    }
}

/// 1000 bins of 0.1 lu, from -70 to +30 lufs. the same table as ffmpeg.
fn tables() -> &'static ([f64; 1000], [f64; 1001]) {
    use std::sync::OnceLock;
    static TABLES: OnceLock<([f64; 1000], [f64; 1001])> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut energies = [0.0; 1000];
        let mut edges = [0.0; 1001];
        for (i, e) in energies.iter_mut().enumerate() {
            *e = 10f64.powf((i as f64 / 10.0 - 69.95 + 0.691) / 10.0);
        }
        for (i, e) in edges.iter_mut().enumerate() {
            *e = 10f64.powf((i as f64 / 10.0 - 70.0 + 0.691) / 10.0);
        }
        (energies, edges)
    })
}

fn bin_of(energy: f64, edges: &[f64; 1001]) -> usize {
    let (mut lo, mut hi) = (0usize, 1000usize);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if energy >= edges[mid] {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

fn energy_to_lufs(energy: f64) -> f64 {
    if energy <= 0.0 {
        return f64::NEG_INFINITY;
    }
    10.0 * energy.log10() - 0.691
}

/// how much each channel counts. surround channels weigh 1.41, unused
/// channels do not count at all, as in bs.1770.
fn weights(channels: usize) -> Vec<f64> {
    match channels {
        0..=3 => vec![1.0; channels],
        4 => vec![1.0, 1.0, 1.41, 1.41],
        5 => vec![1.0, 1.0, 1.0, 1.41, 1.41],
        n => (0..n)
            .map(|i| match i {
                0..=2 => 1.0,
                4..=5 => 1.41,
                _ => 0.0,
            })
            .collect(),
    }
}

/// 3 s short-term loudness per 100 ms step, for the chart.
pub fn short_term(samples: &[f32], channels: usize, samplerate: u32) -> Vec<f32> {
    let (chunks, sums, chunk_len) = weighted_chunks(samples, channels, samplerate);
    let w = weights(channels);
    let mut out = Vec::new();
    if chunks == 0 {
        return out;
    }
    // fill the start with the first value so time zero is not empty.
    for end in 1..=chunks {
        let start = end.saturating_sub(RANGE_CHUNKS);
        let mut sum = 0.0;
        for c in 0..w.len() {
            if w[c] == 0.0 {
                continue;
            }
            let s: f64 = sums[start..end].iter().map(|x| x[c]).sum();
            sum += w[c] * s;
        }
        let frames = (end - start) * chunk_len;
        let lufs = energy_to_lufs(sum / frames as f64);
        out.push(if lufs.is_finite() {
            lufs as f32
        } else {
            f32::MIN
        });
    }
    out
}

/// k-weight the samples and sum the squares per 100 ms chunk and channel.
fn weighted_chunks(
    samples: &[f32],
    channels: usize,
    samplerate: u32,
) -> (usize, Vec<Vec<f64>>, usize) {
    let channels = channels.max(1);
    let rate = samplerate.max(1) as f64;
    let chunk_len = ((samplerate.max(1) as usize) + 5) / 10;
    let frames = samples.len() / channels;
    let chunks = frames / chunk_len;
    let mut sums = vec![vec![0.0f64; channels]; chunks];
    if chunks == 0 {
        return (0, sums, chunk_len);
    }
    let mut k = KWeight::new(rate, channels);
    for (chunk, row) in sums.iter_mut().enumerate() {
        for f in 0..chunk_len {
            let i = chunk * chunk_len + f;
            for (c, slot) in row.iter_mut().enumerate() {
                let y = k.step(c, samples[i * channels + c] as f64);
                *slot += y * y;
            }
        }
    }
    (chunks, sums, chunk_len)
}

fn block_energy(sums: &[Vec<f64>], w: &[f64], start: usize, end: usize, chunk_len: usize) -> f64 {
    let mut sum = 0.0;
    for (c, weight) in w.iter().enumerate() {
        if *weight == 0.0 {
            continue;
        }
        let s: f64 = sums[start..end].iter().map(|x| x[c]).sum();
        sum += weight * s;
    }
    sum / ((end - start) * chunk_len) as f64
}

pub fn analyze(samples: &[f32], channels: usize, samplerate: u32) -> Analysis {
    let channels = channels.max(1);
    let (chunks, sums, chunk_len) = weighted_chunks(samples, channels, samplerate);
    let w = weights(channels);
    let (energies, edges) = tables();

    let frames = samples.len() / channels;
    let true_peak = peak::true_peak(samples, channels, samplerate);
    let mut out = Analysis {
        duration: frames as f64 / samplerate.max(1) as f64,
        true_peak,
        ..Default::default()
    };
    if chunks < BLOCK_CHUNKS {
        return out;
    }

    // integrated: 400 ms blocks every 100 ms, gated at -70 and at -10 lu
    // below the mean of what passed the first gate.
    let mut hist = [0u64; 1000];
    for end in BLOCK_CHUNKS..=chunks {
        let e = block_energy(&sums, &w, end - BLOCK_CHUNKS, end, chunk_len);
        if e >= edges[0] {
            hist[bin_of(e, edges)] += 1;
        }
    }
    let mut count = 0u64;
    let mut mean = 0.0;
    for (j, n) in hist.iter().enumerate() {
        if *n > 0 {
            count += n;
            mean += *n as f64 * energies[j];
        }
    }
    if count > 0 {
        let threshold = mean / count as f64 * 10f64.powf(INTEGRATED_GATE / 10.0);
        let start = if threshold < edges[0] {
            0
        } else {
            let i = bin_of(threshold, edges);
            if threshold > energies[i] { i + 1 } else { i }
        };
        let mut gated = 0.0;
        let mut gated_count = 0u64;
        for (j, n) in hist.iter().enumerate().skip(start) {
            if *n > 0 {
                gated += *n as f64 * energies[j];
                gated_count += n;
            }
        }
        if gated_count > 0 {
            out.integrated = energy_to_lufs(gated / gated_count as f64);
        }
    }

    // loudness range: 3 s windows every 100 ms, gated at -70 and at -20 lu
    // below the mean, then the 10th and 95th percentile.
    if chunks >= RANGE_FIRST_END {
        let mut hist = [0u64; 1000];
        let mut end = RANGE_FIRST_END;
        while end <= chunks {
            let start = end.saturating_sub(RANGE_CHUNKS);
            let mut sum = 0.0;
            for (c, weight) in w.iter().enumerate() {
                if *weight == 0.0 {
                    continue;
                }
                let s: f64 = sums[start..end].iter().map(|x| x[c]).sum();
                sum += weight * s;
            }
            // the window is always 3 s, the missing part counts as silence.
            let e = sum / (RANGE_CHUNKS * chunk_len) as f64;
            if e >= edges[0] {
                hist[bin_of(e, edges)] += 1;
            }
            end += RANGE_STEP;
        }
        out.lra = range_from_hist(&hist, energies, edges);
    }
    out
}

fn range_from_hist(hist: &[u64; 1000], energies: &[f64; 1000], edges: &[f64; 1001]) -> f64 {
    let mut count = 0u64;
    let mut mean = 0.0;
    for (j, n) in hist.iter().enumerate() {
        if *n > 0 {
            count += n;
            mean += *n as f64 * energies[j];
        }
    }
    if count == 0 {
        return 0.0;
    }
    let threshold = mean / count as f64 * 10f64.powf(RANGE_GATE / 10.0);
    let start = if threshold < edges[0] {
        0
    } else {
        let i = bin_of(threshold, edges);
        if threshold > energies[i] { i + 1 } else { i }
    };
    let total: u64 = hist[start..].iter().sum();
    if total == 0 {
        return 0.0;
    }
    let low = ((total as f64 - 1.0) * 0.10 + 0.5) as u64;
    let high = ((total as f64 - 1.0) * 0.95 + 0.5) as u64;

    let mut acc = 0u64;
    let mut j = start;
    while acc <= low && j < 1000 {
        acc += hist[j];
        j += 1;
    }
    let low_energy = energies[j.saturating_sub(1)];
    let mut j2 = j.max(start);
    while acc <= high && j2 < 1000 {
        acc += hist[j2];
        j2 += 1;
    }
    let high_energy = energies[j2.saturating_sub(1)];
    energy_to_lufs(high_energy) - energy_to_lufs(low_energy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, dbfs: f64, seconds: f64) -> Vec<f32> {
        let rate = 48_000.0;
        let amp = 10f64.powf(dbfs / 20.0);
        let frames = (rate * seconds) as usize;
        (0..frames)
            .map(|i| {
                let t = i as f64 / rate;
                ((std::f64::consts::TAU * freq * t).sin() * amp) as f32
            })
            .collect()
    }

    fn stereo(mono: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(mono.len() * 2);
        for s in mono {
            out.push(*s);
            out.push(*s);
        }
        out
    }

    /// ebu tech 3341 case 1: a 1 khz sine at -23 dbfs in both channels reads
    /// -23.0 lufs.
    #[test]
    fn reference_tone_reads_minus_23() {
        let a = analyze(&stereo(&sine(1000.0, -23.0, 5.0)), 2, 48_000);
        assert!(
            (a.integrated + 23.0).abs() < 0.1,
            "integrated {}",
            a.integrated
        );
        assert!((a.true_peak + 23.0).abs() < 0.1, "peak {}", a.true_peak);
        assert!(a.lra < 0.1, "lra {}", a.lra);
    }

    #[test]
    fn silence_is_gated_out() {
        let a = analyze(&vec![0.0f32; 480_000], 2, 48_000);
        assert!(a.integrated.is_infinite() && a.integrated < 0.0);
        assert_eq!(a.lra, 0.0);
    }

    #[test]
    fn stereo_adds_3_lu_over_mono() {
        let mono = sine(1000.0, -20.0, 5.0);
        let m = analyze(&mono, 1, 48_000);
        let s = analyze(&stereo(&mono), 2, 48_000);
        assert!((s.integrated - m.integrated - 3.01).abs() < 0.12);
    }

    #[test]
    fn short_term_has_one_value_per_100ms() {
        let st = short_term(&sine(1000.0, -20.0, 3.0), 1, 48_000);
        assert_eq!(st.len(), 30);
    }

    #[test]
    fn range_matches_a_known_step() {
        // 4 s at -20 dbfs then 4 s at -35 dbfs, 3 s windows.
        let mut samples = sine(1000.0, -20.0, 4.0);
        samples.extend(sine(1000.0, -35.0, 4.0));
        let a = analyze(&samples, 1, 48_000);
        assert!((a.lra - 15.0).abs() < 0.6, "lra {}", a.lra);
    }
}
