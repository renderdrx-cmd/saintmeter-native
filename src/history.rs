// the last readings, kept between starts so the advanced view can show them.
// the file sits in the app data folder with the settings, so an uninstall
// takes both.

use std::path::{Path, PathBuf};

use crate::settings;

/// how many readings are kept. the oldest is dropped.
pub const MAX: usize = 20;

pub const FILE: &str = "history";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub genre: String,
    /// yyyy-mm-dd, utc.
    pub date: String,
    pub lufs: f64,
    pub true_peak: f64,
    pub lra: f64,
}

pub fn path() -> Option<PathBuf> {
    settings::dir().map(|d| d.join(FILE))
}

/// the saved readings, newest first.
pub fn load() -> Vec<Entry> {
    match path() {
        Some(path) => read(&path),
        None => Vec::new(),
    }
}

/// add one reading at the front, keep the last `MAX`, and write the file.
pub fn push(entry: Entry) {
    let Some(path) = path() else {
        return;
    };
    let mut entries = read(&path);
    entries.insert(0, entry);
    entries.truncate(MAX);
    let _ = write(&path, &entries);
}

pub fn read(path: &Path) -> Vec<Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(parse)
        .take(MAX)
        .collect::<Vec<Entry>>()
}

pub fn write(path: &Path, entries: &[Entry]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = String::new();
    for e in entries.iter().take(MAX) {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            e.date,
            clean(&e.genre),
            fmt(e.lufs),
            fmt(e.true_peak),
            fmt(e.lra),
            clean(&e.name)
        ));
    }
    std::fs::write(path, text)
}

/// one line back to an entry. the name comes last, so a tab in it does not
/// break the other fields.
fn parse(line: &str) -> Option<Entry> {
    let mut parts = line.splitn(6, '\t');
    let date = parts.next()?;
    let genre = parts.next()?;
    let lufs = parts.next()?.parse().ok()?;
    let true_peak = parts.next()?.parse().ok()?;
    let lra = parts.next()?.parse().ok()?;
    let name = parts.next()?;
    Some(Entry {
        name: name.to_string(),
        genre: genre.to_string(),
        date: date.to_string(),
        lufs,
        true_peak,
        lra,
    })
}

/// keep the file to one line per reading.
fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn fmt(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.2}")
    } else {
        "-inf".to_string()
    }
}

/// the date of today, in utc, as yyyy-mm-dd.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// days since 1970-01-01 to a gregorian date, howard hinnant's algorithm.
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("saintmeter-history-{}-{name}", std::process::id()));
        p.push(FILE);
        p
    }

    fn entry(n: usize) -> Entry {
        Entry {
            name: format!("track {n}.wav"),
            genre: "techno".to_string(),
            date: "2026-12-10".to_string(),
            lufs: -14.5,
            true_peak: -5.4,
            lra: 6.2,
        }
    }

    #[test]
    fn a_reading_goes_in_and_comes_back() {
        let path = temp("round");
        write(&path, &[entry(1), entry(2)]).unwrap();
        let back = read(&path);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], entry(1));
        assert_eq!(back[1].name, "track 2.wav");
        assert!((back[0].lufs + 14.5).abs() < 1e-9);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn the_oldest_falls_off_at_twenty() {
        let path = temp("limit");
        let many: Vec<Entry> = (0..25).map(entry).collect();
        write(&path, &many).unwrap();
        assert_eq!(read(&path).len(), MAX);
        assert_eq!(read(&path)[0].name, "track 0.wav");
        assert_eq!(read(&path)[MAX - 1].name, "track 19.wav");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn broken_lines_are_skipped() {
        let path = temp("junk");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "nonsense\n2026-12-10\ttechno\t-9.00\t-1.00\t5.00\tok.wav\n",
        )
        .unwrap();
        let back = read(&path);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, "ok.wav");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn dates_from_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(1), (1970, 1, 2));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
        assert_eq!(today().len(), 10);
    }
}
