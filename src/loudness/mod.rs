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

/// the analyser as the saved text names it: a 400 ms block every 100 ms, and a
/// 3 s window for the short term reading.
pub const BLOCK_MS: u32 = 400;
pub const STEP_MS: u32 = 100;
pub const SHORT_TERM_S: f64 = 3.0;

#[derive(Clone, Copy, Debug)]
pub struct Analysis {
    /// integrated loudness, lufs. -inf when the file is silent.
    pub integrated: f64,
    /// loudness range, lu. -inf when no 3 s window exists or none passes the
    /// gate: a missing reading, not a range of zero.
    pub lra: f64,
    /// the loudness the low end of the range sits at, lufs.
    pub lra_low: f64,
    /// the loudness the high end of the range sits at, lufs.
    pub lra_high: f64,
    /// the loudest 400 ms block, lufs. -inf before one exists.
    pub momentary_max: f64,
    /// the loudest 3 s window, lufs. -inf before one exists.
    pub short_term_max: f64,
    /// true peak, dbtp. -inf when the file is silent.
    pub true_peak: f64,
    pub duration: f64,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            integrated: f64::NEG_INFINITY,
            lra: f64::NEG_INFINITY,
            lra_low: f64::NEG_INFINITY,
            lra_high: f64::NEG_INFINITY,
            momentary_max: f64::NEG_INFINITY,
            short_term_max: f64::NEG_INFINITY,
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

/// how much each channel counts. front channels weigh 1, every surround
/// channel weighs 1.41, and the lfe channel counts as nothing, as in bs.1770.
/// the channel order is the one wav and the other containers carry: front
/// left, front right, front centre, lfe, then the surrounds.
fn weights(channels: usize) -> Vec<f64> {
    match channels {
        0..=3 => vec![1.0; channels],
        // a four channel file is front left and right with two surrounds and
        // no centre; five channels add the centre. neither carries an lfe.
        4 => vec![1.0, 1.0, 1.41, 1.41],
        5 => vec![1.0, 1.0, 1.0, 1.41, 1.41],
        // six channels and more carry the lfe in fourth place, and every
        // surround after it counts, back and side alike.
        n => (0..n)
            .map(|i| match i {
                0..=2 => 1.0,
                3 => 0.0,
                _ => 1.41,
            })
            .collect(),
    }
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

/// the energies of the blocks that pass the absolute gate, one per bin, so a
/// gated mean is built from the real energies and not from the bin centres.
/// the bin centres stay for the bin index of the threshold only.
fn block_histogram(
    sums: &[Vec<f64>],
    w: &[f64],
    chunk_len: usize,
    chunks: usize,
) -> ([u64; 1000], [f64; 1000]) {
    let (_, edges) = tables();
    let mut count = [0u64; 1000];
    let mut energy = [0.0f64; 1000];
    if chunks < BLOCK_CHUNKS {
        return (count, energy);
    }
    for end in BLOCK_CHUNKS..=chunks {
        let e = block_energy(sums, w, end - BLOCK_CHUNKS, end, chunk_len);
        if e >= edges[0] {
            let bin = bin_of(e, edges);
            count[bin] += 1;
            energy[bin] += e;
        }
    }
    (count, energy)
}

/// integrated loudness of the first `chunks` chunks. 400 ms blocks every
/// 100 ms, gated at -70 and at -10 lu below the mean of what passed the first
/// gate. the gated mean is the exact one: no rounding to a bin centre, so the
/// value keeps the precision the display needs.
fn integrated_lufs(sums: &[Vec<f64>], w: &[f64], chunk_len: usize, chunks: usize) -> f64 {
    let (count, energy) = block_histogram(sums, w, chunk_len, chunks);
    let (energies, edges) = tables();
    let mut total = 0.0;
    let mut blocks = 0u64;
    for (j, n) in count.iter().enumerate() {
        if *n > 0 {
            blocks += n;
            total += energy[j];
        }
    }
    if blocks == 0 {
        return f64::NEG_INFINITY;
    }
    let threshold = total / blocks as f64 * 10f64.powf(INTEGRATED_GATE / 10.0);
    let start = if threshold < edges[0] {
        0
    } else {
        let i = bin_of(threshold, edges);
        if threshold > energies[i] { i + 1 } else { i }
    };
    let mut gated = 0.0;
    let mut gated_count = 0u64;
    for (j, n) in count.iter().enumerate().skip(start) {
        if *n > 0 {
            gated += energy[j];
            gated_count += n;
        }
    }
    if gated_count == 0 {
        return f64::NEG_INFINITY;
    }
    energy_to_lufs(gated / gated_count as f64)
}

/// the loudest finished 400 ms block, lufs. the momentary reading of the
/// standard, over the whole file up to `chunks`.
fn momentary_max(sums: &[Vec<f64>], w: &[f64], chunk_len: usize, chunks: usize) -> f64 {
    if chunks < BLOCK_CHUNKS {
        return f64::NEG_INFINITY;
    }
    let (_, edges) = tables();
    let mut best = f64::NEG_INFINITY;
    for end in BLOCK_CHUNKS..=chunks {
        let e = block_energy(sums, w, end - BLOCK_CHUNKS, end, chunk_len);
        if e >= edges[0] {
            best = best.max(energy_to_lufs(e));
        }
    }
    best
}

/// the loudness range and the loudest 3 s window of the first `chunks` chunks.
/// 3 s windows every 100 ms, gated at -70 and at -20 lu below the mean, then
/// the 10th and 95th percentile over the exact window energies, as libavfilter
/// does.
struct Range {
    lra: f64,
    low: f64,
    high: f64,
    short_term_max: f64,
}

impl Range {
    fn none() -> Self {
        Self {
            lra: f64::NEG_INFINITY,
            low: f64::NEG_INFINITY,
            high: f64::NEG_INFINITY,
            short_term_max: f64::NEG_INFINITY,
        }
    }
}

fn range_lu(sums: &[Vec<f64>], w: &[f64], chunk_len: usize, chunks: usize) -> Range {
    if chunks < RANGE_FIRST_END {
        return Range::none();
    }
    let (_, edges) = tables();
    let mut windows: Vec<f64> = Vec::with_capacity(chunks / RANGE_STEP + 1);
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
            windows.push(e);
        }
        end += RANGE_STEP;
    }
    if windows.is_empty() {
        return Range::none();
    }
    let short_term_max = windows
        .iter()
        .fold(f64::NEG_INFINITY, |best, e| best.max(energy_to_lufs(*e)));
    let mean = windows.iter().sum::<f64>() / windows.len() as f64;
    let threshold = mean * 10f64.powf(RANGE_GATE / 10.0);
    let mut kept: Vec<f64> = windows.into_iter().filter(|e| *e >= threshold).collect();
    if kept.is_empty() {
        return Range::none();
    }
    kept.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // the index of a percentile, rounded to the nearest window and kept inside
    // the list: the same rule libavfilter uses.
    let at = |percentile: f64| -> usize {
        let last = kept.len() as f64 - 1.0;
        ((last * percentile + 0.5) as usize).min(kept.len() - 1)
    };
    let low = energy_to_lufs(kept[at(0.10)]);
    let high = energy_to_lufs(kept[at(0.95)]);
    Range {
        lra: high - low,
        low,
        high,
        short_term_max,
    }
}

