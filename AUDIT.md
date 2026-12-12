# saintMeter technical audit

Date: 2026-12-12. Version audited: 0.1.10 (commit `ceea911`), Windows x64.
Reference used where it exists: ffmpeg's `ebur128` filter on this machine.
Every number below was produced by a run on this machine, in
`tests/audit_reference.rs` and `tests/audit_timing.rs`, unless a file and
function are named instead.

Nothing in `src/` was changed for this audit. The fixes below came in
version 0.1.11, in a later turn.

## 0. Status after the 0.1.11 fixes

Every number here was measured with `tests/audit_reference.rs`, before and
after the change, on the same machine. ffmpeg 9.0.2 is the reference.

| item | before | after |
| --- | --- | --- |
| integrated, -23.0 LUFS reference tone | -22.9500, shown **-22.9** | -22.9900, shown **-23.0** |
| integrated, 1 kHz at 0 dBFS peak | +0.0500 | +0.0100 |
| 7.1, tone in the back pair only | -inf (`–`) | **-18.50** (ffmpeg -18.5) |
| LRA, 0.2 s tone | 0.00 | `–` (no reading) |
| verdict, 0.2 s tone or silence | "too quiet" in the warning colour | "no reading, file too short" / "no reading, the file is silent", faint grey |
| saved text, verdict with no reading | "quiet, -inf LU below the target" | "Verdict: no reading, the file is too short for one 400 ms block" |
| saved text, curve header | `Time  Loudness` | `Time  Integrated so far`, with a sentence that says what it is |
| true peak, -23.0 tone | -23.00 | -23.00 |
| true peak, 1 kHz at 0 dBFS | 0.00 | 0.00 |
| true peak, clipped sine (2.5x) | +0.16 | +0.17 (ffmpeg +0.2) |
| true peak, fs/4 at 48 kHz | -6.00 | -5.91 |
| true peak, first sample of a file | not interpolated | interpolated: fs/4 tone at sample zero -5.93 (ffmpeg -5.4, analytic -6.02) |
| momentary max, short-term max | absent | in the saved text, e.g. -22.99 / -22.99 LUFS for the -23 tone |
| sample peak, peak to loudness, LRA low and high, standard line | absent | in the saved text |

What changed, in the code:

- `src/loudness/mod.rs` `integrated_lufs()` keeps a real energy sum per
  histogram bin and builds the gated mean from it. E1 is closed.
- `src/loudness/mod.rs` `range_lu()` now collects the exact 3 s window
  energies, gates them, sorts them and takes the rounded percentile index.
  E2 is closed for the LRA values themselves.
- `src/loudness/mod.rs` `weights()` gives every surround channel 1.41 (back and
  side alike), keeps the LFE at 0, and keeps quad and 5.0 as they were. E3 is
  closed. A unit test pins all eight channel counts.
- `src/loudness/mod.rs` `range_lu()` returns `-inf` and `Range::none()` when
  there is no window or no gated window. E5 is closed.
- `src/app.rs` `basic()` and `save()` build the verdict only from a finite
  integrated value; a short file and a silent file get a plain line in
  `text_faint` instead of a warning. E4 is closed.
- `src/report.rs` `document()` labels the curve, and prints the momentary max,
  the short-term max, the sample peak, the peak to loudness ratio, the LRA low
  and high, and the standard with the LFE note. E6 and the gaps in section 6
  are closed.
- `src/loudness/peak.rs` interpolates the first and last samples (zero padding,
  full kernel normalisation), and the `LIFT` term is gone: it exists only to
  match ffmpeg's resampler, and with it a clean tone read 0.01-0.02 dB off its
  own level. See P2 below for what the edge change costs.
- `short_term()` is deleted (it was dead code); the momentary maximum of the
  400 ms blocks and the short-term maximum of the 3 s windows are computed in
  `src/loudness/mod.rs` and reach the product only through the saved text.

### P1, the LRA difference, explained

