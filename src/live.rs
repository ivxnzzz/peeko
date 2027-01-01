//! What Peeko shows about the day, the music and the pc.
use crate::draw::Pic;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Player {
    Toggle,
    Next,
    Back,
    /// Seconds from the start
    Seek(f32),
}

#[derive(Clone, Default)]
pub struct Music {
    pub title: String,
    pub artist: String,
    /// The app that plays, as Windows calls it
    pub app: String,
    pub playing: bool,
    /// Seconds. A length of 0 means the app does not tell.
    pub pos: u32,
    pub len: u32,
    pub seek: bool,
    pub art: Option<Arc<Pic>>,
}

impl PartialEq for Music {
    fn eq(&self, o: &Self) -> bool {
        let art = match (&self.art, &o.art) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        art && (&self.title, &self.artist, &self.app) == (&o.title, &o.artist, &o.app) && (self.playing, self.pos, self.len, self.seek) == (o.playing, o.pos, o.len, o.seek)
    }
}

/// Something you copied. `pic` is a picture the way Windows keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub text: String,
    pub pic: Option<Arc<Vec<u8>>>,
    pub size: (u32, u32),
}

impl Clip {
    pub fn kind(&self) -> &'static str {
        let t = self.text.trim();
        if self.pic.is_some() {
            "picture"
        } else if (t.starts_with("https://") || t.starts_with("http://")) && !t.contains(char::is_whitespace) {
            "link"
        } else {
            "text"
        }
    }

    /// On one line
    pub fn show(&self) -> String {
        if self.pic.is_some() {
            return format!("{} x {}", self.size.0, self.size.1);
        }
        let t = self.text.trim();
        let t = t.strip_prefix("https://").unwrap_or(t);
        t.chars().take(400).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// `None` means the pc does not have it, or does not tell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pc {
    pub cpu: Option<u32>,
    /// Used and all, in megabytes
    pub memory: Option<(u64, u64)>,
    /// Free and all, in gigabytes
    pub disk: Option<(u64, u64)>,
    /// Percent, whether it charges, and minutes left
    pub battery: Option<(u32, bool, Option<u32>)>,
    /// Percent, and whether it is muted
    pub volume: Option<(u32, bool)>,
    pub bright: Option<u32>,
    /// The name of the connection, and whether it is wifi
    pub net: Option<(String, bool)>,
    /// On or off
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

pub fn percent(part: u64, all: u64) -> u32 {
    if all == 0 { 0 } else { (part.min(all) * 100 + all / 2).wrapping_div(all) as u32 }
}

/// 84 as 1:24, and 3700 as 1:01:40
pub fn mmss(s: u32) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

// ---- the calendar ----

pub type Day = (i32, u32, u32);

pub const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
pub const DAYS: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

/// Days since 1 january 1970
fn number((y, m, d): Day) -> i64 {
    let y = y as i64 - (m <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m as i64 + 9) % 12) + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

fn day(n: i64) -> Day {
    let n = n + 719468;
    let era = n.div_euclid(146097);
    let doe = n.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

/// 0 is sunday
pub fn weekday(d: Day) -> usize {
    (number(d) + 4).rem_euclid(7) as usize
}

pub fn days_in(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (number((ny, nm, 1)) - number((y, m, 1))) as u32
}

pub fn add_days(d: Day, n: i64) -> Day {
    let r = day(number(d) + n);
    if (1900..=2200).contains(&r.0) { r } else { d }
}

pub fn add_months((y, m, d): Day, n: i32) -> Day {
    let all = y * 12 + m as i32 - 1 + n;
    let (y2, m2) = (all.div_euclid(12), all.rem_euclid(12) as u32 + 1);
    if !(1900..=2200).contains(&y2) {
        return (y, m, d);
    }
    (y2, m2, d.min(days_in(y2, m2)))
}

/// "today", "in 3 days", "5 days ago"
pub fn away(d: Day, today: Day) -> String {
    match number(d) - number(today) {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        n if n > 0 => format!("in {n} days"),
        n => format!("{} days ago", -n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days() {
        assert_eq!(number((1970, 1, 1)), 0);
        assert_eq!(weekday((2027, 1, 1)), 5);
        assert_eq!(weekday((2024, 2, 29)), 4);
        assert_eq!((days_in(2027, 2), days_in(2028, 2), days_in(1900, 2), days_in(2026, 12)), (28, 29, 28, 31));
        assert_eq!(add_days((2026, 12, 31), 1), (2027, 1, 1));
        assert_eq!(add_months((2027, 1, 31), 1), (2027, 2, 28));
        assert_eq!(add_months((2027, 1, 15), -1), (2026, 12, 15));
        assert_eq!(add_months((2200, 12, 15), 1), (2200, 12, 15));
        for n in (-30000..90000).step_by(37) {
            assert_eq!(number(day(n)), n);
        }
        assert_eq!(away((2027, 1, 4), (2027, 1, 1)), "in 3 days");
        assert_eq!(away((2026, 12, 31), (2027, 1, 1)), "yesterday");
    }

    #[test]
    fn numbers() {
        assert_eq!((mmss(84), mmss(3700), mmss(0)), ("1:24".into(), "1:01:40".into(), "0:00".into()));
        assert_eq!((percent(1, 2), percent(5, 0), percent(9, 3)), (50, 0, 100));
    }
}