/// how many pieces a measure is shown in while it runs: one message every so
/// often, so the window has something to draw without being busy.
const STEPS: usize = 24;

/// the true peak of every span, on the cores the window leaves free: the
/// interpolation is the slow part of a measure, and the spans do not need each
/// other. one core stays out, so the window keeps drawing and stays draggable.
fn peaks_of(samples: &[f32], channels: usize, rate: u32, spans: &[(usize, usize)]) -> Vec<f64> {
    let mut peaks = vec![f64::NEG_INFINITY; spans.len()];
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .saturating_sub(1)
        .clamp(1, 8)
        .min(spans.len().max(1));
    if cores < 2 {
        for (slot, (a, b)) in peaks.iter_mut().zip(spans) {
            *slot = peak::true_peak_range(samples, channels, rate, *a, *b);
        }
        return peaks;
    }
    let per = spans.len().div_ceil(cores);
    std::thread::scope(|scope| {
        for (i, out) in peaks.chunks_mut(per).enumerate() {
            let part = &spans[i * per..];
            scope.spawn(move || {
                for (slot, (a, b)) in out.iter_mut().zip(part) {
                    *slot = peak::true_peak_range(samples, channels, rate, *a, *b);
                }
            });
        }
    });
    peaks
}

/// a track measured once, so the numbers can follow the played part without
/// touching the samples again. the k-weighted chunks are 100 ms each, the
/// true peak is kept per half second tile.
pub struct Meter {
    samplerate: u32,
    frames: usize,
    chunk_len: usize,
    /// k-weighted sum of squares per chunk and channel.
    sums: Vec<Vec<f64>>,
    w: Vec<f64>,
    /// frames per peak tile.
    tile: usize,
    /// true peak of each tile, dbtp.
    peaks: Vec<f64>,
}