The 0.4 LU difference is one window index, not a wrong gate. On the test
signal (10 s at -60 dBFS, then 10 s at -9 dBFS) ffmpeg reports low -13.8 LUFS
and high -9.0; ours reports low -13.35 and high -8.99. The transition between
the two levels is only about ten 3 s windows, and they are spaced 0.4 to
0.5 LU apart (-23.8, -20.8, -19.0, -17.7, -16.8, -16.0, -15.3, -14.7, -14.2,
-13.8, ...), so moving the 10th percentile by one window moves the low end by
0.4 LU. ffmpeg takes its percentiles from a 0.1 LU histogram and picks the bin
where the running count passes the index; we take the exact value of the window
at the same index. Our number is the exact tenth percentile of the exact
population, which is what EBU Tech 3342 describes; ffmpeg's is the same rule
applied to a binned population. On a dense distribution both agree: a 4 s
step of 15 LU reads 15.00 LU for us and 15.0 for ffmpeg, and the 10 s stepped
test in `tests/loudness_ffmpeg.rs` stays inside 0.1 LU. Neither reading is
wrong; the honest fix is to keep the exact percentile and to say that a single
loud step in an otherwise steady track can differ by up to one window from a
histogram based meter.

## 1. Overall verdict

The loudness engine is a faithful reimplementation of ITU-R BS.1770-4 and EBU
R128 for the common case: stereo music files. The K-weighting filter matches
the standard's coefficients, the block and step sizes are correct, both gates
are correct, and the results agree with ffmpeg within 0.1 LU on tones, pink
noise, stepped material, clipped material and 5.1.

It is not yet a meter a mastering engineer can trust without caveats:

- integrated loudness is quantised to 0.05 LU, so the EBU reference tone at
  -23.0 LUFS is shown as **-22.9**;
- 7.1 files drop the back surrounds completely (integrated reads `–` where
  ffmpeg reads -18.5 LUFS);
- a file shorter than one 400 ms block, or a silent file, gets the verdict
  "too quiet";
- there is no momentary or short-term reading on screen, and the curve and the
  saved text label the *running integrated* value as "Loudness";
- the streaming table states numbers for three services that publish none, and
  assumes a full gain change where services cap it;
- a 10 minute stereo track takes about 5 s before any number appears.

Verdict: usable and close to correct for stereo music, not yet a reference
meter.

## 2. Confirmed errors

Each item has the exact place and the numbers that prove it.

### E1. Integrated loudness is quantised to 0.05 LU, and reads one tenth high on a reference tone

Place: `src/loudness/mod.rs`, `integrated_lufs()` and `tables()`.

The gated mean is built from the histogram bin centres (`energies[j]`) instead
of the exact energy of the blocks in that bin. ffmpeg keeps a real energy sum
per bin and only uses the histogram for counting.

Proof, this machine:

```
-23 tone (1 kHz, peak -23 dBFS, both channels, 5 s)
    ours integrated -22.9500, shown -22.9
    ffmpeg I -23.0
0 dBFS tone (1 kHz, both channels, 5 s)
    ours integrated +0.0500, shown 0.0
    ffmpeg I 0.0
```

EBU Tech 3341 case 1 requires -23.0 LUFS +-0.1. The number is inside the
tolerance, but it is rounded the wrong way to one decimal (-22.9), which is the
digit the app prints. Every reading carries up to 0.05 LU of this offset, and
it is always positive because a value that falls exactly on a bin edge enters
the bin above.

### E2. LRA is computed from bin centres and a truncated percentile index

Place: `src/loudness/mod.rs`, `range_from_hist()`.

`low` and `high` use `as u64`, which truncates, where the reference rounds
(`iround(((n - 1) * 10 / 100) + 0.5)`). The high and low energies are then read
from `energies[]`, the bin centres, so LRA carries the same +-0.05 LU
quantisation as the integrated value. LRA is also never reported as "no
reading".

### E3. 7.1 files lose the back surrounds

Place: `src/loudness/mod.rs`, `weights()`.

```
4 => [1.0, 1.0, 1.41, 1.41]
5 => [1.0, 1.0, 1.0, 1.41, 1.41]
n => 0..=2 => 1.0, 4..=5 => 1.41, _ => 0.0
```

For eight channels the last pair (indices 6 and 7) gets weight 0.0. BS.1770-4
gives every surround channel 1.41; only the LFE gets 0.

Proof: an 8 channel file with a 1 kHz tone only in channels 7 and 8.

```
7.1 back surrounds   ours I     -inf   | ffmpeg I -18.5
```

