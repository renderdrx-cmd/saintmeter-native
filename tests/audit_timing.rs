// audit only: how long the numbers take for a long track. prints, asserts
// nothing about the result.
//
// cargo test --test audit_timing -- --nocapture

use std::time::Instant;

use saintmeter::loudness::Meter;

#[test]
fn analysis_time_for_a_ten_minute_track() {
    for rate in [44_100u32, 48_000] {
        let frames = rate as usize * 600;
        let mut samples = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f64 / rate as f64;
            let v = ((std::f64::consts::TAU * 1000.0 * t).sin() * 0.25) as f32;
            samples.push(v);
            samples.push(v);
        }
        let start = Instant::now();
        let meter = Meter::new(&samples, 2, rate);
        let built = start.elapsed();
        let start = Instant::now();
        let full = meter.full();
        let read = start.elapsed();
        println!(
            "{rate} hz, 10 min stereo: metre built in {:.2} s, full reading in {:.3} s, \
             integrated {:.2}, true peak {:.2}",
            built.as_secs_f64(),
            read.as_secs_f64(),
            full.integrated,
            full.true_peak
        );
    }
}