/// a measure of a track, worked out in steps: the k-weighted chunk sums come
/// in one pass, the true peak comes a group of tiles at a time. a long track
/// shows its numbers while the rest still runs, and the answer is the same
/// however many steps it took.
pub struct Work {
    rate: u32,
    channels: usize,
    frames: usize,
    chunk_len: usize,
    sums: Vec<Vec<f64>>,
    /// frames per peak tile, one per loudness chunk.
    tile: usize,
    spans: Vec<(usize, usize)>,
    peaks: Vec<f64>,
    done: usize,
    batch: usize,
}

impl Work {
    pub fn start(samples: &[f32], channels: usize, samplerate: u32) -> Self {
        let channels = channels.max(1);
        let rate = samplerate.max(1);
        let frames = samples.len() / channels;
        let (_, sums, chunk_len) = weighted_chunks(samples, channels, rate);
        // one tile per 100 ms, the same step as the loudness chunks.
        let tile = (rate as usize / 10).max(1);
        let mut spans = Vec::with_capacity(frames / tile + 1);
        let mut start = 0;
        while start < frames {
            let end = (start + tile).min(frames);
            spans.push((start, end));
            start = end;
        }
        let batch = spans.len().div_ceil(STEPS).max(1);
        let peaks = Vec::with_capacity(spans.len());
        Self {
            rate,
            channels,
            frames,
            chunk_len,
            sums,
            tile,
            spans,
            peaks,
            done: 0,
            batch,
        }
    }

    /// the next group of tiles, and nothing else. the spans are independent, so
    /// stopping here leaves a smaller but true metre behind.
    pub fn progress(&mut self, samples: &[f32]) {
        let end = (self.done + self.batch).min(self.spans.len());
        let peaks = peaks_of(
            samples,
            self.channels,
            self.rate,
            &self.spans[self.done..end],
        );
        self.peaks.extend_from_slice(&peaks);
        self.done = end;
    }

    pub fn done(&self) -> bool {
        self.done >= self.spans.len()
    }

    /// the metre of the part that is measured so far. its numbers are the same
    /// as the ones the whole track gives up to that point.
    pub fn meter(&self) -> Meter {
        let frames = if self.done >= self.spans.len() {
            self.frames
        } else {
            self.done * self.tile
        };
        let chunks = (frames / self.chunk_len).min(self.sums.len());
        Meter {
            samplerate: self.rate,
            frames,
            chunk_len: self.chunk_len,
            sums: self.sums[..chunks].to_vec(),
            w: weights(self.channels),
            tile: self.tile,
            peaks: self.peaks.clone(),
        }
    }
}

impl Meter {
    pub fn new(samples: &[f32], channels: usize, samplerate: u32) -> Self {
        let mut work = Work::start(samples, channels, samplerate);
        while !work.done() {
            work.progress(samples);
        }
        work.meter()
    }

    pub fn duration(&self) -> f64 {
        self.frames as f64 / self.samplerate as f64
    }

    /// the numbers for the part of the track up to `seconds`.
    pub fn upto(&self, seconds: f64) -> Analysis {
        let chunks = if seconds.is_finite() {
            let frames = (seconds.max(0.0) * self.samplerate as f64) as usize;
            (frames / self.chunk_len).min(self.sums.len())
        } else {
            self.sums.len()
        };
        let frames = if seconds.is_finite() {
            ((seconds.max(0.0) * self.samplerate as f64) as usize).min(self.frames)
        } else {
            self.frames
        };
        // only finished tiles, so a reading never looks ahead. the whole file
        // always takes the last, short tile too.
        let mut tiles = frames / self.tile;
        if frames >= self.frames {
            tiles = self.peaks.len();
        }
        let tiles = tiles.min(self.peaks.len());
        let true_peak = self.peaks[..tiles]
            .iter()
            .fold(f64::NEG_INFINITY, |a, b| a.max(*b));
        let range = range_lu(&self.sums, &self.w, self.chunk_len, chunks);
        Analysis {
            integrated: integrated_lufs(&self.sums, &self.w, self.chunk_len, chunks),
            lra: range.lra,
            lra_low: range.low,
            lra_high: range.high,
            momentary_max: momentary_max(&self.sums, &self.w, self.chunk_len, chunks),
            short_term_max: range.short_term_max,
            true_peak,
            duration: self.duration(),
        }
    }