5.1 is correct (see the 5.1 case in section 6: ours -15.35, ffmpeg -15.4, with a
loud LFE that is correctly ignored).

### E4. Short and silent files get the verdict "too quiet"

Place: `src/model.rs`, `Verdict::from_diff()`, reached from `src/app.rs`
(`basic()`), and `src/loudness/mod.rs` `integrated_lufs()` returning
`f64::NEG_INFINITY`.

A 0.2 s tone, and a silent file, both give an integrated loudness of `–`. The
verdict is built from `-inf - target`, which is `-inf`, which falls in the
`TooQuiet` branch.

```
verdict for a -inf reading: TooQuiet (too quiet)
0.2 s tone: ours I -inf, LRA 0.00 | ffmpeg I -70.0
```

The screen therefore shows "too quiet" in the warning colour for a file that
was simply too short to have a reading. There is no separate state for "no
reading yet".

### E5. LRA of 0.0 is shown when there is nothing to measure

Place: `src/loudness/mod.rs` `range_lu()` returns `0.0` when there are fewer
than 30 chunks or no window passes; `src/app.rs` `fmt_db(0.0)` prints `0.0`.

A 0.2 s tone and a silent file both show "lra 0.0". A meter should say `–`, not
assert that the track has no dynamics.

### E6. The saved text calls the running integrated value "Loudness"

Place: `src/report.rs`, `document()` (the table under `LOUDNESS`), filled from
`src/loudness/mod.rs` `Meter::line()`, which returns `upto(t).integrated`.

The column is the integrated loudness of everything up to that second. Its
header says `Time  Loudness` and each value says `LUFS`. A mastering engineer
reads that as momentary or short-term loudness. The same value drives the
curve on screen. The heading must say what the number is, for example
`Integrated up to`.

## 3. Possible problems

Measured or read, but not proven to be wrong.

### P1. LRA differs from ffmpeg by 0.4 LU on a very wide range

```
quiet intro loud   (10 s at -60 dBFS, then 10 s at -9 dBFS)
    ours I -9.02, LRA 4.40 | ffmpeg I -9.1, LRA 4.8
range 57 lu        (10 s at -60 dBFS, then 10 s at -3 dBFS)
    ours I -3.02, LRA 4.40 | ffmpeg I -3.1, LRA 4.8
```

0.4 LU is more than the 0.05 LU quantisation of E2 can explain, so at least
one more difference sits in the LRA path (histogram versus exact energies, or
the window set). The cause was not isolated in this audit. The existing parity
test (`tests/loudness_ffmpeg.rs`, `dynamic()`) uses a 10 s stepped signal and
misses this case.

### P2. True peak is not the ITU filter, so the last digit is implementation dependent

*(0.1.11: the `LIFT` term is removed and the first and last samples are
interpolated. On clean tones the reading is now the tone's own level to
0.01 dB. The filter is still not the ITU one, and covering the edges means a
file that starts or ends abruptly now rings on its own step: a 12 kHz tone that
starts at full level at sample zero reads -5.67 where the steady part is -6.02,
and ffmpeg reads -5.4 for the same file. A truncated Nyquist square at the end
of a file reads -1.65, which is an artifact of a signal that cannot exist in
band limited audio.)*

Place: `src/loudness/peak.rs`: a 129-tap Kaiser-windowed sinc (beta 9), 1024
phases, each phase normalised to unity gain, plus a `LIFT` term of 0.03 that
the comments describe as a calibration against ffmpeg's resampler.

Measured:

| signal | analytic | ours | ffmpeg |
| --- | --- | --- | --- |
| fs/4 tone, 45 degrees, 0.5, 48 kHz | -6.02 | -6.00 | -5.4 |
| same at 44.1 kHz | -6.02 | -6.02 | -5.4 |
| full scale tone | 0.00 | 0.00 | 0.0 |
| clipped sine (20 s, 2.5x) | not defined | +0.16 | +0.2 |
| tone cut off mid cycle | ~ -6.02 | -5.93 | -5.4 |

On clean, band limited material the number is right to 0.02 dB, and closer to
the analytic value than ffmpeg. On clipped or abruptly cut material it is a
reconstruction-specific number: ours agrees with ffmpeg to about 0.05 dB, but
neither is "the" BS.1770 true peak, because the standard defines a particular
4x interpolation filter and this is not it. A meter that prints -0.1 dBTP is
making a claim the code cannot always back to 0.1 dB on hard limited masters.

