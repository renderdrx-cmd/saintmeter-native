// shared data: genre targets, streaming services, verdict.

use std::fmt;

pub const INTEGRATED_ABS_GATE: f64 = -70.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    BitLoud,
    BitQuiet,
    TooLoud,
    TooQuiet,
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Verdict::Ok => "ok",
            Verdict::BitLoud => "a bit loud",
            Verdict::BitQuiet => "a bit quiet",
            Verdict::TooLoud => "too loud",
            Verdict::TooQuiet => "too quiet",
        };
        f.write_str(s)
    }
}

impl Verdict {
    pub fn is_warn(self) -> bool {
        !matches!(self, Verdict::Ok)
    }

    /// the one word the meter shows under the chart. lowercase, short.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Ok => "on target",
            Verdict::BitLoud | Verdict::TooLoud => "too loud",
            Verdict::BitQuiet | Verdict::TooQuiet => "too quiet",
        }
    }

    /// tolerance is the "ok" band in lu. the "a bit" band adds 1.5 lu.
    pub fn from_diff(diff: f64, tolerance: f64) -> Verdict {
        let d = diff.abs();
        if d <= tolerance {
            Verdict::Ok
        } else if d <= tolerance + 1.5 {
            if diff > 0.0 {
                Verdict::BitLoud
            } else {
                Verdict::BitQuiet
            }
        } else if diff > 0.0 {
            Verdict::TooLoud
        } else {
            Verdict::TooQuiet
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct Genre {
    pub name: &'static str,
    pub target: f64,
    pub tolerance: f64,
}

/// all lowercase, short words.
pub const GENRES: &[Genre] = &[
    Genre {
        name: "hard techno / dnb",
        target: -7.5,
        tolerance: 1.5,
    },
    Genre {
        name: "techno",
        target: -8.5,
        tolerance: 1.5,
    },
    Genre {
        name: "tech house / house",
        target: -9.0,
        tolerance: 1.5,
    },
    Genre {
        name: "melodic / progressive house",
        target: -10.0,
        tolerance: 1.5,
    },
    Genre {
        name: "deep house / minimal",
        target: -10.5,
        tolerance: 1.5,
    },
    Genre {
        name: "edm / dance",
        target: -8.5,
        tolerance: 1.5,
    },
    Genre {
        name: "hip-hop / trap",
        target: -9.5,
        tolerance: 1.5,
    },
    Genre {
        name: "pop",
        target: -9.5,
        tolerance: 1.5,
    },
    Genre {
        name: "r&b / soul",
        target: -10.5,
        tolerance: 1.5,
    },
    Genre {
        name: "rock / indie",
        target: -10.5,
        tolerance: 1.5,
    },
    Genre {
        name: "metal",
        target: -9.0,
        tolerance: 1.5,
    },
    Genre {
        name: "country / folk",
        target: -11.5,
        tolerance: 1.5,
    },
    Genre {
        name: "acoustic / singer-songwriter",
        target: -12.5,
        tolerance: 1.5,
    },
    Genre {
        name: "jazz",
        target: -12.5,
        tolerance: 1.5,
    },
    Genre {
        name: "classical / orchestral",
        target: -16.0,
        tolerance: 2.0,
    },
    Genre {
        name: "ambient / downtempo",
        target: -14.0,
        tolerance: 2.0,
    },
    Genre {
        name: "podcast / voice",
        target: -16.0,
        tolerance: 1.0,
    },
];

pub const DEFAULT_GENRE: usize = 1;

#[derive(Copy, Clone, Debug)]
pub struct Service {
    pub name: &'static str,
    pub target: f64,
    /// true when the service never turns a quiet track up.
    pub only_down: bool,
}

pub const SERVICES: &[Service] = &[
    Service {
        name: "spotify",
        target: -14.0,
        only_down: false,
    },
    Service {
        name: "apple music",
        target: -16.0,
        only_down: false,
    },
    Service {
        name: "youtube",
        target: -14.0,
        only_down: true,
    },
    Service {
        name: "tidal",
        target: -14.0,
        only_down: true,
    },
    Service {
        name: "amazon music",
        target: -14.0,
        only_down: true,
    },
    Service {
        name: "deezer",
        target: -15.0,
        only_down: false,
    },
];

/// signed change a service applies, in lu. quiet tracks are never turned up
/// by services that only turn down.
pub fn service_change(svc: &Service, integrated: f64) -> f64 {
    let raw = svc.target - integrated;
    if svc.only_down && raw > 0.0 { 0.0 } else { raw }
}

/// the change a service makes, as the meter writes it: no change, or a signed
/// number in lu. an en dash when there is no reading yet.
pub fn service_text(svc: &Service, integrated: f64) -> String {
    if !integrated.is_finite() {
        return "\u{2013}".to_string();
    }
    let change = service_change(svc, integrated);
    if change.abs() < 0.05 {
        "no change".to_string()
    } else {
        format!("{change:+.1}")
    }
}

/// true peak states. below -1 is good, above -1 is a warning, above 0 clips.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PeakState {
    Good,
    Warn,
    Clip,
}

pub fn peak_state(true_peak_db: f64) -> PeakState {
    if true_peak_db > 0.0 {
        PeakState::Clip
    } else if true_peak_db > -1.0 {
        PeakState::Warn
    } else {
        PeakState::Good
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_bands() {
        assert_eq!(Verdict::from_diff(0.4, 1.5), Verdict::Ok);
        assert_eq!(Verdict::from_diff(-1.5, 1.5), Verdict::Ok);
        assert_eq!(Verdict::from_diff(2.0, 1.5), Verdict::BitLoud);
        assert_eq!(Verdict::from_diff(-2.9, 1.5), Verdict::BitQuiet);
        assert_eq!(Verdict::from_diff(3.1, 1.5), Verdict::TooLoud);
        assert_eq!(Verdict::from_diff(-4.0, 1.5), Verdict::TooQuiet);
        // podcast is tighter, classical is wider
        assert_eq!(Verdict::from_diff(1.2, 1.0), Verdict::BitLoud);
        assert_eq!(Verdict::from_diff(1.9, 2.0), Verdict::Ok);
    }

    #[test]
    fn verdict_words() {
        assert_eq!(Verdict::from_diff(0.2, 1.5).word(), "on target");
        assert_eq!(Verdict::from_diff(2.4, 1.5).word(), "too loud");
        assert_eq!(Verdict::from_diff(-2.4, 1.5).word(), "too quiet");
        assert_eq!(Verdict::from_diff(9.0, 1.0).word(), "too loud");
    }

    #[test]
    fn service_text_values() {
        let spotify = SERVICES.iter().find(|s| s.name == "spotify").unwrap();
        let youtube = SERVICES.iter().find(|s| s.name == "youtube").unwrap();
        assert_eq!(service_text(spotify, -20.0), "+6.0");
        assert_eq!(service_text(spotify, -9.0), "-5.0");
        assert_eq!(service_text(youtube, -20.0), "no change");
        assert_eq!(service_text(youtube, -10.0), "-4.0");
        assert_eq!(service_text(spotify, -14.0), "no change");
        assert_eq!(service_text(spotify, f64::NEG_INFINITY), "\u{2013}");
    }

    #[test]
    fn services_only_turn_down() {
        let youtube = SERVICES.iter().find(|s| s.name == "youtube").unwrap();
        assert_eq!(service_change(youtube, -20.0), 0.0);
        assert_eq!(service_change(youtube, -10.0), -4.0);
        let spotify = SERVICES.iter().find(|s| s.name == "spotify").unwrap();
        assert_eq!(service_change(spotify, -20.0), 6.0);
    }

    #[test]
    fn peak_states() {
        assert_eq!(peak_state(-3.0), PeakState::Good);
        assert_eq!(peak_state(-0.5), PeakState::Warn);
        assert_eq!(peak_state(0.2), PeakState::Clip);
    }
}
