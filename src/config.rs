//! Settings (peeko.txt) and the pinned apps (pins.txt). Both are plain text you can edit by hand.

/// Where on the screen Peeko lives
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

impl Edge {
    const ALL: [Edge; 4] = [Edge::Bottom, Edge::Left, Edge::Top, Edge::Right];
    pub fn name(self) -> &'static str {
        match self {
            Edge::Bottom => "bottom",
            Edge::Top => "top",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
    /// Around the screen
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|e| *e == self).unwrap_or(0);
        Self::ALL[(i + 1) % 4]
    }
    /// The one closest to a place on the screen, both from 0 to 1.
    pub fn near(x: f32, y: f32) -> Self {
        let all = [(1.0 - y, Edge::Bottom), (y, Edge::Top), (x, Edge::Left), (1.0 - x, Edge::Right)];
        all.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(Edge::Bottom, |a| a.1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub dark: bool,
    pub accent: usize,
    /// 0, 1 or 2, see `LOOKS`
    pub look: usize,
    /// 0, 1 or 2, see `SIZES`
    pub size: usize,
    pub hide: bool,
    pub h24: bool,
    pub date: bool,
    /// 0, 1 or 2, see `SHOWS`
    pub show: usize,
    /// Remembers what you copy, until Peeko closes
    pub copies: bool,
    /// Which set of apps is on the dock, see `PROFILES`
    pub profile: usize,
    /// Goes to the screen the mouse is on
    pub follow: bool,
    pub edge: Edge,
    /// How far along that edge: 0 is one end, 1 the other
    pub spot: f32,
    pub hotkey: String,
}

pub const SIZES: [u32; 3] = [20, 24, 32];
/// When the dock has the music and pc buttons
pub const SHOWS: [&str; 3] = ["when needed", "everything", "time only"];
pub const LOOKS: [&str; 3] = ["color when open", "always color", "line icons"];
pub const PROFILES: [&str; 3] = ["work", "code", "play"];
/// The shortcuts to choose from. Others can be written into peeko.txt.
pub const HOTKEYS: [&str; 4] = ["alt+space", "ctrl+space", "ctrl+alt+space", "ctrl+shift+space"];
pub const ACCENTS: [&str; 4] = ["blue", "green", "amber", "pink"];

impl Default for Config {
    fn default() -> Self {
        Self { dark: true, accent: 0, look: 0, size: 1, hide: true, h24: false, date: true, show: 0, copies: true, profile: 0, follow: true, edge: Edge::Bottom, spot: 0.5, hotkey: "alt+space".into() }
    }
}

impl Config {
    pub fn icon(&self) -> f32 {
        SIZES[self.size.min(2)] as f32
    }

    /// Lines that make no sense are skipped, so a typing mistake never stops Peeko.
    pub fn read(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim().to_lowercase();
            let on = matches!(v.as_str(), "on" | "yes" | "true" | "1");
            match k.trim().to_lowercase().as_str() {
                "theme" => c.dark = v != "light",
                "accent" => c.accent = ACCENTS.iter().position(|a| *a == v).unwrap_or(0),
                "icons" => c.look = LOOKS.iter().position(|a| *a == v).unwrap_or(0),
                "icon size" => c.size = SIZES.iter().position(|s| v.trim_end_matches("px") == s.to_string()).unwrap_or(1),
                "hide" => c.hide = on,
                "clock" => c.h24 = v.starts_with("24"),
                "date" => c.date = on,
                "dock shows" => c.show = SHOWS.iter().position(|a| *a == v).unwrap_or(0),
                "copy history" => c.copies = on,
                "apps" => c.profile = PROFILES.iter().position(|a| *a == v).unwrap_or(0),
                "follow the mouse" => c.follow = on,
                "place" => c.edge = Edge::ALL.into_iter().find(|e| e.name() == v).unwrap_or(Edge::Bottom),
                "along" => c.spot = v.parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(0.5).clamp(0.0, 1.0),
                "hotkey" => c.hotkey = v,
                _ => {}
            }
        }
        c
    }

    pub fn write(&self) -> String {
        let on = |b| if b { "on" } else { "off" };
        format!(
            "# Peeko settings. Save this file, then restart Peeko.\r\n\
             theme = {}\r\naccent = {}\r\nicons = {}\r\nicon size = {}\r\nhide = {}\r\nclock = {}\r\ndate = {}\r\ndock shows = {}\r\ncopy history = {}\r\napps = {}\r\nfollow the mouse = {}\r\nplace = {}\r\nalong = {:.4}\r\nhotkey = {}\r\n",
            if self.dark { "dark" } else { "light" },
            ACCENTS[self.accent.min(3)],
            LOOKS[self.look.min(2)],
            SIZES[self.size.min(2)],
            on(self.hide),
            if self.h24 { "24 hour" } else { "12 hour" },
            on(self.date),
            SHOWS[self.show.min(2)],
            on(self.copies),
            PROFILES[self.profile.min(2)],
            on(self.follow),
            self.edge.name(),
            self.spot,
            self.hotkey,
        )
    }
}

/// How often things are used, one on a line.
pub fn read_used(text: &str) -> Vec<(String, f32)> {
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, k)| Some((k.to_string(), n.parse::<f32>().ok().filter(|n| n.is_finite())?))).collect()
}

pub fn write_used(used: &[(String, f32)]) -> String {
    used.iter().map(|(k, n)| format!("{n:.3}\t{k}\r\n")).collect()
}

pub fn read_pins(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if !l.is_empty() && !l.starts_with('#') && !out.iter().any(|o| o.eq_ignore_ascii_case(l)) {
            out.push(l.into());
        }
    }
    out
}

pub fn write_pins(pins: &[String]) -> String {
    let mut s = String::from("# Pinned apps, one per line, left to right. An app id, or the full path of a program or shortcut.\r\n");
    for p in pins {
        s.push_str(p);
        s.push_str("\r\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        let c = Config { dark: false, accent: 2, look: 2, size: 2, hide: false, h24: true, date: false, show: 2, copies: false, profile: 1, follow: false, edge: Edge::Right, spot: 0.25, hotkey: "ctrl+alt+p".into() };
        assert_eq!(Config::read(&c.write()), c);
        assert_eq!(Config::read("nonsense\nicon size = 999\naccent = plaid"), Config::default());
        let p = vec!["Chrome".to_string(), "C:\\a b\\c.exe".into()];
        assert_eq!(read_pins(&write_pins(&p)), p);
        let u = vec![("Chrome".to_string(), 1.5), ("/add".to_string(), 0.25)];
        assert_eq!(read_used(&write_used(&u)), u);
        assert_eq!((Edge::near(0.5, 0.9), Edge::near(0.05, 0.6), Edge::near(0.9, 0.5), Edge::near(0.4, 0.1)), (Edge::Bottom, Edge::Left, Edge::Right, Edge::Top));
        assert!(read_used("NaN\tx\nq\n").is_empty());
        assert_eq!(read_pins("a\n\n#x\nA\nb"), ["a", "b"]);
    }
}