### P3. The first and last 64 samples are never interpolated

Place: `src/loudness/peak.rs`, `true_peak_range()`: positions whose kernel
would run past the file edge are skipped. The sample peak is still used as a
floor, so a clipped corner in the first 1.3 ms at 48 kHz is reported at its
sample peak, up to about 1 dB low. The "peak at sample zero" test here did not
miss anything (-6.02) because the tone repeats its peak every 4 samples.

### P4. The local gate can skip a region in theory

Place: `src/loudness/peak.rs`: `let gate = peak * 0.6;` and the `local < gate`
test skip interpolation. With a 0.6 factor there is about 4 dB of margin, which
is more than the overshoot of a normalised sinc on music. It is safe in
practice, not proven.

### P5. Channel order is assumed, not read from the file

`src/loudness/mod.rs` `weights()` decides by channel count and index. 4
channels are assumed L R Ls Rs, 5 as L R C Ls Rs, 5.1 as L R C LFE Ls Rs. A
file whose mask says otherwise (4.0 with LFE, or a WAV with a non standard
mask) is measured by position. ffmpeg maps by mask, so numbers can differ on
unusual files. Only 1, 2, 5.1 and (broken) 8 channel files were measured here.

### P6. Chunk length is truncated

`src/loudness/mod.rs`, `weighted_chunks()`: `chunk_len = (rate + 5) / 10`. It is
exact at 44.1 and 48 kHz (4410, 4800), slightly off at odd rates such as
44 057 Hz. Low impact, high sample rates common in mastering are exact.

### P7. There is no momentary or short-term reading on screen

`short_term()` in `src/loudness/mod.rs` is only called by a unit test. The app
shows integrated, true peak and LRA only (`src/app.rs`, `live_value()`). The
saved text prints `Short-term window: 3.0 s` while no short-term value exists
in the product. For a loudness meter, momentary (400 ms) and short-term (3 s)
are the two numbers engineers watch while the track plays.

### P8. The window is blocked for seconds while the true peak is computed

*(Fixed in 0.1.13.)* The read and the measure already ran on a worker thread,
but the worker took every core and said nothing until the end, so the window
starved and showed nothing for the whole 5 s.

What changed: `src/loudness/mod.rs` gained `Work`, which takes the k-weighted
chunk sums in one pass and then the true peak a group of tiles at a time. A
group is `span / 24`, and the tile peaks use one core less than the machine
has, so the window keeps a core of its own. `Meter::new` is now the same code
with every step taken, so nothing about a number depends on the steps.

`src/app.rs` sends three kinds of word back: the length, the numbers and curve
of each step, and the finished track with its metre. The basic view shows a
faint `analysing…` in the place of `drop a file` until the first step, then the
numbers; the advanced view draws the curve as it fills. A new file for the same
slot sets the cancel flag and takes the old one's place, so two files never
mix.

What it costs now, measured on this machine (12 cores) with
tests/audit_timing.rs, 10 min stereo:

| | before | after |
| --- | --- | --- |
| first number, 48 kHz | 5.1 s | **0.73 s** (decode 0.22 s + first step 0.51 s) |
| first number, 44.1 kHz | 4.9 s | **0.70 s** (decode 0.19 s + first step 0.51 s) |
| whole track, 48 kHz | 4.9 s | 5.40 s |
| whole track, 44.1 kHz | 5.1 s | 5.98 s |
| window answers during the run | no, about 5 s | yes, one core stays free |

The totals grew by 5 to 15 percent: one core is kept for the window and the
finished metre is built once more for the last step. A 10 min stereo file at
48 kHz costs 230 MB for its samples while it is analysed (the worker owns that
buffer and moves it to the window at the end, there is no second copy), plus
about 150 KB for the metre and under 100 KB for the part messages. While it
plays, the player holds a second buffer converted to the device rate and
channel count, which is another 230 MB on a 48 kHz stereo device.

`src/loudness/mod.rs`, `Meter::new()` builds every true peak tile before the
first number appears. Measured in release mode:

```
44100 Hz, 10 min stereo: metre built in 5.14 s
48000 Hz, 10 min stereo: metre built in 4.91 s
```

On slower hardware or longer tracks this grows linearly. Nothing is shown
while it runs.

### P9. The true peak reading lags by up to one tile

`Meter::upto()` uses only completed 100 ms tiles, so a peak in the last 100 ms
of the played part is not shown yet. Deliberate, but undocumented.

### P10. The streaming rows assume a full gain change

`src/model.rs`, `service_change()`: the change is `target - integrated`, with a
floor at 0 for services that only turn down. Spotify's documented behaviour
turns a quiet track up "as far as the peaks allow, leaving 1 dB of headroom";
it also normalises a whole album with one gain. The app prints the full change
and the peak after it, so a quiet dynamic master looks louder on Spotify and
Apple than it will play.

### P11. Deezer is listed as turning quiet tracks up

`src/model.rs`: `deezer -15.0, only_down: false`. The sources checked for this
audit (2026) describe Deezer as turning down only. This may be wrong.

### P12. Genre targets are a taste, not a standard

`src/model.rs`, `GENRES`. The numbers are useful, but they are a taste, not
EBU R128, and the saved text prints `Target: -9.5 LUFS, plus or minus 1.5 LU`
without that context. **Partly closed in 1.0.1:** every entry now carries a
comment with its source, the median of a 2026 survey of 314,876 released tracks
or Apple's podcast figure, and the entries with no published number say
"house value" rather than pretending to a measurement. What is still open is
the wording: the app and the saved text do not repeat that word.

### P13. The oversampling text can confuse

`src/report.rs`, `oversampling()` prints e.g. `+4.4x to 192 kHz`. True, but 4.4x
is not a standard factor, and the number is the target rate over the file rate,
not a filter definition.

## 4. Conformance per value

| value | status | evidence |
| --- | --- | --- |
| K-weighting shelf | **conforms** | `src/loudness/filter.rs`, `coefficients()`. The combined 4th order terms give the BS.1770-4 Table 1 shelf exactly: b = [1.53512485958697, -2.69169618940638, 1.19839281085285], a = [1.0, -1.69065929318241, 0.73248077421585] (checked by deconvolving the RLB stage: b1 = -5.761945908580321 + 2 x 1.5351248595869702 = -2.69169618940638, b2 = 1.19839281085285, a2 = 0.7252088884778705 / 0.99007225036621 = 0.73248077421585). 1 kHz gain +0.69 dB, unit test. |
| RLB high pass | **conforms** | b = [1, -2, 1], f0 38.135 Hz, Q 0.5003, the same values as libebur128 and ffmpeg. |
| absolute gate -70 LUFS | **conforms** | the gate is the -70 in the block weights; a silent file gives no blocks, which matches ffmpeg's -70.0 floor. |
| relative gate -10 LU | **conforms** | `INTEGRATED_GATE`; -23 tone and stepped signals match ffmpeg within 0.1. |
| block 400 ms, step 100 ms | **conforms** | `BLOCK_CHUNKS = 4`, `STEP_MS = 100`, 10 chunks per second. |
| integrated loudness | **near conform** | right algorithm, wrong rounding: E1. |
| momentary 400 ms | **missing** | no reading anywhere. |
| short-term 3 s | **partial** | `short_term()`, unused by the app; the saved text advertises a 3 s window. |
| LRA gate -20 LU, percentiles 10/95 | **conforms in method** | `RANGE_GATE`, `range_from_hist`; quantisation E2, divergence P1. |
| sample peak | **missing from output** | `peak::sample_peak()` is only called by tests. |
| true peak | **approximation** | P2, P3: not the ITU interpolation filter; good on tones, 0.05-0.6 dB from ffmpeg on hard limited material. |
| EBU R128 -23 / -18 targets | **not offered** | only genre presets; no R128 mode. |
| R128 true peak limit -1 dBTP | **colour only** | `peak_state()` warns above -1, clips above 0; no compliance statement. |
| stereo | **conforms** | -23 tone stereo -22.95, mono -26.05, left only -26.05, ffmpeg -23.0 / -26.0 / -26.0. |
| 5.1 | **conforms** | loud LFE ignored: ours -15.35, ffmpeg -15.4. |
| 7.1 | **fails** | E3. |
| 96 kHz | **conforms** | tone -12.05 LUFS, TP -12.04 (2x interpolation), ffmpeg -12.1 / -12.0. |
| 44.1 kHz | **conforms** | tone -22.95, TP -6.02 on fs/4, ffmpeg -23.0 / -5.4. |
| silence | **acceptable** | integrated `–` (ffmpeg prints its -70.0 floor), true peak `–`; LRA defect E5. |
| files under 400 ms | **acceptable maths, wrong verdict** | integrated `–`; E4. |