    pub fn full(&self) -> Analysis {
        self.upto(f64::INFINITY)
    }

    /// integrated loudness over the length of the track, sampled every `step`
    /// seconds, for the chart. f32::MIN where there is no reading yet.
    pub fn line(&self, step: f64) -> Vec<f32> {
        let step = step.max(0.1);
        let duration = self.duration();
        let points = (duration / step).ceil() as usize + 1;
        (0..points)
            .map(|i| {
                let lufs = self.upto(i as f64 * step).integrated;
                if lufs.is_finite() {
                    lufs as f32
                } else {
                    f32::MIN
                }
            })
            .collect()
    }
}

pub fn analyze(samples: &[f32], channels: usize, samplerate: u32) -> Analysis {
    Meter::new(samples, channels, samplerate).full()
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

    /// a metre that grows in steps gives the same numbers as one built in a
    /// single call: the window can show the part that is done without the
    /// answer moving at the end.
    #[test]
    fn a_metre_built_in_steps_matches_the_whole_one() {
        let mut mono = sine(1000.0, -25.0, 4.0);
        mono.extend(sine(1000.0, -12.0, 4.0));
        let samples = stereo(&mono);
        let one = Meter::new(&samples, 2, 48_000);
        let whole = one.full();
        let mut work = Work::start(&samples, 2, 48_000);
        let mut steps = 0;
        while !work.done() {
            work.progress(&samples);
            steps += 1;
        }
        assert!(steps > 1, "steps {steps}");
        let stepped = work.meter();
        let got = stepped.full();
        assert_eq!(got.integrated, whole.integrated);
        assert_eq!(got.true_peak, whole.true_peak);
        assert_eq!(got.lra, whole.lra);
        assert_eq!(got.lra_low, whole.lra_low);
        assert_eq!(got.lra_high, whole.lra_high);
        assert_eq!(got.momentary_max, whole.momentary_max);
        assert_eq!(got.short_term_max, whole.short_term_max);
        // a 8 s track is shown in no more than the announced steps.
        assert!(steps <= STEPS, "steps {steps}");
    }

    /// the numbers of a step are the true numbers for the part it covers, not
    /// a guess: the whole metre read up to the same moment gives the same.
    #[test]
    fn a_step_reads_its_own_part() {
        let mut mono = sine(1000.0, -30.0, 3.0);
        mono.extend(sine(1000.0, -15.0, 5.0));
        let samples = stereo(&mono);
        let whole = Meter::new(&samples, 2, 48_000);
        let mut work = Work::start(&samples, 2, 48_000);
        work.progress(&samples);
        let part = work.meter().full();
        let upto = whole.upto(part.duration);
        assert!(
            part.duration > 0.0 && part.duration < 8.0,
            "{}",
            part.duration
        );
        assert_eq!(part.integrated, upto.integrated);
        assert_eq!(part.true_peak, upto.true_peak);
        assert_eq!(part.lra, upto.lra);
    }

    /// ebu tech 3341 case 1: a 1 khz sine at -23 dbfs in both channels reads
    /// -23.0 lufs, and the tenth it shows is -23.0 and not -22.9.
    #[test]
    fn reference_tone_reads_minus_23() {
        let a = analyze(&stereo(&sine(1000.0, -23.0, 5.0)), 2, 48_000);
        assert!(
            (a.integrated + 23.0).abs() < 0.02,
            "integrated {}",
            a.integrated
        );
        assert_eq!(format!("{:.1}", a.integrated), "-23.0");
        assert!((a.true_peak + 23.0).abs() < 0.1, "peak {}", a.true_peak);
        assert!(a.lra < 0.1, "lra {}", a.lra);
    }

    #[test]
    fn silence_is_gated_out() {
        let a = analyze(&vec![0.0f32; 480_000], 2, 48_000);
        assert!(a.integrated.is_infinite() && a.integrated < 0.0);
        // no reading is not a range of zero.
        assert!(!a.lra.is_finite(), "lra {}", a.lra);
        assert!(!a.lra_low.is_finite() && !a.lra_high.is_finite());
        assert!(!a.momentary_max.is_finite());
    }

    #[test]
    fn a_file_under_one_block_has_no_numbers_but_a_peak() {
        let a = analyze(&stereo(&sine(1000.0, -23.0, 0.2)), 2, 48_000);
        assert!(!a.integrated.is_finite());
        assert!(!a.lra.is_finite());
        assert!(!a.momentary_max.is_finite());
        assert!((a.true_peak + 23.0).abs() < 0.1);
    }

    #[test]
    fn momentary_and_short_term_max_follow_the_loudest_part() {
        let mut samples = sine(1000.0, -30.0, 5.0);
        samples.extend(sine(1000.0, -12.0, 5.0));
        let a = analyze(&samples, 1, 48_000);
        // mono: a -12 dbfs peak tone reads -15.0 lufs in a 400 ms block.
        assert!((a.momentary_max + 15.0).abs() < 0.2, "{a:?}");
        // the 3 s window that straddles the step is a little quieter than the
        // loud part it ends in.
        assert!(a.short_term_max <= a.momentary_max + 0.1, "{a:?}");
        assert!(a.short_term_max > -17.0, "{a:?}");
    }

    #[test]
    fn the_surrounds_count_and_the_lfe_does_not() {
        assert_eq!(weights(1), vec![1.0]);
        assert_eq!(weights(2), vec![1.0, 1.0]);
        assert_eq!(weights(4), vec![1.0, 1.0, 1.41, 1.41]);
        assert_eq!(weights(5), vec![1.0, 1.0, 1.0, 1.41, 1.41]);
        assert_eq!(weights(6), vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41]);
        // 7.1: the lfe is fourth, and the back and side pairs both count.
        assert_eq!(weights(7), vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41, 1.41]);
        assert_eq!(weights(8), vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41, 1.41, 1.41]);
    }

    #[test]
    fn stereo_adds_3_lu_over_mono() {
        let mono = sine(1000.0, -20.0, 5.0);
        let m = analyze(&mono, 1, 48_000);
        let s = analyze(&stereo(&mono), 2, 48_000);
        assert!((s.integrated - m.integrated - 3.01).abs() < 0.12);
    }

    #[test]
    fn the_live_reading_walks_up_to_the_whole_file() {
        let mut samples = sine(1000.0, -20.0, 4.0);
        samples.extend(sine(1000.0, -30.0, 4.0));
        let meter = Meter::new(&samples, 1, 48_000);
        let full = meter.full();
        // no block yet at the very start, a full reading at 4 s.
        assert_eq!(meter.upto(0.0).integrated, f64::NEG_INFINITY);
        assert_eq!(meter.upto(0.05).true_peak, f64::NEG_INFINITY);
        assert!((meter.upto(0.2).true_peak + 20.0).abs() < 0.2);
        // mono, so a -20 dbfs tone reads -23 lufs.
        let (a, b) = (meter.upto(3.9), meter.upto(4.0));
        assert!((a.integrated - -23.0).abs() < 0.2, "early {}", a.integrated);
        assert!((b.integrated - -23.0).abs() < 0.2, "4 s {}", b.integrated);
        assert!(
            full.integrated < b.integrated - 1.0,
            "full {}",
            full.integrated
        );
        assert_eq!(meter.upto(100.0).integrated, full.integrated);
        assert_eq!(meter.upto(100.0).true_peak, full.true_peak);
    }

    #[test]
    fn the_line_follows_the_track() {
        // quiet for 5 s, loud for 5 s: the line must climb.
        let mut samples = sine(1000.0, -40.0, 5.0);
        samples.extend(sine(1000.0, -10.0, 5.0));
        let line = Meter::new(&samples, 1, 48_000).line(1.0);
        assert_eq!(line.len(), 11);
        assert!(line[1] < -30.0, "start {}", line[1]);
        assert!(line[9] > line[4] + 5.0, "rise {} to {}", line[4], line[9]);
        assert_eq!(*line.last().unwrap(), line[9].max(line[10]));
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
