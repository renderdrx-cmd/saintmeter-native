// bs.1770-4 k-weighting. the coefficients are the ones ffmpeg uses, so the
// numbers line up with `ffmpeg -af ebur128`.

use std::f64::consts::PI;

/// pre-filter (high shelf) and rlb high-pass, combined into one 4th order
/// direct form iir, exactly like libavfilter/ebur128.c.
pub fn coefficients(samplerate: f64) -> ([f64; 5], [f64; 5]) {
    let f0 = 1681.974450955533;
    let gain = 3.999843853973347;
    let q = 0.7071752369554196;

    let k = (PI * f0 / samplerate).tan();
    let vh = 10f64.powf(gain / 20.0);
    let vb = vh.powf(0.4996667741545416);

    let a0 = 1.0 + k / q + k * k;
    let pb = [
        (vh + vb * k / q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / q + k * k) / a0,
    ];
    let pa = [1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];

    let f0 = 38.13547087602444;
    let q = 0.5003270373238773;
    let k = (PI * f0 / samplerate).tan();

    let rb = [1.0, -2.0, 1.0];
    let ra = [
        1.0,
        2.0 * (k * k - 1.0) / (1.0 + k / q + k * k),
        (1.0 - k / q + k * k) / (1.0 + k / q + k * k),
    ];

    let mut b = [0.0; 5];
    let mut a = [0.0; 5];
    b[0] = pb[0] * rb[0];
    b[1] = pb[0] * rb[1] + pb[1] * rb[0];
    b[2] = pb[0] * rb[2] + pb[1] * rb[1] + pb[2] * rb[0];
    b[3] = pb[1] * rb[2] + pb[2] * rb[1];
    b[4] = pb[2] * rb[2];

    a[0] = pa[0] * ra[0];
    a[1] = pa[0] * ra[1] + pa[1] * ra[0];
    a[2] = pa[0] * ra[2] + pa[1] * ra[1] + pa[2] * ra[0];
    a[3] = pa[1] * ra[2] + pa[2] * ra[1];
    a[4] = pa[2] * ra[2];

    (b, a)
}

/// one filter state per channel.
pub struct KWeight {
    b: [f64; 5],
    a: [f64; 5],
    v: Vec<[f64; 5]>,
}

impl KWeight {
    pub fn new(samplerate: f64, channels: usize) -> Self {
        let (b, a) = coefficients(samplerate);
        Self {
            b,
            a,
            v: vec![[0.0; 5]; channels],
        }
    }

    #[inline]
    pub fn step(&mut self, channel: usize, x: f64) -> f64 {
        let v = &mut self.v[channel];
        let x = x - self.a[1] * v[1] - self.a[2] * v[2] - self.a[3] * v[3] - self.a[4] * v[4];
        let y = self.b[0] * x
            + self.b[1] * v[1]
            + self.b[2] * v[2]
            + self.b[3] * v[3]
            + self.b[4] * v[4];
        v[4] = v[3];
        v[3] = v[2];
        v[2] = v[1];
        v[1] = x;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain_db(freq: f64, rate: f64) -> f64 {
        let (b, a) = coefficients(rate);
        let w = std::f64::consts::TAU * freq / rate;
        let (mut br, mut bi, mut ar, mut ai) = (0.0, 0.0, 0.0, 0.0);
        for (k, (bk, ak)) in b.iter().zip(a.iter()).enumerate() {
            let c = (w * k as f64).cos();
            let s = -(w * k as f64).sin();
            br += bk * c;
            bi += bk * s;
            ar += ak * c;
            ai += ak * s;
        }
        20.0 * ((br * br + bi * bi).sqrt() / (ar * ar + ai * ai).sqrt()).log10()
    }

    #[test]
    fn one_khz_is_about_zero_db() {
        // the reason a -23 dbfs 1 khz tone reads -23 lufs.
        // 0.691 db is exactly what cancels the -0.691 offset in bs.1770.
        let g = gain_db(1000.0, 48_000.0);
        assert!((g - 0.691).abs() < 0.1, "1 khz gain {g} db");
        assert!(gain_db(20.0, 48_000.0) < -10.0, "20 hz not cut");
        assert!(gain_db(10_000.0, 48_000.0) > 3.0, "10 khz shelf missing");
    }

    #[test]
    fn filter_runs() {
        let mut f = KWeight::new(48_000.0, 2);
        for i in 0..1000 {
            let t = i as f64 / 48_000.0;
            let _ = f.step(0, (std::f64::consts::TAU * 1000.0 * t).sin());
            let _ = f.step(1, 0.0);
        }
    }
}