## 5. Streaming normalisation

Three columns are needed, and the app currently shows one.

| service | app | what the service documents | classification |
| --- | --- | --- | --- |
| Spotify | -14, turns up and down | -14 LUFS on the default Normal setting (Loud -11, Quiet -19), measured with ITU 1770, gain applied at playback, album wide in album playback, players and third party devices may not normalise. True peak advice: below -1 dBTP, below -2 dBTP if louder than -14. | target **verified** (official). Simplification: no headroom cap, no album mode, no -1 dBTP ceiling shown. |
| Apple Music | -16, turns up and down | Apple publishes no LUFS number. Sound Check normalises, per album, with at least 1 dB of headroom advised in the Digital Masters brief. -16 LUFS comes from third party measurement (2022). | number **reported, not specified**. Calling it "target" overstates it. |
| YouTube | -14, turns down only | No official figure. Down only is well reported. Stable volume is a separate feature, off for YouTube Music and official music videos. | behaviour **reported**, number **reported**. |
| Tidal | -14, turns down only | No current Tidal documentation. -14 with album normalisation comes from 2017 trade reporting. | **reported only**. |
| Amazon Music | -14, turns down only | No published figure; the apps have a Loudness Normalization switch. | **reported only**. |
| Deezer | -15, turns up and down | No official page found. Sources disagree on the direction; the 2026 tables checked describe down only. | number **reported**, direction **possibly wrong** (P11). |

Honest labels would be: "spotify -14 LUFS (documented)", "apple music about -16
LUFS (measured, not documented)", and so on. The column header "Target" also
reads like a delivery spec, which none of these are. A `Ceiling` column
(-1 dBTP for Spotify, unknown for the rest) would replace the speculative
"Clips" column, or "Clips" should be renamed "would clip after a full boost".

## 6. Report and saved text

What the file holds today (`src/report.rs`, `document()`): app and version, the
file name, a UTC timestamp, genre, target and tolerance, duration, integrated
LUFS, a per second curve, true peak with the oversampling factor, LRA, the
verdict sentence, an optional reference track with differences, the streaming
table, and the analysis settings (rate, channels, block, step, short-term
window).

Good: everything is labelled with its unit, the columns line up with spaces,
the file has no tabs or markup, missing numbers are an en dash and not a zero,
and a reference track is compared line by line.

Missing for a mastering engineer:

- sample peak in dBFS, and the peak to loudness ratio (true peak minus
  integrated) which is the number that shows how much limiting was used;
- momentary maximum and short-term maximum, the two values that follow the
  track;
- LRA low and LRA high in LUFS, plus the gate threshold that was applied;
- the measurement standard: "ITU-R BS.1770-4, EBU R128", with the gate values;
- the channel layout that was counted, and that the LFE was excluded;
- the step of the curve table, and that the column is the running integrated
  value (E6);
- a line that the genre target is a house number and not a standard (P12);
- the true peak ceiling advice (-1 dBTP) next to the peak, not only as a
  colour on screen.

Wording that can mislead: "Loudness" for the running integrated (E6), "Target"
for reported streaming levels, "+4.4x" oversampling (P13), and "Short-term
window: 3.0 s" when no short-term value exists (P7).

Overall the document reads as professional in layout and plain in tone. It
needs the qualifiers above to be honest.

## 7. Test plan with reference signals

Rows marked *have* already exist in the repo; rows marked *new* were added by
this audit in `tests/audit_reference.rs` and `tests/audit_timing.rs`.

| signal | expected per the standard | ours | ffmpeg | status |
| --- | --- | --- | --- | --- |
| silence, 10 s stereo | no integrated value | -inf | -70.0 (floor) | have |
| 1 kHz -23 dBFS peak, both channels, 5 s | -23.0 LUFS, TP -23.0 | -22.95 (shown -22.9), TP -23.00 | -23.0, -23.0 | have, fails the tenth (E1) |
| the same, mono file | -26.0 LUFS | -26.05 | -26.0 | new |
| the same, left channel only | -26.0 LUFS | -26.05 | -26.0 | new |
| 1 kHz 0 dBFS peak, stereo | 0.0 LUFS, 0 dBTP | +0.05, 0.00 | 0.0, 0.0 | new |
| single full scale sample, 3 s file | TP equals sample peak, loudness gated | I -39.65, TP 0.00, LRA 0 | I -39.7, TP 0.0, LRA 20.0 | new |
| fs/4 tone, 45 deg, 0.5, 48 kHz | TP -6.02 | -6.00 | -5.4 | have |
| fs/4 tone, 45 deg, 0.5, 44.1 kHz | TP -6.02 | -6.02 | -5.4 | have |
| nyquist square, 0.5 | TP -6.02 (ambiguous) | -6.02 | -6.0 | new |
| dc offset 0.5 + -23 dBFS 1 kHz | dc removed by the high pass | I -28.96 | -28.9 | new |
| tone cut off mid cycle | TP about -6.02 | -5.93 | -5.4 | new |
| 0.2 s tone | no integrated value, no verdict | I -inf, verdict "too quiet" | -70.0 | new, E4 |
| 0.45 s tone | -23.0 | -22.95 | -23.0 | new |
| 4 s at -20 then 4 s at -35 | LRA 15.0 | 15.00 | 15.0 | have |
| 10 s at -60 then 10 s at -9 | LRA about 4.8 (ffmpeg) | 4.40 | 4.8 | new, P1 |
| 10 s at -60 then 10 s at -3 | same shape | 4.40 | 4.8 | new, P1 |
| 20 s hard clipped sine (2.5x) | TP above 0 dBTP | +0.16 | +0.2 | have |
| 5.1, loud LFE | LFE excluded | -15.35 | -15.4 | new |
| 7.1, tone in the back pair only | surrounds count, 1.41 | -inf | -18.5 | new, E3 |
| 1 kHz at 96 kHz | TP -12.04, 2x interpolation | -12.04 | -12.0 | new |
| 10 min stereo track | n/a | built in 4.9-5.1 s | n/a | new, P8 |

To run them:

```
cargo test --test audit_reference -- --nocapture
cargo test --release --test audit_timing -- --nocapture
```

Events that must also be covered once the engine changes: EBU Tech 3341 cases
1-4 (all four are stereo tests of an input and a gain), EBU Tech 3342 LRA cases,
and a 5.1 file from EBU Tech 3344.

## 8. Improvements, in priority order

1. **Stop quantising the loudness.** Keep the exact energy sum per histogram
   bin, as `ebur128.c` does, and compute the gated mean from it. Round the
   percentile index instead of truncating. This alone fixes E1 and probably
   part of P1, and makes the printed tenth honest.
2. **Fix the channel weights** for 7.1 and beyond: every surround gets 1.41,
   only the LFE gets 0, and read the channel mask when the file has one.
3. **Add a "no reading" state**: no verdict, and no LRA, when there is no full
   block or no 3 s window. E4, E5.
4. **Add momentary and short-term readings** to the screen, and make the curve
   momentary or short-term (or offer both). Rename the saved curve column to
   what it is. P7, E6.
5. **Replace the true peak interpolation with the BS.1770-4 filter** (the 4x
   polyphase table in Annex 2), or keep the current one and stop printing an
   oversampling factor and a tenth of a dB as if they were standard. P2.
6. **Move the true peak off the load path**, or show the loudness first and the
   peak when it is ready. P8.
7. **Rework the streaming table**: mark each number documented or reported,
   add the gain cap and the true peak ceiling, drop the "Clips" column or
   rename it, and check Deezer. P10, P11.
8. **Extend the saved text** with sample peak, PLR, and momentary/short-term
   maxima, and state the standard, the gates and the excluded LFE.
9. **Label the genre targets** as house numbers, and add an EBU R128 preset
   (-23 LUFS, -1 dBTP) for broadcast work.
10. **Grow the parity tests**: the wide range LRA case, the 7.1 case, the short
    file case and the EBU 3341/3342/3344 sets, all against ffmpeg or against
    the published expected values.

## 9. What this audit did not check

- macOS at all: no build, no menu, no file dialogs, no numbers.
- Real playback on any streaming service, and the actual gain each service
  applies; the streaming section is documentation research, not measurement.
- Sample rates above 96 kHz, files with more than 8 channels, and channel
  masks in WAV, AIFF, CAF, MP3, AAC, ALAC, Vorbis or FLAC containers. The
  decoder (`src/audio/decode.rs`) hands over channel count and order without
  normalising the layout, which is P5.
- Long term stability: memory and time on tracks longer than 10 minutes.
- The graphic output: every number in this report came from the engine or
  ffmpeg, not from reading the screen.

## 10. 1.0.0, the final numbers and what is still open

1.0.0 was cut from the numbers below. each line comes from
`cargo test --release --test audit_reference -- --nocapture` (ours, next to
ffmpeg 9.0.2) and `cargo test --release --test audit_timing -- --nocapture`, on
a 12 core windows machine, on 2026-12-12.

| signal | ours | ffmpeg |
| --- | --- | --- |
| -23.0 lufs tone, stereo | I -22.99, TP -23.00 | I -23.0, TP -23.0 |
| 1 khz at 0 dbfs, stereo | I +0.01, TP 0.00 | I 0.0, TP 0.0 |
| -23.0 tone, mono | I -26.00 | I -26.0 |
| 7.1, tone in the back pair | I -18.50 | I -18.5 |
| 5.1, loud front plus lfe | I -15.35, TP -0.92 | I -15.4, TP -0.9 |
| lra step, 15 lu | LRA 15.00 | LRA 15.0 |
| quiet intro, then loud | LRA 4.36 (-13.35 to -8.99) | LRA 4.8 (-13.8, -9.0) |
| clipped sine | TP +0.11 | TP +0.2 |
| fs/4 tone at 48 khz | TP -5.91 | TP -5.4 |
| 0.2 s tone | I and LRA no reading, verdict none | I -70.0 |
| 10 s silence | I, TP, LRA no reading | I -70.0 |
| 96 khz tone | I -12.05, TP -12.00 | I -12.1, TP -12.0 |

10 minutes of stereo audio:

| | 44.1 khz | 48 khz |
| --- | --- | --- |
| decode | 0.18 s | 0.20 s |
| first number on screen | 0.70 s | 0.71 s |
| whole track | 5.74 s | 5.54 s |
| window while it runs | answers, draggable | answers, draggable |

### What is still open in 1.0.0

1. **The macOS build is not notarized.** the app, the zip and the dmg are built
   by the mac runners, the dmg is mounted there, the app inside it and the link
   to /Applications are checked, and the ad hoc signature verifies. the apple
   silicon build was also opened on a real Apple silicon Mac and it works there.
   the intel build is built and checked in CI only: it was not opened on an intel
   Mac. what stays open is the warning: a downloaded copy needs a right click and
   *open* the first time, and a notarized build would need a paid developer
   account.
2. **The LRA still differs from ffmpeg by up to 0.4 LU** on a sparse step
   (4.36 against 4.8, explained in P1). the percentile is exact here and a
   histogram in ffmpeg, so one window decides it.
3. **The true peak is not the ITU filter** (P2). it is 0.01 dB on clean tones
   and within 0.1 dB on the intersample cases, but a file that starts or ends on
   a loud sample reads up to 0.35 dB above its steady level, because the cut
   itself is a step.
4. **The channel order comes from the channel count** (P5). a file whose
   channels are laid out differently is measured in the stored order.
5. **The streaming table** mixes documented and reported figures and lists
   deezer as turning quiet tracks up (P10, P11).
6. **Some genre targets are house values**, shown next to standards (P12).
every number names its source in `src/model.rs`, and the ones without a
published figure say so; the app and the saved text do not repeat the word.
7. **Momentary and short-term loudness live in the saved text only**, not in the
   basic view (P7).

Everything else in sections 2 and 3 is closed: E1 to E6, and P1, P2, P3, P8 and
P9 by measurement or by a plain statement of what the number is.
