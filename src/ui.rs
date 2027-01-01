//! What Peeko shows and how it answers the mouse and the keyboard.
//! Nothing here touches the computer: every wish comes out as an `Act`, which `win.rs` carries out.
use crate::{
    apps::{self, App, Win},
    calc,
    config::{Config, Edge, ACCENTS, HOTKEYS, LOOKS, PROFILES, SHOWS, SIZES},
    draw::*,
    files::{self, File},
    live::{self, Clip, Day, Music, Pc, Player},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Open(String),
    Front(isize),
    Minimize(isize),
    Close(Vec<isize>),
    Copy(String),
    Web(String),
    Save,
    Startup(bool),
    Music(Player),
    /// Percent
    Volume(u32),
    Bright(u32),
    Wifi(bool),
    Bluetooth(bool),
    /// Into the window from before
    Paste(Clip),
    /// The whole screen
    Shot,
    /// A part of it
    Snip,
    /// Try this shortcut
    Hotkey(String),
    /// The timer is done
    Alarm,
    Folder,
    Lock,
    Quit,
    /// The box opened and wants the keyboard
    Focus,
    /// The box closed. With `true` the window from before gets the keyboard back.
    Unfocus(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Enter,
    Esc,
    Back,
    Del,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Pin(usize),
    Add,
    Prompt,
    Clock,
    /// The small buttons between them
    Music,
    Pc,
    /// In the calendar
    Turn(i32),
    Day(u32),
    Today,
    Timer(u64),
    Stop,
    /// In the player
    Play(Player),
    Bar,
    Row(usize),
    Menu(usize),
    /// The picture of a window, and its x
    View(usize),
    Shut(usize),
    Input,
    Face,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 is sunday
    pub weekday: usize,
    pub hour: u32,
    pub minute: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Slide {
    Volume,
    Bright,
}

#[derive(Clone, Debug, PartialEq)]
enum Do {
    None,
    Act(Act),
    /// Opens or shows this app
    App(String),
    Type(String),
    Go(Page),
    List,
    Show,
    Dark,
    Look,
    More,
    Follow,
    Place,
    Copies,
    Hotkey,
    Profile(usize),
    Timer(u64),
    Stop,
    Set(Slide, u32),
    Wifi(bool),
    Bluetooth(bool),
    Note(String),
    Paste(usize),
    Forget,
    Size,
    Accent,
    Clock24,
    Date,
    Hide,
    Startup,
    Pin(String),
    Copy(String),
}

#[derive(Clone)]
enum Art {
    App(String),
    Line(&'static str),
}

#[derive(Clone)]
struct Row {
    name: String,
    note: String,
    art: Art,
    act: Do,
    /// Percent, for a small bar
    meter: Option<u32>,
}

#[derive(Clone, PartialEq)]
enum Menu {
    App(String),
    /// Small pictures of the app's windows
    Views(String),
    Peeko,
}

/// What the box lists while nothing is typed
#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Windows,
    Settings,
    /// All apps, to put on the dock or take off
    Adding,
    Help,
    Clock,
    Music,
    Pc,
    Clips,
    Notes,
}

/// Where everything is, for this moment.
struct Plan {
    w: f32,
    h: f32,
    /// Where the window starts along its edge of the screen
    along: f32,
    /// What gets paper and an outline: dock and box in one, or two next to each other
    sheets: Vec<Rect4>,
    /// The dock itself
    bar: Rect4,
    /// The line before the prompt
    line: Rect4,
    /// The box: where it starts and how wide it is, where its parts are, and how much of it shows
    px: f32,
    pw: f32,
    list_y: f32,
    input_y: f32,
    shows: (f32, f32),
    hits: Vec<(Rect4, Hit)>,
    menu: Option<Rect4>,
    /// The windows in the menu, when it shows pictures, and where each one is
    views: Vec<(Win, Rect4)>,
    tip: Option<(Rect4, String)>,
}

const EDGE: f32 = 10.0; // space between the dock and the edge of the screen
const GAP: f32 = 6.0; // between the dock and what stands next to it
const ROW: f32 = 34.0;
const INPUT: f32 = 44.0;
const OPEN_W: f32 = 460.0;
const MOST: usize = 12; // rows shown at once
const FONT: f32 = 13.0;
const CLOCK_H: f32 = 260.0; // the calendar
const MUSIC_H: f32 = 156.0; // the player
const COVER: f32 = 120.0;
const SONG_X: f32 = 155.0; // right of the cover
const BAR: (f32, f32) = (203.0, 120.0); // where the small bars in a list start, and their width
const CHIP: f32 = 28.0;
const PLUS: f32 = 22.0; // the + after the icons
const FACE: (f32, f32) = (128.0, 26.0);
const VIEW: (f32, f32) = (184.0, 136.0); // a window in the previews: its name, and the picture below it
const VIEW_TOP: f32 = 28.0; // how high the name is
pub const REST_MS: f32 = 700.0;
/// The mouse has to stay on the face this long, so passing over it does nothing.
const DWELL_MS: f32 = 140.0;
/// And this long on an icon before its windows show. Once they do, the next icon needs less, but enough to pass over it.
const PEEK_MS: (f32, f32) = (400.0, 200.0);
/// The commands you see first. The ones you use move up.
/// Where /coffee goes.
const COFFEE: &str = "https://buymeacoffee.com/ivxnzzz";
const FIRST: [&str; 8] = ["/add", "/timer", "/note", "/clip", "/music", "/pc", "/settings", "/help"];

/// Starts fast and lands softly.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub struct Ui {
    pub cfg: Config,
    pub pins: Vec<String>,
    pub apps: Vec<App>,
    pub wins: Vec<Win>,
    pub front: isize,
    pub now: Now,
    pub startup: bool,
    pub music: Option<Music>,
    pub pc: Pc,
    /// Things you copied, the newest first. They are never saved.
    pub clips: Vec<Clip>,
    pub notes: Vec<String>,
    /// The pins of the app sets that are not shown now. `None` was never used.
    pub others: [Option<Vec<String>>; 3],
    /// What Windows calls the default browser
    pub browser: String,
    /// The shortcut that works now
    pub key: String,
    /// Seconds since 1970, and when the timer ends
    pub secs: u64,
    pub timer: Option<u64>,
    /// The timer went off, and when
    pub up: Option<u64>,
    /// Something is being dragged over the dock
    pub ghost: bool,
    /// How often apps and commands are used, lately counting most
    pub used: Vec<(String, f32)>,
    /// How many screens there are
    pub screens: usize,
    /// The screen without the taskbar, in design pixels
    pub area: (f32, f32),
    /// What the dock is held by while it is dragged, how far from the middle of that, and whether it stood upright
    grip: (Hit, f32, bool),
    /// How high the box may get
    pub room: f32,
    pub scale: f32,
    /// Real pixels, by app id and size. `None` means there is no icon to be had.
    pub icons: HashMap<(String, u32), Option<Pic>>,
    pub calm: bool, // Windows' animations are off

    files: Arc<Vec<File>>,
    found: Vec<usize>,
    all: bool, // every command shows
    dwell: f32,
    /// How long the mouse has been on `hot`. Endless after a click, so nothing opens until it moves on.
    rest: f32,
    open: bool,
    page: Page,
    day: Day,
    text: Vec<char>,
    caret: usize,
    at: usize,
    top: usize,
    msg: String,
    hot: Option<Hit>,
    menu: Option<Menu>,
    inside: bool,
    away: f32,
    /// 0 is in view, 1 is hidden
    down: f32,
    grow: f32,
    lit: HashMap<String, f32>,
    drag: Option<(usize, f32, bool)>,
}

struct Look {
    ink: Rgb,
    dim: Rgb,
    paper: Rgb,
    line: Rgb,
    hover: Rgb,
    accent: Rgb,
}

impl Ui {
    pub fn new(cfg: Config, pins: Vec<String>) -> Self {
        Self {
            cfg,
            pins,
            apps: vec![],
            wins: vec![],
            front: 0,
            now: Now { year: 2000, month: 1, day: 1, ..Default::default() },
            startup: false,
            music: None,
            pc: Pc::default(),
            clips: vec![],
            notes: vec![],
            others: Default::default(),
            browser: String::new(),
            key: String::new(),
            secs: 0,
            timer: None,
            up: None,
            ghost: false,
            used: vec![],
            screens: 1,
            area: (1920.0, 1040.0),
            grip: (Hit::Clock, 0.0, false),
            room: 2000.0,
            all: false,
            dwell: 0.0,
            rest: 0.0,
            files: Default::default(),
            found: vec![],
            scale: 1.0,
            icons: HashMap::new(),
            calm: false,
            open: false,
            page: Page::Windows,
            day: (2000, 1, 1),
            text: vec![],
            caret: 0,
            at: 0,
            top: 0,
            msg: String::new(),
            hot: None,
            menu: None,
            inside: false,
            away: -3500.0, // stays a little longer after the start
            down: 0.0,
            grow: 0.0,
            lit: HashMap::new(),
            drag: None,
        }
    }

    fn look(&self) -> Look {
        let a = self.cfg.accent.min(3);
        if self.cfg.dark {
            let accent = [0x9DB8FF, 0x8FD6A8, 0xF0C27A, 0xF2A6C4][a];
            Look { ink: 0xE8E9EB, dim: 0xA3A8B1, paper: 0x1A1B1E, line: 0x4C5058, hover: 0x33363C, accent }
        } else {
            let accent = [0x2C50BF, 0x1B6E42, 0x8A5300, 0xA92B62][a];
            Look { ink: 0x1C1D20, dim: 0x565B63, paper: 0xFBFBFA, line: 0xB4B8BD, hover: 0xE6E7E5, accent }
        }
    }

    // ---- what is open ----

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The dock is out of view and nothing moves.
    pub fn is_hidden(&self) -> bool {
        self.down >= 1.0
    }

    fn known(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id.eq_ignore_ascii_case(id))
    }

    fn app(&self, id: &str) -> App {
        self.known(id).cloned().unwrap_or_else(|| App { id: id.into(), name: apps::stem(id), target: String::new() })
    }

    /// The windows of one app, the one used last first.
    pub fn windows_of(&self, id: &str) -> Vec<&Win> {
        let a = self.app(id);
        self.wins.iter().filter(|w| apps::owns(&a, w, |i| self.known(i).is_some())).collect()
    }

    fn app_of(&self, w: &Win) -> Option<&App> {
        self.apps.iter().find(|a| apps::owns(a, w, |i| self.known(i).is_some()))
    }

    fn is_pinned(&self, id: &str) -> bool {
        self.pins.iter().any(|p| p.eq_ignore_ascii_case(id))
    }

    fn typed(&self) -> String {
        self.text.iter().collect()
    }

    // ---- the list ----

    fn rows(&self) -> Vec<Row> {
        let q = self.typed();
        let q = q.trim();
        let line = |name: &str, note: String, art, act| Row { name: name.into(), note, art: Art::Line(art), act, meter: None };
        let on = |b: bool| String::from(if b { "on" } else { "off" });
        let c = &self.cfg;
        if q.starts_with('/') {
            let (cmd, arg) = q.split_once(' ').map_or((q, ""), |(a, b)| (a, b.trim()));
            let add = match apps::find(&self.apps, arg, 1, |i| self.weight(i)).first() {
                _ if arg.is_empty() => ("put an app on the dock".into(), Do::Go(Page::Adding)),
                Some(a) => (format!("{} {}", if self.is_pinned(&a.id) { "remove" } else { "add" }, a.name.to_lowercase()), Do::Pin(a.id.clone())),
                None => ("no such app".into(), Do::None),
            };
            let num = arg.trim_end_matches(['%', 'm']).trim().parse::<u32>().ok();
            let set = |name: &str, what: Slide, now: Option<u32>| {
                let art = if what == Slide::Volume { "volume" } else { "sun" };
                let v = num.map(|n| n.min(100));
                let note = match (v, now) {
                    (Some(v), _) => format!("{v}%"),
                    (_, Some(n)) => format!("{n}%"),
                    _ => format!("like {name} 40"),
                };
                let act = v.map_or(Do::Type(format!("{name} ")), |v| Do::Set(what, v));
                Row { meter: v.or(now), ..line(name, note, art, act) }
            };
            let flip = |name: &str, art, now: Option<bool>, act: fn(bool) -> Do| match now {
                Some(b) => line(name, if b { "on, turn off" } else { "off, turn on" }.into(), art, act(!b)),
                None => line(name, "not found on this pc".into(), art, Do::None),
            };
            let timer = match (num, self.timer) {
                (Some(n @ 1..=600), _) => (format!("{n} {}", if n == 1 { "minute" } else { "minutes" }), Do::Timer(n as u64)),
                (_, Some(_)) if arg.is_empty() => (format!("{} left, enter to stop", self.left()), Do::Stop),
                _ => ("minutes, like /timer 20".into(), Do::Type("/timer ".into())),
            };
            let note = if arg.is_empty() { ("like /note buy milk".into(), Do::Go(Page::Notes)) } else { (format!("save \"{arg}\""), Do::Note(arg.into())) };
            let apps = |i: usize| line(&format!("/{}", PROFILES[i]), format!("{}{}", ["work apps", "coding apps", "games and music"][i], if c.profile == i { ", shown now" } else { "" }), "swap", Do::Profile(i));
            let all = [
                line("/add", add.0, "pin", add.1),
                line("/clock", "date, calendar, timer".into(), "calendar", Do::Go(Page::Clock)),
                line("/music", self.music.as_ref().map_or("what is playing".into(), |m| m.title.clone()), "music", Do::Go(Page::Music)),
                line("/pc", "battery, sound, memory, wifi".into(), "cpu", Do::Go(Page::Pc)),
                line("/clip", "things you copied".into(), "clip", Do::Go(Page::Clips)),
                line("/note", note.0, "notes", note.1),
                line("/timer", timer.0, "clock", timer.1),
                apps(0),
                apps(1),
                apps(2),
                set("/vol", Slide::Volume, self.pc.volume.map(|v| v.0)),
                set("/bright", Slide::Bright, self.pc.bright),
                flip("/wifi", "wifi", self.pc.wifi, Do::Wifi),
                flip("/bluetooth", "bluetooth", self.pc.bluetooth, Do::Bluetooth),
                line("/shot", "save a picture of the screen".into(), "capture", Do::Act(Act::Shot)),
                line("/snip", "pick a part of the screen".into(), "capture", Do::Act(Act::Snip)),
                line("/lock", "lock this pc".into(), "lock", Do::Act(Act::Lock)),
                line(if c.dark { "/light" } else { "/dark" }, "switch the theme".into(), "theme", Do::Dark),
                line("/hide", format!("tuck away when idle, {}", on(c.hide)), "hide", Do::Hide),
                line("/settings", "size, color, clock and more".into(), "settings", Do::Go(Page::Settings)),
                line("/help", "how to use peeko".into(), "help", Do::Go(Page::Help)),
                line("/folder", "open peeko's own files".into(), "folder", Do::Act(Act::Folder)),
                line("/coffee", "buy the maker a coffee".into(), "coffee", Do::Act(Act::Open(COFFEE.into()))),
                line("/quit", "close peeko".into(), "quit", Do::Act(Act::Quit)),
            ];
            let cmd = cmd.to_lowercase();
            let cmd = if cmd == "/pin" { "/add" } else { &cmd };
            let mut v: Vec<Row> = all.into_iter().filter(|r| r.name.starts_with(cmd)).collect();
            if cmd == "/" {
                let place = |r: &Row| FIRST.iter().position(|f| *f == r.name).unwrap_or(FIRST.len());
                v.sort_by(|a, b| self.weight(&b.name).total_cmp(&self.weight(&a.name)).then(place(a).cmp(&place(b))));
                if !self.all {
                    let n = v.len();
                    v.truncate(FIRST.len());
                    v.push(line("more", format!("show all {n}"), "folder", Do::More));
                }
            }
            return v;
        }
        if self.page == Page::Adding {
            let row = |a: &App| Row {
                name: a.name.to_lowercase(),
                note: if self.is_pinned(&a.id) { "on the dock, click to remove" } else { "click to add" }.into(),
                art: Art::App(a.id.clone()),
                act: Do::Pin(a.id.clone()),
                meter: None,
            };
            return if q.is_empty() { self.apps.iter().map(row).collect() } else { apps::find(&self.apps, q, 50, |_| 0.0).into_iter().map(row).collect() };
        }
        if self.page == Page::Notes {
            if !q.is_empty() {
                return vec![line("save note", q.into(), "done", Do::Note(q.into()))];
            }
            return self.notes.iter().enumerate().map(|(i, t)| line(&format!("note {}", i + 1), t.clone(), "notes", Do::Copy(t.clone()))).collect();
        }
        if self.page == Page::Clips {
            let low = q.to_lowercase();
            let mut v: Vec<Row> = self
                .clips
                .iter()
                .enumerate()
                .filter(|(_, c)| c.show().to_lowercase().contains(&low))
                .map(|(i, c)| line(c.kind(), c.show(), ["clip", "web", "photos"][["text", "link", "picture"].iter().position(|k| *k == c.kind()).unwrap_or(0)], Do::Paste(i)))
                .collect();
            if q.is_empty() && !v.is_empty() {
                v.push(line("forget all", String::new(), "quit", Do::Forget));
            }
            return v;
        }
        if !q.is_empty() {
            // A date like 2027-01-15 is a sum too, so what has that name still shows below the answer.
            let sum = calc::sum(q).map(|v| {
                let s = calc::show(v);
                line(&format!("= {s}"), "enter to copy".into(), "calc", Do::Copy(s))
            });
            let apps = apps::find(&self.apps, q, if self.found.is_empty() { 7 } else { 5 }, |i| self.weight(i))
                .into_iter()
                .map(|a| {
                    let n = self.windows_of(&a.id).len();
                    let note = match (n, self.is_pinned(&a.id)) {
                        (0, true) => "on the dock",
                        (0, false) => "app",
                        _ => "open",
                    };
                    Row { name: a.name.to_lowercase(), note: note.into(), art: Art::App(a.id.clone()), act: Do::App(a.id.clone()), meter: None }
                });
            let mut out: Vec<Row> = sum.into_iter().chain(apps).collect();
            for f in self.found.iter().filter_map(|i| self.files.get(*i)) {
                out.push(line(f.name(), f.folder().into(), "", Do::Act(Act::Open(f.path.clone()))));
            }
            out.push(line("search web", q.into(), "web", Do::Act(Act::Web(q.into()))));
            return out;
        }
        if self.page == Page::Help {
            return vec![
                line("open anything", "type its name, press enter".into(), "", Do::None),
                line("add an app", "click + or drop it on the dock".into(), "pin", Do::Go(Page::Adding)),
                line("remove or move", "right-click it, or drag it".into(), "swap", Do::None),
                line("move the dock", "drag it by the clock".into(), "hide", Do::None),
                line("date and timer", "click the clock".into(), "calendar", Do::Go(Page::Clock)),
                line("music and pc", "/music or /pc".into(), "music", Do::Go(Page::Music)),
                line("things you copied", "/clip".into(), "clip", Do::Go(Page::Clips)),
                line("write a note", "/note buy milk".into(), "notes", Do::Go(Page::Notes)),
                line("change the apps", "/work, /code or /play".into(), "folder", Do::None),
                line("do a sum", "type it, like 1250*12".into(), "calc", Do::Type("1250*12".into())),
                line("change the look", "/settings".into(), "settings", Do::Go(Page::Settings)),
                line("everything else", "type / to see it all".into(), "done", Do::Type("/".into())),
                line("like peeko?", "/coffee buys me one".into(), "coffee", Do::Act(Act::Open(COFFEE.into()))),
            ];
        }
        if self.page == Page::Settings {
            let mut v = vec![
                line("icons", LOOKS[c.look.min(2)].into(), "photos", Do::Look),
                line("icon size", format!("{}px", SIZES[c.size.min(2)]), "swap", Do::Size),
                line("accent", ACCENTS[c.accent.min(3)].into(), "sun", Do::Accent),
                line("theme", if c.dark { "dark" } else { "light" }.into(), "theme", Do::Dark),
                line("clock", if c.h24 { "24 hour" } else { "12 hour" }.into(), "clock", Do::Clock24),
                line("date", on(c.date), "calendar", Do::Date),
                line("dock shows", SHOWS[c.show.min(2)].into(), "pin", Do::Show),
                line("hide when idle", on(c.hide), "hide", Do::Hide),
                line("place", c.edge.name().into(), "swap", Do::Place),
                line("screen", if c.follow { "follows the mouse" } else { "main only" }.into(), "capture", Do::Follow),
                line("copy history", on(c.copies), "clip", Do::Copies),
                line("start with pc", on(self.startup), "start", Do::Startup),
                line("shortcut", self.key.replace('+', " + "), "editor", Do::Hotkey),
                line("done", String::new(), "done", Do::List),
            ];
            // With one screen there is nothing to choose.
            v.retain(|r| self.screens > 1 || r.act != Do::Follow);
            return v;
        }
        if self.page == Page::Pc {
            return self.pc_rows();
        }
        if matches!(self.page, Page::Clock | Page::Music) {
            return vec![];
        }
        let song = self.music.iter().filter(|m| m.playing).map(|m| line(&m.title.to_lowercase(), format!("playing, {}", m.artist.to_lowercase()).trim_end_matches(", ").into(), "music", Do::Go(Page::Music)));
        let wins = self.wins.iter().map(|w| {
            let (id, name) = self.app_of(w).map_or_else(|| (w.exe.clone(), apps::stem(&w.exe)), |a| (a.id.clone(), a.name.clone()));
            Row { name: name.to_lowercase(), note: w.title.clone(), art: Art::App(id), act: Do::Act(Act::Front(w.hwnd)), meter: None }
        });
        let timer = self.timer.iter().map(|_| line(&format!("timer {}", self.left()), "enter to stop".into(), "clock", Do::Stop));
        song.chain(timer).chain(wins).collect()
    }

    fn pc_rows(&self) -> Vec<Row> {
        let p = &self.pc;
        let row = |name: &str, note: String, art, meter| Row { name: name.into(), note, art: Art::Line(art), act: Do::None, meter };
        let gb = |mb: u64| format!("{}.{}", mb / 1024, mb % 1024 * 10 / 1024);
        let on = |b: bool| String::from(if b { "on" } else { "off" });
        let mut v = vec![];
        if let Some((n, charging, left)) = p.battery {
            let more = match (charging, left) {
                (true, _) => ", charging".into(),
                (_, Some(m)) if m >= 60 => format!(", {} h left", (m + 30) / 60),
                (_, Some(m)) => format!(", {m} m left"),
                _ => String::new(),
            };
            v.push(row("battery", format!("{n}%{more}"), "battery", Some(n)));
        }
        if let Some((n, muted)) = p.volume {
            v.push(row("volume", if muted { "muted".into() } else { format!("{n}%") }, "volume", Some(n)));
        }
        if let Some(n) = p.bright {
            v.push(row("brightness", format!("{n}%"), "sun", Some(n)));
        }
        v.push(row("processor", p.cpu.map_or("...".into(), |n| format!("{n}%")), "cpu", Some(p.cpu.unwrap_or(0))));
        if let Some((used, all)) = p.memory {
            v.push(row("memory", format!("{} of {} gb", gb(used), (all + 512) / 1024), "memory", Some(live::percent(used, all))));
        }
        if let Some((free, all)) = p.disk {
            v.push(row("disk", format!("{free} gb free"), "disk", Some(live::percent(all.saturating_sub(free), all))));
        }
        let name = |wifi| p.net.iter().find(|n| n.1 == wifi).map(|n| n.0.clone());
        if let Some(b) = p.wifi {
            let note = if b { name(true).unwrap_or("on, not connected".into()) } else { "off".into() };
            v.push(Row { act: Do::Wifi(!b), ..row("wifi", note, "wifi", None) });
        }
        if p.wifi.is_none() || name(false).is_some() {
            let none = if p.memory.is_none() { "..." } else { "not connected" };
            v.push(row("internet", name(false).or(name(true)).unwrap_or(none.into()), "web", None));
        }
        if let Some(b) = p.bluetooth {
            v.push(Row { act: Do::Bluetooth(!b), ..row("bluetooth", on(b), "bluetooth", None) });
        }
        v
    }

    fn most(&self) -> usize {
        // Everything but the list takes about 140
        (((self.room - 140.0) / ROW) as usize).clamp(4, MOST)
    }

    /// The box shows this page and nothing is typed over it.
    fn on(&self, page: Page) -> bool {
        self.open && self.page == page && self.text.is_empty()
    }

    fn today(&self) -> Day {
        (self.now.year, self.now.month, self.now.day)
    }

    /// What `win.rs` has to look after now: the player, the pc page, the button for each.
    pub fn watching(&self) -> (bool, bool, bool, bool) {
        let seen = !self.is_hidden();
        (self.on(Page::Music), self.on(Page::Pc) || self.open && self.text.first() == Some(&'/'), seen && self.cfg.show != 2, seen && self.cfg.show == 1)
    }

    /// The volume or the brightness moves by this much, or to a place.
    fn slide(&mut self, what: Slide, f: impl Fn(u32) -> i32) -> Vec<Act> {
        let to = |v: u32| f(v).clamp(0, 100) as u32;
        match what {
            Slide::Volume => {
                let Some(v) = &mut self.pc.volume else { return vec![] };
                *v = (to(v.0), false);
                vec![Act::Volume(v.0)]
            }
            Slide::Bright => {
                let Some(v) = &mut self.pc.bright else { return vec![] };
                *v = to(*v);
                vec![Act::Bright(*v)]
            }
        }
    }

    fn slider(&self, row: usize) -> Option<Slide> {
        if !self.on(Page::Pc) {
            return None;
        }
        match self.rows().get(row)?.name.as_str() {
            "volume" => Some(Slide::Volume),
            "brightness" => Some(Slide::Bright),
            _ => None,
        }
    }

    // ---- the timer ----

    fn left(&self) -> String {
        live::mmss(self.timer.unwrap_or(0).saturating_sub(self.secs) as u32)
    }

    /// The clock went on to this second.
    pub fn pass(&mut self, secs: u64) -> Vec<Act> {
        self.secs = secs;
        if self.timer.is_some_and(|t| t <= secs) {
            self.timer = None;
            self.up = Some(secs);
        }
        // Three times, then it only stays on the dock.
        match self.up {
            Some(t) if (secs - t.min(secs)) < 12 && (secs - t.min(secs)) % 4 == 0 => vec![Act::Alarm],
            _ => vec![],
        }
    }

    // ---- what is used most ----

    fn weight(&self, key: &str) -> f32 {
        let key = if key == "/dark" { "/light" } else { key };
        self.used.iter().find(|u| u.0.eq_ignore_ascii_case(key)).map_or(0.0, |u| u.1)
    }

    /// Counts it. Everything else fades a little, so old habits make room.
    fn uses(&mut self, key: &str) {
        let key = if key == "/dark" { "/light" } else { key };
        self.used.iter_mut().for_each(|u| u.1 *= 0.95);
        match self.used.iter_mut().find(|u| u.0.eq_ignore_ascii_case(key)) {
            Some(u) => u.1 += 1.0,
            None => self.used.push((key.into(), 1.0)),
        }
        self.used.retain(|u| u.1 > 0.05);
    }

    /// The very first start.
    pub fn welcome(&mut self) -> Vec<Act> {
        let a = self.show_page(Page::Help);
        self.msg = "welcome".into();
        a
    }

    // ---- copies, files, app sets ----

    pub fn copied(&mut self, c: Clip) {
        if !self.cfg.copies || c.pic.is_none() && c.text.trim().is_empty() {
            return;
        }
        self.clips.retain(|o| *o != c);
        self.clips.insert(0, c);
        self.clips.truncate(20);
        // Pictures are large, so only a few stay.
        let mut n = 0;
        self.clips.retain(|c| {
            n += c.pic.is_some() as u32;
            c.pic.is_none() || n <= 3
        });
    }

    pub fn set_files(&mut self, f: Arc<Vec<File>>) {
        self.files = f;
        self.look_files();
    }

    fn look_files(&mut self) {
        let q = self.typed();
        let search = !q.starts_with('/') && !matches!(self.page, Page::Adding | Page::Notes | Page::Clips);
        self.found = if search { files::find(&self.files, &q, 4) } else { vec![] };
    }

    /// The apps a set starts with, as far as they are here.
    pub fn starters(&self, set: usize) -> Vec<String> {
        let b = self.browser.to_lowercase();
        let names: &[(&str, &[&str])] = &[
            ("chrome", &["Google Chrome"]),
            ("firefox", &["Firefox", "Mozilla Firefox"]),
            ("brave", &["Brave"]),
            ("opera", &["Opera Browser", "Opera GX Browser", "Opera"]),
            ("vivaldi", &["Vivaldi"]),
        ];
        let web = names.iter().find(|n| b.contains(n.0)).map_or(&["MSEdge", "Microsoft Edge"][..], |n| n.1);
        let files: &[&str] = &["Microsoft.Windows.Explorer", "File Explorer"];
        let code: &[&str] = &["Microsoft.VisualStudioCode", "Visual Studio Code"];
        let term: &[&str] = &["Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", "Windows Terminal"];
        let settings: &[&str] = &["windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings"];
        let want: Vec<&[&str]> = match set {
            0 => vec![files, web, code, term, settings],
            1 => vec![files, code, term, web, &["GitHub Desktop"], &["Cursor"]],
            _ => vec![&["Steam"], &["Spotify"], &["Discord"], &["Epic Games Launcher"], &["Xbox"], web],
        };
        want.into_iter().filter_map(|w| w.iter().find_map(|n| self.apps.iter().find(|a| a.id.eq_ignore_ascii_case(n) || a.name.eq_ignore_ascii_case(n)))).map(|a| a.id.clone()).collect()
    }

    fn switch_set(&mut self, to: usize) {
        let from = self.cfg.profile.min(2);
        if from != to {
            self.others[from] = Some(std::mem::take(&mut self.pins));
            self.pins = self.others[to].take().unwrap_or_else(|| self.starters(to));
            self.cfg.profile = to;
        }
    }

    /// Takes a note or a copy off its list.
    fn forget(&mut self, row: usize) -> Vec<Act> {
        match self.rows().get(row).map(|r| r.act.clone()) {
            Some(Do::Paste(i)) if self.page == Page::Clips => {
                self.clips.remove(i);
                self.msg = "removed".into();
            }
            Some(Do::Copy(_)) if self.on(Page::Notes) => {
                self.notes.remove(row);
                self.msg = "note removed".into();
                self.at = self.at.min(self.notes.len().saturating_sub(1));
                return vec![Act::Save];
            }
            _ => return vec![],
        }
        self.at = self.at.min(self.rows().len().saturating_sub(1));
        vec![]
    }

    // ---- icons ----

    fn px(&self, size: f32) -> u32 {
        (size * self.scale).round() as u32
    }

    /// Icons that are in view but not here yet, by size.
    pub fn missing(&self) -> Vec<(String, u32)> {
        if self.cfg.look == 2 {
            return vec![];
        }
        let mut want: Vec<(String, u32)> = self.pins.iter().map(|p| (p.clone(), self.px(self.cfg.icon()))).collect();
        if self.open {
            for r in self.rows().into_iter().skip(self.top).take(self.most()) {
                if let Art::App(id) = r.art {
                    want.push((id, self.px(20.0)));
                }
            }
        }
        let mut seen = HashSet::new();
        want.retain(|k| !k.0.is_empty() && !self.icons.contains_key(k) && seen.insert(k.clone()));
        want
    }

    // ---- places ----

    /// What stands on the dock: the time, or the timer while it runs.
    fn dock_text(&self) -> (String, String) {
        let (date, time) = self.clock_text();
        if self.up.is_some() {
            (date, "time's up".into())
        } else if self.timer.is_some() {
            (date, self.left())
        } else {
            (date, time)
        }
    }

    fn clock_text(&self) -> (String, String) {
        let n = &self.now;
        let day = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"][n.weekday % 7];
        let h = if self.cfg.h24 { format!("{:02}", n.hour) } else { ((n.hour + 11) % 12 + 1).to_string() };
        (if self.cfg.date { format!("{day} {}", n.day) } else { String::new() }, format!("{h}:{:02}", n.minute))
    }

    fn menu_items(&self) -> Vec<(String, Act, bool)> {
        match &self.menu {
            None | Some(Menu::Views(_)) => vec![],
            Some(Menu::Peeko) => ["calendar", "music", "pc status", "add apps", "settings", "help"].map(|n| (n.into(), Act::Focus, false)).into_iter().chain([("quit peeko".into(), Act::Quit, false)]).collect(),
            Some(Menu::App(id)) => {
                let w = self.windows_of(id);
                let mut v: Vec<_> = w.iter().take(8).map(|w| (w.title.clone(), Act::Front(w.hwnd), true)).collect();
                v.push((if w.is_empty() { "open" } else { "new window" }.into(), Act::Open(id.clone()), false));
                v.push(("remove from dock".into(), Act::Save, false));
                if !w.is_empty() {
                    v.push((if w.len() > 1 { "close all" } else { "close" }.into(), Act::Close(w.iter().map(|w| w.hwnd).collect()), false));
                }
                v
            }
        }
    }

    /// The middle of what the mouse is on, and its name.
    /// The name of what the mouse is on.
    fn tip(&self) -> Option<String> {
        if self.menu.is_some() || self.open || self.ghost || self.drag.is_some_and(|d| d.2) {
            return None;
        }
        match self.hot? {
            Hit::Add if !self.pins.is_empty() || self.side() => Some("add apps".into()),
            Hit::Pin(i) => {
                let id = self.pins.get(i)?;
                let n = self.windows_of(id).len();
                let name = self.app(id).name.to_lowercase();
                Some(if n > 1 { format!("{name}, {n} windows") } else { name })
            }
            Hit::Music => Some(self.music.as_ref()?.title.to_lowercase()),
            Hit::Pc => Some("pc status".into()),
            _ => None,
        }
    }

    /// The dock stands upright.
    fn side(&self) -> bool {
        matches!(self.cfg.edge, Edge::Left | Edge::Right)
    }

    /// How long the music button and the pc button are, 0 when they are not there.
    fn chips(&self) -> (f32, f32) {
        let on = |m: &Music| self.cfg.show == 1 || self.cfg.show == 0 && m.playing;
        let text = text_width(&self.pc_text(), FONT);
        let pc = match (self.cfg.show == 1, self.side()) {
            (false, _) => 0.0,
            (_, true) => 56.0 + if text > 0.0 { 20.0 } else { 0.0 },
            _ => 60.0 + if text > 0.0 { text + 6.0 } else { 0.0 },
        };
        (if self.music.as_ref().is_some_and(on) { CHIP } else { 0.0 }, pc)
    }

    fn pc_text(&self) -> String {
        self.pc.battery.map_or(String::new(), |b| format!("{}%", b.0))
    }

    /// Where the + is along the dock. With an empty one it has a label.
    fn plus(&self) -> (f32, f32) {
        let x = 5.0 + (self.cfg.icon() + 16.0) * (self.pins.len() + self.ghost as usize) as f32;
        (x, if self.pins.is_empty() && !self.side() { PLUS + 6.0 + text_width("add apps", FONT) } else { PLUS })
    }

    /// How high the part above the input is.
    fn page_h(&self, rows: usize) -> f32 {
        if self.on(Page::Clock) {
            CLOCK_H
        } else if self.on(Page::Music) && self.music.is_some() {
            MUSIC_H
        } else {
            16.0 + ROW * rows.clamp(1, self.most()) as f32
        }
    }

    /// How many previews there are, how many next to each other, and how large that is. As many as the screen has room for.
    fn views_size(&self) -> Option<(usize, usize, (f32, f32))> {
        let Some(Menu::Views(id)) = &self.menu else { return None };
        let side = self.side();
        let dock = self.cfg.icon() + 26.0 + GAP;
        let fits = |room: f32, one: f32| (((room - 2.0 * EDGE - 8.0) / one) as usize).max(1);
        let across = fits(self.area.0 - if side { dock } else { 0.0 }, VIEW.0).min(6);
        let down = fits(self.area.1 - if side { 0.0 } else { dock }, VIEW.1);
        let n = self.windows_of(id).len().min(across * down);
        if n == 0 {
            return None;
        }
        let cols = if side { n.div_ceil(down) } else { n.min(across) };
        Some((n, cols, (cols as f32 * VIEW.0 + 8.0, n.div_ceil(cols) as f32 * VIEW.1 + 8.0)))
    }

    fn view_picture(card: Rect4) -> Rect4 {
        Rect4::new(card.x + 6.0, card.y + VIEW_TOP, card.w - 12.0, card.h - VIEW_TOP - 6.0)
    }

    /// The windows whose picture shows now, and where, in design pixels. `win.rs` lets Windows draw them.
    pub fn views(&self) -> Vec<(isize, Rect4)> {
        if !matches!(self.menu, Some(Menu::Views(_))) || self.down > 0.0 {
            return vec![];
        }
        self.plan().views.into_iter().map(|(w, r)| (w.hwnd, Self::view_picture(r))).collect()
    }

    fn plan(&self) -> Plan {
        let edge = self.cfg.edge;
        let side = self.side();
        let cell = self.cfg.icon() + 16.0;
        let thick = cell + 10.0;
        // ---- along the dock: icons, +, line, prompt, buttons, clock ----
        let (date, time) = self.dock_text();
        let chips = self.chips();
        let plus = self.plus();
        let clock = if side {
            if date.is_empty() { 26.0 } else { 44.0 }
        } else {
            text_width(&time, FONT) + if date.is_empty() { 0.0 } else { text_width(&date, FONT) + 10.0 } + 19.0
        };
        // From the line to the end
        let tail = 35.0 + chips.0 + chips.1 + clock;
        let shut = (plus.0 + plus.1 + 8.0 + tail).ceil();
        // Where the dock itself starts along the edge of the screen. Nothing below may move it.
        let long = if side { self.area.1 } else { self.area.0 };
        let start = (EDGE + self.cfg.spot * (long - 2.0 * EDGE - shut)).max(0.0).round();
        if self.is_hidden() {
            let (w, h) = if side { (FACE.1, FACE.0) } else { FACE };
            let r = Rect4::default();
            let hits = vec![(Rect4::new(0.0, 0.0, w, h), Hit::Face)];
            let along = (start + shut / 2.0 - FACE.0 / 2.0).min(long - FACE.0).max(0.0).round();
            return Plan { w, h, along, sheets: vec![], bar: r, line: r, px: 0.0, pw: 0.0, list_y: 0.0, input_y: 0.0, shows: (0.0, 0.0), hits, menu: None, views: vec![], tip: None };
        }


        // ---- how large everything is ----
        let rows = if self.open { self.rows() } else { vec![] };
        let list_h = self.page_h(rows.len());
        let full = list_h + INPUT + 2.0;
        let grown = if self.open { (full * ease(self.grow)).round() } else { 0.0 };
        let items = self.menu_items();
        let views = self.views_size();
        let (menu_w, menu_h) = match views {
            Some(v) => v.2,
            None if items.is_empty() => (210.0, 0.0),
            None => (210.0, items.len() as f32 * 30.0 + 14.0),
        };
        let tip = self.tip();
        let hide = 1.0 - ease(1.0 - self.down);

        let (w, h, along, bar, sheets, px, pw, list_y, input_y, shows, over);
        if side {
            let tip_w = tip.as_ref().map_or(0.0, |t| (text_width(t, FONT) + 18.0).ceil().min(320.0));
            let next = if self.open { OPEN_W } else if menu_h > 0.0 { menu_w } else { tip_w };
            let gap = if next > 0.0 { GAP } else { 0.0 };
            w = EDGE + thick + gap + next;
            h = shut.max(if self.open { full } else { menu_h }).ceil();
            // Around the middle of the dock, as far as the screen allows
            along = (start + ((shut - h) / 2.0).round()).min((long - EDGE - h).round()).max(0.0).min(start);
            let slide = ((thick + EDGE) * hide).round();
            let left = edge == Edge::Left;
            bar = Rect4::new(if left { EDGE - slide } else { next + gap + slide }, start - along, thick, shut);
            px = if left { EDGE + thick + GAP } else { 0.0 };
            pw = OPEN_W;
            let y = ((h - full) / 2.0).floor();
            list_y = y + 1.0;
            input_y = list_y + list_h;
            let from = y + ((full - grown) / 2.0).floor();
            shows = (from + 1.0, from + grown - 1.0);
            over = (px, next);
            sheets = if self.open && grown > 2.0 { vec![bar, Rect4::new(px, from, pw, grown)] } else { vec![bar] };
        } else {
            w = if self.open { shut.max(OPEN_W) } else if views.is_some() { shut.max(menu_w) } else { shut };
            along = (start + ((shut - w) / 2.0).round()).min((long - EDGE - w).round()).max(if w > shut { EDGE } else { 0.0 });
            let next = if menu_h > 0.0 { menu_h + GAP } else if tip.is_some() { 26.0 + GAP } else { 0.0 };
            h = next + thick + grown + EDGE;
            let slide = ((thick + grown + EDGE) * hide).round();
            (px, pw) = (0.0, w);
            // The box makes the dock wider, previews only need the room above it.
            let (fx, fw) = if views.is_some() { (start - along, shut) } else { (0.0, w) };
            let frame;
            if edge == Edge::Top {
                frame = Rect4::new(fx, EDGE - slide, fw, thick + grown);
                bar = Rect4::new(fx, frame.y, fw, thick);
                // The typing row stays next to the dock, and the list is below it.
                input_y = frame.y + thick;
                list_y = input_y + INPUT + 1.0;
                shows = (input_y, frame.y + frame.h - 1.0);
                over = (EDGE + frame.h + GAP, 0.0);
            } else {
                frame = Rect4::new(fx, next + slide, fw, thick + grown);
                bar = Rect4::new(fx, frame.y + grown, fw, thick);
                list_y = frame.y + 1.0;
                input_y = list_y + list_h;
                shows = (list_y, bar.y);
                over = (0.0, 0.0);
            }
            sheets = vec![frame];
        }

        // ---- what the mouse can touch ----
        // From a place along the dock and a length to a part of the screen
        let part = |at: f32, len: f32, inset: f32| {
            if side { Rect4::new(bar.x + inset, bar.y + at, thick - 2.0 * inset, len) } else { Rect4::new(bar.x + at, bar.y + inset, len, thick - 2.0 * inset) }
        };
        let mut hits = vec![];
        for i in 0..self.pins.len() {
            hits.push((part(5.0 + cell * i as f32, cell, 5.0), Hit::Pin(i)));
        }
        hits.push((part(plus.0, plus.1, 5.0), Hit::Add));
        let end = (if side { bar.h } else { bar.w }) - tail;
        let line = part(end, 0.0, 10.0);
        hits.push((part(end + 4.0, 31.0, 0.0), Hit::Prompt));
        let mut at = end + 35.0;
        for (len, hit) in [(chips.0, Hit::Music), (chips.1, Hit::Pc)] {
            if len > 0.0 {
                hits.push((part(at, len, 0.0), hit));
                at += len;
            }
        }
        hits.push((part(at, clock, 0.0), Hit::Clock));

        // ---- the menu and the name, next to what they belong to ----
        let beside = |hit: Option<Hit>, size: (f32, f32)| {
            let r = hits.iter().find(|h| Some(h.1) == hit).map_or(bar, |h| h.0);
            if side {
                let y = if size.1 > 26.0 { r.y } else { (r.y + (r.h - size.1) / 2.0).round() };
                Rect4::new(if edge == Edge::Left { over.0 } else { over.1 - size.0 }, y.min(h - size.1).max(0.0), size.0, size.1)
            } else {
                let x = if size.1 > 26.0 && views.is_none() { r.x } else { (r.x + (r.w - size.0) / 2.0).round() };
                Rect4::new(x.min(w - size.0).max(0.0), over.0, size.0, size.1)
            }
        };
        let tip = tip.map(|t| {
            let t = fit(&t, FONT, if side { 302.0 } else { w - 18.0 });
            let tw = (text_width(&t, FONT) + 18.0).ceil();
            (beside(self.hot, (tw, 26.0)), t)
        });
        let menu = (menu_h > 0.0).then(|| {
            let hit = match &self.menu {
                Some(Menu::App(id) | Menu::Views(id)) => self.pins.iter().position(|p| p == id).map(Hit::Pin),
                _ => Some(Hit::Clock),
            };
            beside(hit, (if side { menu_w } else { menu_w.min(w) }, menu_h))
        });
        let mut cards = vec![];
        if let (Some(m), Some((n, cols, _)), Some(Menu::Views(id))) = (menu, views, &self.menu) {
            for (i, win) in self.windows_of(id).into_iter().take(n).enumerate() {
                let r = Rect4::new(m.x + 4.0 + VIEW.0 * (i % cols) as f32, m.y + 4.0 + VIEW.1 * (i / cols) as f32, VIEW.0, VIEW.1);
                hits.push((Rect4::new(r.x, r.y + VIEW_TOP, r.w, r.h - VIEW_TOP), Hit::View(i)));
                hits.push((Rect4::new(r.x, r.y, r.w - VIEW_TOP, VIEW_TOP), Hit::View(i)));
                hits.push((Rect4::new(r.x + r.w - VIEW_TOP, r.y, VIEW_TOP, VIEW_TOP), Hit::Shut(i)));
                cards.push((win.clone(), r));
            }
        }
        if let Some(m) = menu {
            for i in 0..items.len() {
                hits.push((Rect4::new(m.x, m.y + 7.0 + 30.0 * i as f32, m.w, 30.0), Hit::Menu(i)));
            }
        }

        // ---- inside the box ----
        if self.open && self.grow >= 1.0 {
            let mut inside = vec![];
            if self.on(Page::Clock) {
                let x = pw - 227.0;
                inside.push((Rect4::new(x, list_y + 18.0, 30.0, 30.0), Hit::Turn(-1)));
                inside.push((Rect4::new(x + 180.0, list_y + 18.0, 30.0, 30.0), Hit::Turn(1)));
                for d in 1..=live::days_in(self.day.0, self.day.1) {
                    inside.push((self.day_at(x, list_y, d), Hit::Day(d)));
                }
                if self.day != self.today() {
                    inside.push((Rect4::new(17.0, list_y + 142.0, 66.0, 30.0), Hit::Today));
                }
                for (r, _, h) in self.timer_buttons(list_y) {
                    inside.push((r, h));
                }
            }
            if self.on(Page::Music) {
                if let Some(m) = &self.music {
                    for (i, a) in [Player::Back, Player::Toggle, Player::Next].into_iter().enumerate() {
                        inside.push((Rect4::new(SONG_X - 8.0 + 38.0 * i as f32, list_y + 105.0, 34.0, 30.0), Hit::Play(a)));
                    }
                    if m.seek && m.len > 0 {
                        inside.push((Rect4::new(SONG_X, list_y + 68.0, pw - 17.0 - SONG_X, 20.0), Hit::Bar));
                    }
                }
            }
            for i in 0..rows.len().min(self.most()) {
                inside.push((Rect4::new(1.0, list_y + 8.0 + ROW * i as f32, pw - 2.0, ROW), Hit::Row(self.top + i)));
            }
            inside.push((Rect4::new(0.0, input_y, pw, INPUT), Hit::Input));
            hits.extend(inside.into_iter().map(|(r, h)| (Rect4::new(r.x + px, r.y, r.w, r.h), h)));
        }
        Plan { w, h, along, sheets, bar, line, px, pw, list_y, input_y, shows, hits, menu, views: cards, tip }
    }

    fn timer_buttons(&self, top: f32) -> Vec<(Rect4, &'static str, Hit)> {
        let all: &[(&str, Hit)] = if self.timer.is_some() { &[("stop", Hit::Stop)] } else { &[("5m", Hit::Timer(5)), ("20m", Hit::Timer(20)), ("60m", Hit::Timer(60))] };
        let mut x = 17.0;
        all.iter()
            .map(|(t, h)| {
                let r = Rect4::new(x, top + CLOCK_H - 46.0, text_width(t, FONT) + 20.0, 30.0);
                x += r.w + 6.0;
                (r, *t, *h)
            })
            .collect()
    }

    fn day_at(&self, x: f32, top: f32, d: u32) -> Rect4 {
        let i = live::weekday((self.day.0, self.day.1, 1)) as u32 + d - 1;
        Rect4::new(x + 30.0 * (i % 7) as f32, top + 76.0 + 28.0 * (i / 7) as f32, 30.0, 28.0)
    }

    /// Where the window starts along its edge, from the left or the top, in design pixels.
    pub fn along_edge(&self) -> f32 {
        self.plan().along
    }

    /// The size of the window in design pixels.
    pub fn size(&self) -> (f32, f32) {
        let p = self.plan();
        (p.w, p.h)
    }

    // ---- drawing ----

    pub fn draw(&self) -> Option<Canvas> {
        let p = self.plan();
        let k = self.look();
        let mut c = Canvas::new(p.w, p.h, self.scale)?;
        if self.is_hidden() {
            // Almost nothing, but enough for the mouse to notice.
            c.fill(Rect4::new(0.0, 0.0, p.w, p.h), 0.0, 0, 0.005);
            self.face(&mut c, 0.0, 0.0, &k);
            return Some(c);
        }
        let edge = self.cfg.edge;
        if self.cfg.hide && self.inside && !self.open {
            // The mouse does not fall through between the dock and the edge.
            let b = p.bar;
            let r = match edge {
                Edge::Bottom => Rect4::new(b.x, p.h - EDGE, b.w, EDGE),
                Edge::Top => Rect4::new(b.x, 0.0, b.w, EDGE),
                Edge::Left => Rect4::new(0.0, b.y, EDGE, b.h),
                Edge::Right => Rect4::new(p.w - EDGE, b.y, EDGE, b.h),
            };
            c.fill(r, 0.0, 0, 0.005);
        }
        if self.down > 0.0 {
            let t = FACE.1 * (1.0 - ease(1.0 - self.down));
            let (bx, by) = (p.bar.x + (p.bar.w - FACE.0) / 2.0, p.bar.y + (p.bar.h - FACE.0) / 2.0);
            let (x, y) = match edge {
                Edge::Bottom => (bx, p.h - t),
                Edge::Top => (bx, t - FACE.1),
                Edge::Left => (t - FACE.1, by),
                Edge::Right => (p.w - t, by),
            };
            self.face(&mut c, x, y, &k);
        }
        p.sheets.iter().for_each(|r| c.fill(*r, 8.0, k.paper, 1.0));
        if self.open {
            // The box grows, so its contents wait behind the edge.
            c.clip(Some(p.shows));
            c.ox = p.px;
            self.draw_box(&mut c, &p, &k);
            c.ox = 0.0;
            c.clip(None);
        }
        self.draw_dock(&mut c, &p, &k);
        p.sheets.iter().for_each(|r| c.outline(*r, 8.0, k.line, 1.0));
        if let Some(m) = p.menu {
            c.fill(m, 8.0, k.paper, 1.0);
            let items = self.menu_items();
            for (i, (name, _, window)) in items.iter().enumerate() {
                let y = m.y + 7.0 + 30.0 * i as f32;
                if self.hot == Some(Hit::Menu(i)) {
                    c.fill(Rect4::new(m.x + 4.0, y, m.w - 8.0, 30.0), 5.0, k.hover, 1.0);
                }
                if i > 0 && items[i - 1].2 && !window {
                    c.rule(m.x, y, m.w, 0.0, k.line);
                }
                c.text(&fit(name, FONT, m.w - 24.0), m.x + 12.0, y + 15.0, FONT, if *window { k.ink } else { k.dim });
            }
            self.draw_views(&mut c, &p, &k);
            c.outline(m, 8.0, k.line, 1.0);
        } else if let Some((r, name)) = &p.tip {
            c.fill(*r, 6.0, k.paper, 1.0);
            c.outline(*r, 6.0, k.line, 1.0);
            c.text(name, r.x + 9.0, r.y + 13.0, FONT, k.ink);
        }
        Some(c)
    }

    /// The pictures themselves come from Windows and lie on top. Until then, and when there is none, the icon shows.
    fn draw_views(&self, c: &mut Canvas, p: &Plan, k: &Look) {
        let Some(Menu::Views(id)) = &self.menu else { return };
        let icon = self.cfg.icon();
        for (i, (win, r)) in p.views.iter().enumerate() {
            let shut = self.hot == Some(Hit::Shut(i));
            if shut || self.hot == Some(Hit::View(i)) {
                c.fill(*r, 6.0, k.hover, 1.0);
            }
            let mid = r.y + VIEW_TOP / 2.0;
            c.text(&fit(&win.title, FONT, r.w - 8.0 - VIEW_TOP), r.x + 8.0, mid, FONT, if win.hwnd == self.front { k.accent } else { k.ink });
            c.sign("M6 6l12 12M18 6L6 18", r.x + r.w - 21.0, mid - 7.0, 14.0, if shut { k.accent } else { k.dim });
            let pic = Self::view_picture(*r);
            c.fill(pic, 4.0, k.line, 0.3);
            self.app_icon(c, id, pic.x + (pic.w - icon) / 2.0, pic.y + (pic.h - icon) / 2.0, icon, 1.0, k);
        }
    }

    /// It looks over the line, whichever edge that is on.
    fn face(&self, c: &mut Canvas, x: f32, y: f32, k: &Look) {
        let (head, line, eyes) = match self.cfg.edge {
            Edge::Bottom => ("M51 23v-6a13 13 0 0 1 26 0v6z", "M5.5 24.5h117", (64.0, 16.0)),
            Edge::Top => ("M51 3v6a13 13 0 0 0 26 0v-6z", "M5.5 1.5h117", (64.0, 10.0)),
            Edge::Left => ("M3 51h6a13 13 0 0 1 0 26h-6z", "M1.5 5.5v117", (10.5, 64.0)),
            Edge::Right => ("M23 51h-6a13 13 0 0 0 0 26h6z", "M24.5 5.5v117", (13.5, 64.0)),
        };
        c.shape(head, x, y, k.ink, None, 1.0);
        let (x2, y2) = (x + eyes.0, y + eyes.1);
        c.shape("M-6 -3.5l4 3.5l-4 3.5", x2, y2, k.paper, Some(2.2), 1.0);
        c.shape("M4 0a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", x2, y2, k.paper, None, 1.0);
        c.shape(line, x, y, k.accent, Some(3.0), 1.0);
    }

    fn draw_dock(&self, c: &mut Canvas, p: &Plan, k: &Look) {
        let icon = self.cfg.icon();
        let cell = icon + 16.0;
        let side = self.side();
        let at = |h: Hit| p.hits.iter().find(|x| x.1 == h).map(|x| x.0);
        let middle = |r: Rect4| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let hover = |c: &mut Canvas, h: Hit| {
            if let (Some(r), true) = (at(h), self.hot == Some(h)) {
                let y = middle(r).1;
                let r = if side { Rect4::new(p.bar.x + 5.0, r.y, cell, r.h) } else { Rect4::new(r.x, y - 15.0, r.w, 30.0) };
                c.fill(r, 6.0, k.hover, 1.0);
            }
        };

        if let Some(r) = at(Hit::Add) {
            if self.ghost {
                c.dashes(if side { Rect4::new(r.x, r.y - cell, cell, cell) } else { Rect4::new(r.x - cell, r.y, cell, cell) }, 6.0, k.accent);
            }
            hover(c, Hit::Add);
            let on = self.hot == Some(Hit::Add) || self.open && self.page == Page::Adding;
            let col = if on { k.accent } else { k.dim };
            let (x, y) = if side { middle(r) } else { (r.x + PLUS / 2.0, middle(r).1) };
            c.sign("M12 5v14M5 12h14", x - 7.0, y - 7.0, 14.0, col);
            if self.pins.is_empty() && !side {
                c.text("add apps", r.x + PLUS, y, FONT, col);
            }
        }
        for (i, id) in self.pins.iter().enumerate() {
            let Some(r) = at(Hit::Pin(i)) else { continue };
            let n = self.windows_of(id).len();
            let menu = matches!(&self.menu, Some(Menu::App(m) | Menu::Views(m)) if m == id);
            if self.hot == Some(Hit::Pin(i)) || menu {
                c.fill(r, 6.0, k.hover, 1.0);
            }
            // An app that is not here any more turns faint.
            let gone = !self.apps.is_empty() && !apps::is_path(id) && self.known(id).is_none() && n == 0;
            let lit = if gone { -1.0 } else { self.lit.get(id).copied().unwrap_or(0.0) };
            self.app_icon(c, id, r.x + 8.0, r.y + 8.0, icon, lit, k);
            if n > 0 {
                let l = if n > 1 { 16.0 } else { 8.0 };
                let m = match self.cfg.edge {
                    Edge::Left => Rect4::new(r.x, r.y + (cell - l) / 2.0, 2.0, l),
                    Edge::Right => Rect4::new(r.x + cell - 2.0, r.y + (cell - l) / 2.0, 2.0, l),
                    _ => Rect4::new(r.x + (cell - l) / 2.0, r.y + cell - 2.0, l, 2.0),
                };
                c.fill(m, 1.0, k.accent, 1.0);
            }
        }
        c.rule(p.line.x, p.line.y, p.line.w, p.line.h, k.line);
        if let Some(r) = at(Hit::Prompt) {
            hover(c, Hit::Prompt);
            let (x, y) = middle(r);
            c.text(">", x - 3.9, y, FONT, k.accent);
        }
        if let Some(r) = at(Hit::Music) {
            hover(c, Hit::Music);
            let playing = self.music.as_ref().is_some_and(|m| m.playing);
            let (x, y) = middle(r);
            c.shape("M2 6v5M7 3v8M12 7v4", x - 7.0, y - 7.0, if playing { k.accent } else { k.dim }, Some(2.0), 1.0);
        }
        if let Some(r) = at(Hit::Pc) {
            hover(c, Hit::Pc);
            let (mx, my) = middle(r);
            let (a, b) = if side { ((mx - 9.0, r.y + 5.0), (mx - 9.0, r.y + 30.0)) } else { ((r.x + 5.0, my - 9.0), (r.x + 31.0, my - 9.0)) };
            c.sign(drawing("wifi"), a.0, a.1, 18.0, if self.pc.net.is_some() { k.ink } else { k.dim });
            c.sign(drawing("volume"), b.0, b.1, 18.0, if self.pc.volume.is_some_and(|v| !v.1) { k.ink } else { k.dim });
            let t = self.pc_text();
            if side {
                c.text(&t, mx - text_width(&t, 11.0) / 2.0, r.y + 60.0, 11.0, k.ink);
            } else {
                c.text(&t, r.x + 56.0, my, FONT, k.ink);
            }
        }
        if let Some(r) = at(Hit::Clock) {
            let (date, time) = self.dock_text();
            let col = if self.up.is_some() || self.timer.is_some() { k.accent } else { k.ink };
            let (mx, my) = middle(r);
            if side {
                if self.hot == Some(Hit::Clock) {
                    c.fill(Rect4::new(p.bar.x + 5.0, r.y, cell, r.h - 5.0), 6.0, k.hover, 1.0);
                }
                // As large as the column allows
                let mut one = |t: &str, y: f32, most: f32, col| {
                    let f = most.min((r.w - 5.0) / (t.chars().count().max(1) as f32 * 0.6));
                    c.text(t, mx - text_width(t, f) / 2.0, y, f, col);
                };
                if !date.is_empty() {
                    one(&date, r.y + 10.0, 11.0, k.dim);
                }
                one(&time, r.y + if date.is_empty() { 10.0 } else { 27.0 }, FONT, col);
            } else {
                if self.hot == Some(Hit::Clock) {
                    c.fill(Rect4::new(r.x - 2.0, my - 15.0, r.w - 5.0, 30.0), 6.0, k.hover, 1.0);
                }
                let mut x = r.x + 4.0;
                if !date.is_empty() {
                    x = c.text(&date, x, my, FONT, k.dim) + 10.0;
                }
                c.text(&time, x, my, FONT, col);
            }
        }
    }

    /// The app's own icon, or its first two letters until it arrives.
    #[allow(clippy::too_many_arguments)]
    fn app_icon(&self, c: &mut Canvas, id: &str, x: f32, y: f32, size: f32, lit: f32, k: &Look) {
        if self.cfg.look == 2 {
            if let Some(d) = apps::kind(&self.app(id)) {
                c.sign(drawing(d), x, y, size, if lit < 0.0 { k.line } else if lit > 0.5 { k.accent } else { k.ink });
                return;
            }
        }
        if let Some(Some(pic)) = self.icons.get(&(id.to_string(), self.px(size))) {
            c.icon(pic, x, y, size, lit, self.cfg.dark);
            return;
        }
        let two: String = self.app(id).name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).take(2).collect();
        let col = if lit > 0.5 { k.ink } else { k.dim };
        c.outline(Rect4::new(x, y, size, size), 5.0, col, 1.0);
        let f = size * 0.42;
        c.text(&two, x + (size - text_width(&two, f)) / 2.0, y + size / 2.0, f, col);
    }

    fn draw_box(&self, c: &mut Canvas, p: &Plan, k: &Look) {
        let rows = self.rows();
        for (n, r) in rows.iter().enumerate().skip(self.top).take(self.most()) {
            let y = p.list_y + 8.0 + ROW * (n - self.top) as f32;
            let mid = y + ROW / 2.0;
            let on = n == self.at;
            let (ink, dim) = if on { (k.accent, k.accent) } else { (k.ink, k.dim) };
            match &r.art {
                Art::Line(d) => c.sign(drawing(d), 13.0, mid - 10.0, 20.0, ink),
                Art::App(id) => {
                    let lit = if self.cfg.look == 1 || self.page != Page::Windows || self.text.is_empty() || !self.windows_of(id).is_empty() || on { 1.0 } else { 0.0 };
                    self.app_icon(c, id, 13.0, mid - 10.0, 20.0, lit, k);
                }
            }
            c.text(&fit(&r.name, FONT, 146.0), 47.0, mid, FONT, ink);
            let mut x = BAR.0;
            if let Some(n) = r.meter {
                c.fill(Rect4::new(x, mid - 2.0, BAR.1, 4.0), 2.0, k.line, 1.0);
                if n > 0 {
                    c.fill(Rect4::new(x, mid - 2.0, (BAR.1 * n.min(100) as f32 / 100.0).max(4.0), 4.0), 2.0, k.accent, 1.0);
                }
                x += BAR.1 + 12.0;
            }
            c.text(&fit(&r.note, FONT, p.pw - x - 14.0), x, mid, FONT, dim);
        }
        if self.on(Page::Clock) {
            self.draw_clock(c, p, k);
        } else if let (true, Some(m)) = (self.on(Page::Music), &self.music) {
            self.draw_music(c, p, k, m);
        } else if rows.is_empty() {
            let t = match (self.page, self.text.is_empty()) {
                (Page::Adding, true) => "looking for your apps",
                (Page::Notes, true) => "no notes yet, type one and press enter",
                (Page::Clips, true) if !self.cfg.copies => "copy history is off, see /settings",
                (Page::Clips, true) => "nothing copied yet",
                (Page::Music, true) => "nothing playing, start a song in any app",
                (_, true) => "nothing open",
                _ => "nothing matches",
            };
            c.text(t, 13.0, p.list_y + 8.0 + ROW / 2.0, FONT, k.dim);
        }
        let y = p.input_y;
        c.rule(0.0, y, p.pw, 0.0, k.line);
        let mid = y + INPUT / 2.0;
        c.text(">", 13.0, mid, FONT, k.accent);
        let side = if !self.msg.is_empty() {
            self.msg.clone()
        } else if rows.len() > self.most() {
            format!("{} of {}", self.at + 1, rows.len())
        } else if self.text.is_empty() {
            match self.page {
                Page::Settings => "settings",
                Page::Clock => "calendar",
                Page::Music => "music",
                Page::Pc => "pc status",
                Page::Notes | Page::Clips if !rows.is_empty() => "del to remove",
                Page::Windows => PROFILES[self.cfg.profile.min(2)],
                _ => "",
            }
            .into()
        } else {
            String::new()
        };
        let side = fit(&side, FONT, 170.0);
        let side_w = text_width(&side, FONT);
        c.text(&side, p.pw - 14.0 - side_w, mid, FONT, k.dim);
        let x = 31.0;
        // Long text shows the part around the caret.
        let room = ((p.pw - 14.0 - side_w - 16.0 - x) / (FONT * 0.6)).floor().max(4.0) as usize;
        let from = self.caret.saturating_sub(room);
        let shown: String = self.text.iter().skip(from).take(room).collect();
        if self.text.is_empty() {
            c.text(match self.page {
                Page::Adding => "type to find an app",
                Page::Notes => "write a note",
                Page::Clips => "type to find a copy",
                _ => "app, file, sum or /help",
            }, x, mid, FONT, k.dim);
        }
        c.text(&shown, x, mid, FONT, k.ink);
        let gap = if self.text.is_empty() { -3.0 } else { 0.5 };
        c.rule(x + (self.caret - from) as f32 * FONT * 0.6 + gap, mid - 9.0, 0.0, 18.0, k.accent);
        c.rule(0.0, y + INPUT, p.pw, 0.0, k.line);
    }

    fn draw_clock(&self, c: &mut Canvas, p: &Plan, k: &Look) {
        let top = p.list_y;
        let (d, today) = (self.day, self.today());
        c.text(&self.clock_text().1, 15.0, top + 42.0, 44.0, k.ink);
        c.text(live::DAYS[live::weekday(d)], 17.0, top + 84.0, FONT, k.ink);
        c.text(&format!("{} {} {}", d.2, live::MONTHS[d.1 as usize - 1], d.0), 17.0, top + 104.0, FONT, k.dim);
        c.text(&live::away(d, today), 17.0, top + 124.0, FONT, k.accent);
        let x = p.pw - 227.0;
        let hover = |c: &mut Canvas, h: Hit, r: Rect4| {
            if self.hot == Some(h) {
                c.fill(r, 6.0, k.hover, 1.0);
            }
        };
        if d != today {
            let r = Rect4::new(17.0, top + 142.0, 66.0, 30.0);
            hover(c, Hit::Today, r);
            c.outline(r, 6.0, k.line, 1.0);
            c.text("today", r.x + 13.5, r.y + 15.0, FONT, k.ink);
        }
        c.text(&if self.timer.is_some() { format!("timer {}", self.left()) } else { "timer".into() }, 17.0, top + CLOCK_H - 60.0, FONT, k.dim);
        for (r, t, h) in self.timer_buttons(top) {
            hover(c, h, r);
            c.outline(r, 6.0, k.line, 1.0);
            c.text(t, r.x + 10.0, r.y + 15.0, FONT, k.ink);
        }
        for (i, t) in ["<", ">"].into_iter().enumerate() {
            let r = Rect4::new(x + 180.0 * i as f32, top + 18.0, 30.0, 30.0);
            hover(c, Hit::Turn(i as i32 * 2 - 1), r);
            c.text(t, r.x + 11.0, r.y + 15.0, FONT, k.ink);
        }
        let name = format!("{} {}", &live::MONTHS[d.1 as usize - 1][..3], d.0);
        c.text(&name, x + 105.0 - text_width(&name, FONT) / 2.0, top + 33.0, FONT, k.ink);
        for (i, n) in live::DAYS.iter().enumerate() {
            c.text(&n[..2], x + 15.0 + 30.0 * i as f32 - 7.2, top + 62.0, 12.0, k.dim);
        }
        for n in 1..=live::days_in(d.0, d.1) {
            let r = self.day_at(x, top, n);
            let (on, now) = (n == d.2, (d.0, d.1, n) == today);
            if on {
                c.fill(r, 6.0, if now { k.accent } else { k.line }, 1.0);
            } else {
                hover(c, Hit::Day(n), r);
            }
            let t = n.to_string();
            let col = if now && on { k.paper } else if now { k.accent } else { k.ink };
            c.text(&t, r.x + 15.0 - text_width(&t, FONT) / 2.0, r.y + 14.0, FONT, col);
        }
    }

    fn draw_music(&self, c: &mut Canvas, p: &Plan, k: &Look, m: &Music) {
        let top = p.list_y;
        let cover = Rect4::new(17.0, top + 18.0, COVER, COVER);
        match &m.art {
            Some(a) => c.cover(a, cover, 6.0),
            None => {
                c.fill(cover, 6.0, k.hover, 1.0);
                c.sign(drawing("music"), cover.x + 40.0, cover.y + 40.0, 40.0, k.dim);
            }
        }
        let (x, w) = (SONG_X, p.pw - 17.0 - SONG_X);
        c.text(&fit(&m.title, 16.0, w), x, top + 29.0, 16.0, k.ink);
        c.text(&fit(&m.artist, FONT, w), x, top + 51.0, FONT, k.dim);
        if m.len > 0 {
            let part = (m.pos as f32 / m.len as f32).min(1.0) * w;
            c.fill(Rect4::new(x, top + 76.0, w, 4.0), 2.0, k.line, 1.0);
            c.fill(Rect4::new(x, top + 76.0, part.max(4.0), 4.0), 2.0, k.accent, 1.0);
            if m.seek {
                c.fill(Rect4::new(x + part.clamp(5.0, w - 5.0) - 5.0, top + 73.0, 10.0, 10.0), 5.0, k.accent, 1.0);
            }
            let end = live::mmss(m.len);
            c.text(&live::mmss(m.pos.min(m.len)), x, top + 95.0, 12.0, k.dim);
            c.text(&end, x + w - text_width(&end, 12.0), top + 95.0, 12.0, k.dim);
        }
        let play = if m.playing { "M3 2.5h3.5v11h-3.5zM9.5 2.5h3.5v11h-3.5z" } else { "M4 2v12l10 -6z" };
        let all = [
            (Player::Back, "M14 2.5v11l-8.5 -5.5zM2.5 2.5h2v11h-2z", k.ink),
            (Player::Toggle, play, k.accent),
            (Player::Next, "M2 2.5v11l8.5 -5.5zM11.5 2.5h2v11h-2z", k.ink),
        ];
        for (i, (a, d, col)) in all.into_iter().enumerate() {
            let r = Rect4::new(x - 8.0 + 38.0 * i as f32, top + 105.0, 34.0, 30.0);
            if self.hot == Some(Hit::Play(a)) {
                c.fill(r, 6.0, k.hover, 1.0);
            }
            c.shape(d, r.x + 9.0, r.y + 7.0, col, None, 1.0);
        }
        let name = fit(&self.app(&m.app).name.to_lowercase(), FONT, w - 122.0);
        c.text(&name, x + w - text_width(&name, FONT), top + 120.0, FONT, k.dim);
    }

    // ---- time ----

    /// Moves everything on by this many milliseconds. True while there is more to move.
    pub fn tick(&mut self, ms: f32) -> bool {
        let toward = |v: &mut f32, to: f32, time: f32, calm: bool| {
            let step = if calm { 1.0 } else { ms / time };
            *v = if *v < to { (*v + step).min(to) } else { (*v - step).max(to) };
            *v != to
        };
        let calm = self.calm;
        let mut more = false;
        // On the way to the taskbar the mouse often passes over the face.
        let passing = self.is_hidden() && self.inside && self.dwell < DWELL_MS && !self.open && !self.ghost && self.up.is_none() && self.cfg.hide;
        if passing {
            self.dwell += ms;
        } else if self.inside {
            self.away = self.away.min(0.0);
        } else {
            self.away += ms;
        }
        // The last window of the previews is closed.
        if matches!(&self.menu, Some(Menu::Views(id)) if self.windows_of(id).is_empty()) {
            self.menu = None;
        }
        if let Some(to) = self.peek() {
            self.rest += ms;
            if self.rest >= if self.menu.is_some() { PEEK_MS.1 } else { PEEK_MS.0 } {
                self.menu = to;
            }
        }
        // The dock never has the keyboard then, so a menu left alone closes by itself.
        if self.menu.is_some() && self.away >= REST_MS {
            self.menu = None;
            self.away = 0.0;
        }
        let busy = self.inside || self.open || self.ghost || self.up.is_some() || self.menu.is_some() || !self.cfg.hide || self.pins.is_empty();
        if self.open {
            self.away = self.away.min(0.0);
        }
        let gone = passing || !busy && self.away >= REST_MS;
        more |= toward(&mut self.down, if gone { 1.0 } else { 0.0 }, 160.0, calm);
        more |= toward(&mut self.grow, if self.open { 1.0 } else { 0.0 }, 120.0, calm);
        for id in &self.pins {
            let hot = matches!(self.hot, Some(Hit::Pin(i)) if self.pins.get(i) == Some(id));
            let to = if self.cfg.look == 1 || hot || !self.windows_of(id).is_empty() { 1.0 } else { 0.0 };
            let mut v = self.lit.get(id).copied().unwrap_or(to);
            more |= toward(&mut v, to, 150.0, calm);
            self.lit.insert(id.clone(), v);
        }
        more
    }

    /// What the previews turn into when the mouse stays where it is: those of another app, or none. Nothing when they stay as they are.
    fn peek(&self) -> Option<Option<Menu>> {
        let busy = self.open || self.ghost || self.drag.is_some() || self.down > 0.0 || matches!(self.menu, Some(Menu::App(_) | Menu::Peeko));
        if !self.inside || busy || self.rest.is_infinite() {
            return None;
        }
        let to = match self.hot? {
            Hit::Pin(i) => self.pins.get(i).filter(|id| !self.windows_of(id).is_empty()).map(|id| Menu::Views(id.clone())),
            Hit::View(_) | Hit::Shut(_) => return None,
            _ => None,
        };
        (to != self.menu).then_some(to)
    }

    /// Whether time still matters: something moves, or the dock is about to hide.
    pub fn waiting(&self) -> bool {
        let busy = self.inside || self.open || self.ghost || self.up.is_some() || self.menu.is_some() || !self.cfg.hide || self.pins.is_empty();
        !busy && self.down < 1.0 || self.menu.is_some() && !self.inside || self.is_hidden() && self.inside || self.peek().is_some()
    }

    // ---- input ----

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let p = self.plan();
        if let Some(m) = p.menu {
            if m.has(x, y) {
                return p.hits.iter().find(|h| matches!(h.1, Hit::Menu(_) | Hit::View(_) | Hit::Shut(_)) && h.0.has(x, y)).map(|h| h.1);
            }
        }
        p.hits.iter().find(|h| h.0.has(x, y)).map(|h| h.1)
    }

    /// How far along the dock this is.
    fn along(&self, x: f32, y: f32) -> f32 {
        let b = self.plan().bar;
        if self.side() { y - b.y } else { x - b.x }
    }

    /// Takes hold of the dock itself, to put it somewhere else. False where that is not possible.
    pub fn grab(&mut self, x: f32, y: f32) -> bool {
        let p = self.plan();
        if self.open || matches!(self.menu, Some(Menu::App(_) | Menu::Peeko)) || self.is_hidden() || !p.bar.has(x, y) {
            return false;
        }
        let hit = match self.hit(x, y) {
            None => Hit::Clock,
            Some(h @ (Hit::Clock | Hit::Prompt)) => h,
            _ => return false,
        };
        self.grip = (hit, self.along(x, y) - self.grip_at(hit), self.side());
        self.menu = None;
        true
    }

    /// The middle of this part, along the dock.
    fn grip_at(&self, hit: Hit) -> f32 {
        let p = self.plan();
        let r = p.hits.iter().find(|h| h.1 == hit).map_or(p.bar, |h| h.0);
        if self.side() { r.y + r.h / 2.0 - p.bar.y } else { r.x + r.w / 2.0 - p.bar.x }
    }

    /// The mouse holds the dock and is here on the screen. True when it moved.
    pub fn haul(&mut self, x: f32, y: f32) -> bool {
        let (w, h) = self.area;
        let old = (self.cfg.edge, self.cfg.spot);
        let off = match self.cfg.edge {
            Edge::Bottom => h - y,
            Edge::Top => y,
            Edge::Left => x,
            Edge::Right => w - x,
        };
        // It lets go of its edge only some way off, or it could not reach a corner.
        if off > 120.0 {
            let e = Edge::near((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0));
            if e != self.cfg.edge {
                self.set_edge(e);
            }
        }
        let side = self.side();
        let (long, at) = if side { (h, y) } else { (w, x) };
        let shut = if side { self.plan().bar.h } else { self.plan().bar.w };
        let room = (long - 2.0 * EDGE - shut).max(1.0);
        let grip = self.grip_at(self.grip.0) + if side == self.grip.2 { self.grip.1 } else { 0.0 };
        let spot = ((at - grip - EDGE) / room).clamp(0.0, 1.0);
        // The middle holds on a little, so it is easy to find again.
        self.cfg.spot = if (spot - 0.5).abs() * room < 12.0 { 0.5 } else { spot };
        old != (self.cfg.edge, self.cfg.spot)
    }

    pub fn set_edge(&mut self, e: Edge) {
        self.cfg.edge = e;
        self.menu = None;
        self.hot = None;
    }

    /// True when it has to be drawn again.
    pub fn mouse(&mut self, x: f32, y: f32) -> bool {
        let before = self.hot;
        self.inside = true;
        let hit = self.hit(x, y);
        if let Some((from, sx, moving)) = self.drag {
            let along = self.along(x, y);
            if moving || (along - sx).abs() > 6.0 {
                let cell = self.cfg.icon() + 16.0;
                let to = (((along - 5.0) / cell).floor().max(0.0) as usize).min(self.pins.len().saturating_sub(1));
                self.menu = None;
                if from != to && from < self.pins.len() {
                    let p = self.pins.remove(from);
                    self.pins.insert(to, p);
                }
                self.drag = Some((to, sx, true));
                self.hot = Some(Hit::Pin(to));
                return true;
            }
        }
        self.hot = hit.filter(|h| !matches!(h, Hit::Input | Hit::Face));
        if let Some(Hit::Row(i)) = self.hot {
            if before != self.hot {
                self.at = i;
            }
        }
        if before != self.hot {
            self.rest = 0.0;
        }
        before != self.hot
    }

    pub fn leave(&mut self) {
        self.inside = false;
        self.rest = 0.0;
        self.hot = None;
        self.drag = None;
        self.away = self.away.max(0.0);
        self.dwell = 0.0;
    }

    /// The left button goes down. Only starts a possible drag.
    pub fn press(&mut self, x: f32, y: f32) {
        self.inside = true;
        if let Some(Hit::Pin(i)) = self.hit(x, y) {
            self.drag = Some((i, self.along(x, y), false));
        }
    }

    pub fn release(&mut self, x: f32, y: f32) -> Vec<Act> {
        if let Some((_, _, true)) = self.drag.take() {
            return vec![Act::Save];
        }
        self.rest = f32::INFINITY;
        let hit = self.hit(x, y);
        let menu = if matches!(hit, Some(Hit::Menu(_) | Hit::View(_) | Hit::Shut(_))) { None } else { self.menu.take() };
        // Previews came by themselves, so they are not in the way of a click.
        if matches!(menu, Some(Menu::App(_) | Menu::Peeko)) && !matches!(hit, Some(Hit::Pin(_))) {
            return vec![];
        }
        match hit {
            Some(Hit::Pin(i)) => {
                let id = self.pins[i].clone();
                let mut a = self.shut(false);
                a.extend(self.switch_to(&id));
                a
            }
            Some(Hit::Add) => self.flip(Page::Adding),
            Some(Hit::Face) => {
                self.dwell = DWELL_MS;
                vec![]
            }
            Some(Hit::Prompt) => self.toggle(),
            Some(Hit::Clock) if self.up.is_some() => {
                self.up = None;
                vec![]
            }
            Some(Hit::Clock) => self.flip(Page::Clock),
            Some(Hit::Timer(m)) => {
                self.start_timer(m);
                vec![]
            }
            Some(Hit::Stop) => {
                self.timer = None;
                vec![]
            }
            Some(Hit::Music) => self.flip(Page::Music),
            Some(Hit::Pc) => self.flip(Page::Pc),
            Some(Hit::Turn(n)) => {
                self.day = live::add_months(self.day, n);
                vec![]
            }
            Some(Hit::Day(n)) => {
                self.day.2 = n;
                vec![]
            }
            Some(Hit::Today) => {
                self.day = self.today();
                vec![]
            }
            Some(Hit::Play(a)) => self.play(a),
            Some(Hit::Bar) => {
                let p = self.plan();
                let (x, w) = (x - p.px, p.pw - 17.0 - SONG_X);
                let len = self.music.as_ref().map_or(0, |m| m.len) as f32;
                self.play(Player::Seek(((x - SONG_X) / w).clamp(0.0, 1.0) * len))
            }
            Some(Hit::Row(i)) if self.slider(i).is_some() => {
                self.at = i;
                let x = x - self.plan().px;
                match self.slider(i) {
                    Some(s) if (BAR.0 - 8.0..BAR.0 + BAR.1 + 8.0).contains(&x) => self.slide(s, |_| ((x - BAR.0) / BAR.1 * 100.0).round() as i32),
                    _ => vec![],
                }
            }
            Some(Hit::Row(i)) => {
                self.at = i;
                self.run()
            }
            Some(h @ (Hit::View(i) | Hit::Shut(i))) => {
                let Some(w) = self.plan().views.get(i).map(|v| v.0.hwnd) else { return vec![] };
                // The others stay, to close several in a row.
                if h == Hit::Shut(i) {
                    return vec![Act::Close(vec![w])];
                }
                self.menu = None;
                self.hot = None;
                vec![Act::Front(w)]
            }
            Some(Hit::Menu(i)) => {
                let Some((name, act, _)) = self.menu_items().into_iter().nth(i) else { return vec![] };
                let menu = self.menu.take();
                self.hot = None;
                match (menu, act) {
                    (Some(Menu::Peeko), Act::Focus) => {
                        self.show_page(match name.as_str() {
                            "add apps" => Page::Adding,
                            "help" => Page::Help,
                            "calendar" => Page::Clock,
                            "music" => Page::Music,
                            "pc status" => Page::Pc,
                            _ => Page::Settings,
                        })
                    }
                    (Some(Menu::App(id)), Act::Save) if name == "remove from dock" => {
                        self.pins.retain(|p| *p != id);
                        vec![Act::Save]
                    }
                    (_, a) => vec![a],
                }
            }
            _ => vec![],
        }
    }

    pub fn right(&mut self, x: f32, y: f32) -> Vec<Act> {
        self.drag = None;
        self.rest = f32::INFINITY;
        match self.hit(x, y) {
            Some(Hit::Pin(i)) => {
                let m = Menu::App(self.pins[i].clone());
                let again = self.menu.as_ref() == Some(&m);
                let a = self.shut(false);
                self.menu = (!again).then_some(m);
                a
            }
            Some(Hit::Prompt | Hit::Clock) => {
                let again = self.menu == Some(Menu::Peeko);
                let a = self.shut(false);
                self.menu = (!again).then_some(Menu::Peeko);
                a
            }
            Some(Hit::Row(i)) if matches!(self.page, Page::Notes | Page::Clips) => self.forget(i),
            Some(Hit::Row(i)) => match self.rows().get(i).map(|r| r.art.clone()) {
                Some(Art::App(id)) if !id.is_empty() => {
                    self.pin(&id);
                    vec![Act::Save]
                }
                _ => vec![],
            },
            _ => {
                self.menu = None;
                vec![]
            }
        }
    }

    /// The wheel moves through the list, or through the windows of the app under the mouse.
    pub fn wheel(&mut self, up: bool) -> Vec<Act> {
        if self.on(Page::Clock) {
            self.day = live::add_months(self.day, if up { -1 } else { 1 });
        } else if let Some((i, s)) = self.hot.and_then(|h| if let Hit::Row(i) = h { Some((i, self.slider(i)?)) } else { None }) {
            self.at = i;
            return self.slide(s, |v| v as i32 + if up { 4 } else { -4 });
        } else if self.open {
            let n = self.rows().len();
            self.at = if up { self.at.saturating_sub(1) } else { (self.at + 1).min(n.saturating_sub(1)) };
            self.follow();
        }
        vec![]
    }

    pub fn toggle(&mut self) -> Vec<Act> {
        if self.open {
            self.shut(true)
        } else {
            self.show()
        }
    }

    pub fn show(&mut self) -> Vec<Act> {
        self.menu = None;
        self.reset();
        self.open = true;
        vec![Act::Focus]
    }

    fn show_page(&mut self, page: Page) -> Vec<Act> {
        let a = self.show();
        self.go(page);
        a
    }

    /// Opens a page, or closes the box when it is there already.
    fn flip(&mut self, page: Page) -> Vec<Act> {
        if self.open && self.page == page { self.shut(true) } else { self.show_page(page) }
    }

    fn start_timer(&mut self, minutes: u64) {
        self.timer = Some(self.secs + minutes * 60);
        self.up = None;
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.day = self.today();
    }

    /// Shows the change at once. The player's own answer follows a moment later.
    fn play(&mut self, a: Player) -> Vec<Act> {
        let Some(m) = &mut self.music else { return vec![] };
        match a {
            Player::Toggle => m.playing = !m.playing,
            Player::Seek(s) => m.pos = s as u32,
            _ => {}
        }
        vec![Act::Music(a)]
    }

    fn reset(&mut self) {
        self.text.clear();
        (self.caret, self.at, self.top) = (0, 0, 0);
        self.page = Page::Windows;
        self.found.clear();
        self.all = false;
        self.msg.clear();
    }

    fn shut(&mut self, back: bool) -> Vec<Act> {
        self.menu = None;
        if !self.open {
            return vec![];
        }
        self.reset();
        self.open = false;
        self.grow = 0.0;
        vec![Act::Unfocus(back)]
    }

    /// Another window took the keyboard.
    pub fn lost(&mut self) -> Vec<Act> {
        self.shut(false)
    }

    /// Starts the app, or shows its window. When that is in front already it is put away, or its next window comes.
    fn switch_to(&self, id: &str) -> Vec<Act> {
        let w = self.windows_of(id);
        match (w.len(), w.iter().any(|w| w.hwnd == self.front)) {
            (0, _) => vec![Act::Open(id.into())],
            (1, true) => vec![Act::Minimize(w[0].hwnd)],
            (_, true) => vec![Act::Front(w[w.len() - 1].hwnd)],
            _ => vec![Act::Front(w[0].hwnd)],
        }
    }

    /// Pins the app, or takes it off again.
    pub fn pin(&mut self, id: &str) {
        let name = self.app(id).name.to_lowercase();
        if self.is_pinned(id) {
            self.pins.retain(|p| !p.eq_ignore_ascii_case(id));
            self.msg = format!("removed {name}");
        } else {
            self.pins.push(id.into());
            self.msg = format!("added {name}");
        }
    }

    /// Something was dropped on the dock. `target` is what a shortcut points to.
    pub fn drop_file(&mut self, path: &str, target: &str) {
        let low = path.to_lowercase();
        let link = low.ends_with(".lnk");
        let name = apps::stem(path);
        let name = name.strip_suffix(" - Shortcut").unwrap_or(&name);
        // A shortcut to an app we know becomes that app, so its windows light it up.
        let known = self
            .apps
            .iter()
            .find(|a| link && a.name.eq_ignore_ascii_case(name))
            .or_else(|| self.apps.iter().find(|a| !a.target.is_empty() && (a.target.eq_ignore_ascii_case(path) || a.target.eq_ignore_ascii_case(target))))
            .map(|a| a.id.clone());
        let id = known.unwrap_or_else(|| path.into());
        if !self.is_pinned(&id) {
            self.pins.push(id);
        }
    }

    /// An app dragged here from the list of apps in Windows.
    pub fn drop_app(&mut self, id: &str) {
        if let Some(id) = self.known(id).map(|a| a.id.clone()).filter(|i| !self.is_pinned(i)) {
            self.pins.push(id);
        }
    }

    fn follow(&mut self) {
        if self.at < self.top {
            self.top = self.at;
        } else if self.at >= self.top + self.most() {
            self.top = self.at + 1 - self.most();
        }
    }

    fn changed(&mut self) {
        (self.at, self.top) = (0, 0);
        self.msg.clear();
        self.look_files();
    }

    pub fn paste(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()).take(200) {
            self.char(c);
        }
    }

    pub fn char(&mut self, c: char) {
        if self.open && !c.is_control() && self.text.len() < 200 {
            // Typing on one of these pages searches, like everywhere else.
            if matches!(self.page, Page::Clock | Page::Music | Page::Pc) {
                self.page = Page::Windows;
            }
            self.text.insert(self.caret, c);
            self.caret += 1;
            self.changed();
        }
    }

    pub fn key(&mut self, k: Key) -> Vec<Act> {
        if !self.open {
            return vec![];
        }
        match k {
            Key::Up | Key::Down | Key::Left | Key::Right if self.on(Page::Clock) => {
                let n = match k {
                    Key::Up => -7,
                    Key::Down => 7,
                    Key::Left => -1,
                    _ => 1,
                };
                self.day = live::add_days(self.day, n);
                return vec![];
            }
            Key::Enter if self.on(Page::Clock) => {
                self.day = self.today();
                return vec![];
            }
            Key::Enter if self.on(Page::Music) => return self.play(Player::Toggle),
            Key::Left if self.on(Page::Music) => return self.play(Player::Back),
            Key::Right if self.on(Page::Music) => return self.play(Player::Next),
            Key::Left | Key::Right if self.slider(self.at).is_some() => {
                let Some(s) = self.slider(self.at) else { return vec![] };
                return self.slide(s, |v| v as i32 + if k == Key::Left { -5 } else { 5 });
            }
            Key::Del if self.on(Page::Notes) || self.on(Page::Clips) => return self.forget(self.at),
            _ => {}
        }
        let n = self.rows().len().max(1);
        match k {
            Key::Up => self.at = (self.at + n - 1) % n,
            Key::Down => self.at = (self.at + 1) % n,
            Key::Left => self.caret = self.caret.saturating_sub(1),
            Key::Right => self.caret = (self.caret + 1).min(self.text.len()),
            Key::Home => self.caret = 0,
            Key::End => self.caret = self.text.len(),
            Key::Back if self.caret > 0 => {
                self.caret -= 1;
                self.text.remove(self.caret);
                self.changed();
            }
            Key::Del if self.caret < self.text.len() => {
                self.text.remove(self.caret);
                self.changed();
            }
            Key::Esc if !self.text.is_empty() && matches!(self.page, Page::Adding | Page::Notes | Page::Clips) => {
                self.text.clear();
                self.caret = 0;
                self.changed();
            }
            Key::Esc if !self.text.is_empty() || self.page != Page::Windows => self.reset(),
            Key::Esc => return self.shut(true),
            Key::Enter => return self.run(),
            _ => {}
        }
        self.follow();
        vec![]
    }

    /// Does what the lit row says.
    fn run(&mut self) -> Vec<Act> {
        let Some(row) = self.rows().into_iter().nth(self.at) else { return vec![] };
        let typed = !self.text.is_empty();
        match &row.act {
            Do::App(id) => self.uses(&id.clone()),
            Do::None | Do::Type(_) | Do::More => {}
            _ if row.name.starts_with('/') => self.uses(&row.name.clone()),
            _ => {}
        }
        match row.act.clone() {
            Do::More => {
                self.all = true;
                return vec![];
            }
            Do::None => return vec![],
            Do::Act(a) => {
                let mut v = self.shut(a == Act::Shot);
                v.push(a);
                return v;
            }
            Do::App(id) => {
                let mut v = self.shut(false);
                // From the list an app never disappears, it always comes to the front.
                v.push(self.windows_of(&id).first().map_or_else(|| Act::Open(id.clone()), |w| Act::Front(w.hwnd)));
                return v;
            }
            Do::Type(t) => {
                self.text = t.chars().collect();
                self.caret = self.text.len();
                self.changed();
                return vec![];
            }
            Do::Paste(i) => {
                let Some(c) = self.clips.get(i).cloned() else { return vec![] };
                let mut v = self.shut(true);
                v.push(Act::Paste(c));
                return v;
            }
            Do::Forget => {
                self.clips.clear();
                self.at = 0;
                return vec![];
            }
            Do::Note(t) => {
                self.reset();
                self.page = Page::Notes;
                self.notes.insert(0, t);
                self.msg = "note saved".into();
                return vec![Act::Save];
            }
            Do::Set(what, n) => {
                self.reset();
                let name = if what == Slide::Volume { "volume" } else { "brightness" };
                self.msg = format!("{name} {n}%");
                return vec![if what == Slide::Volume { Act::Volume(n) } else { Act::Bright(n) }];
            }
            Do::Wifi(b) | Do::Bluetooth(b) => {
                if typed {
                    self.reset();
                }
                let wifi = matches!(row.act, Do::Wifi(_));
                self.msg = format!("{} {}", if wifi { "wifi" } else { "bluetooth" }, if b { "on" } else { "off" });
                *(if wifi { &mut self.pc.wifi } else { &mut self.pc.bluetooth }) = Some(b);
                return vec![if wifi { Act::Wifi(b) } else { Act::Bluetooth(b) }];
            }
            Do::Timer(m) => {
                self.reset();
                self.start_timer(m);
                self.msg = "timer set".into();
                return vec![];
            }
            Do::Stop => {
                self.reset();
                self.timer = None;
                self.msg = "timer stopped".into();
                return vec![];
            }
            Do::Profile(i) => {
                self.reset();
                self.switch_set(i);
                return vec![Act::Save];
            }
            Do::Hotkey => {
                let i = HOTKEYS.iter().position(|h| *h == self.key).map_or(0, |i| (i + 1) % HOTKEYS.len());
                return vec![Act::Hotkey(HOTKEYS[i].into())];
            }
            Do::Copy(s) => {
                self.msg = format!("copied {s}");
                return vec![Act::Copy(s)];
            }
            Do::Go(page) => {
                self.reset();
                self.go(page);
                return vec![];
            }
            Do::List => {
                self.reset();
                return vec![];
            }
            Do::Startup => {
                self.startup = !self.startup;
                return vec![Act::Startup(self.startup)];
            }
            Do::Pin(id) => {
                // The list stays as it is, to add several in a row.
                if self.page != Page::Adding || self.typed().starts_with('/') {
                    self.reset();
                }
                self.pin(&id);
                return vec![Act::Save];
            }
            Do::Dark => self.cfg.dark = !self.cfg.dark,
            Do::Place => self.set_edge(self.cfg.edge.next()),
            Do::Follow => self.cfg.follow = !self.cfg.follow,
            Do::Look => self.cfg.look = (self.cfg.look + 1) % LOOKS.len(),
            Do::Copies => {
                self.cfg.copies = !self.cfg.copies;
                self.clips.clear();
            }
            Do::Size => self.cfg.size = (self.cfg.size + 1) % SIZES.len(),
            Do::Accent => self.cfg.accent = (self.cfg.accent + 1) % ACCENTS.len(),
            Do::Clock24 => self.cfg.h24 = !self.cfg.h24,
            Do::Date => self.cfg.date = !self.cfg.date,
            Do::Show => self.cfg.show = (self.cfg.show + 1) % SHOWS.len(),
            Do::Hide => {
                self.cfg.hide = !self.cfg.hide;
                if typed {
                    self.msg = format!("hiding {}", if self.cfg.hide { "on" } else { "off" });
                }
            }
        }
        if typed {
            let m = std::mem::take(&mut self.msg);
            self.reset();
            self.msg = m;
        }
        vec![Act::Save]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui() -> Ui {
        let mut u = Ui::new(Config { hide: true, ..Config::default() }, vec!["ex".into(), "br".into(), "vs".into()]);
        let a = |i: &str, n: &str, t: &str| App { id: i.into(), name: n.into(), target: t.into() };
        u.apps = vec![a("ex", "File Explorer", "C:\\e.exe"), a("br", "Browser", "C:\\b.exe"), a("vs", "Code", "C:\\c.exe"), a("np", "Notepad", "C:\\n.exe")];
        u.calm = true;
        u.tick(1.0);
        u
    }
    fn win(h: isize, exe: &str) -> Win {
        Win { hwnd: h, title: format!("w{h}"), exe: exe.into(), id: String::new() }
    }
    fn spot(u: &Ui, h: Hit) -> (f32, f32) {
        let p = u.plan();
        let r = p.hits.iter().find(|x| x.1 == h).unwrap_or_else(|| panic!("{h:?}")).0;
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }
    fn click(u: &mut Ui, h: Hit) -> Vec<Act> {
        let (x, y) = spot(u, h);
        u.mouse(x, y);
        let (x, y) = spot(u, h); // a tip may have moved it
        u.press(x, y);
        u.release(x, y)
    }
    /// The mouse comes from elsewhere and stays on this.
    fn stay(u: &mut Ui, h: Hit, ms: f32) {
        let (x, y) = spot(u, h);
        u.mouse(x, y);
        let (x, y) = spot(u, h); // a tip may have moved it
        u.mouse(x, y);
        u.tick(ms);
    }
    fn say(u: &mut Ui, t: &str) {
        t.chars().for_each(|c| u.char(c));
    }

    #[test]
    fn a_menu_left_alone_closes() {
        for hide in [true, false] {
            let mut u = ui();
            u.cfg.hide = hide;
            let (x, y) = spot(&u, Hit::Pin(1));
            u.mouse(x, y);
            let (x, y) = spot(&u, Hit::Pin(1)); // the tip moved it
            u.right(x, y);
            u.tick(5000.0);
            assert!(u.menu.is_some());
            u.leave();
            u.tick(300.0);
            assert!(u.menu.is_some() && u.waiting());
            u.tick(500.0);
            assert!(u.menu.is_none());
            u.tick(800.0);
            u.tick(800.0);
            assert_eq!(u.is_hidden(), hide);
            assert!(!u.waiting());
        }
    }

    #[test]
    fn comes_up_when_the_mouse_stays() {
        let mut u = ui();
        u.calm = false;
        for _ in 0..500 {
            u.tick(15.0);
        }
        assert!(u.is_hidden() && !u.waiting());
        // Passing over it does nothing, however often.
        for _ in 0..5 {
            u.mouse(60.0, 10.0);
            (0..6).for_each(|_| { u.tick(15.0); });
            u.leave();
            (0..20).for_each(|_| { u.tick(15.0); });
            assert!(u.is_hidden() && !u.waiting());
        }
        // Staying brings it up, and so does a click.
        u.mouse(60.0, 10.0);
        (0..11).for_each(|_| { u.tick(15.0); });
        u.leave();
        (0..20).for_each(|_| { u.tick(15.0); });
        assert_eq!(u.down, 0.0);
        (0..100).for_each(|_| { u.tick(15.0); });
        assert!(u.is_hidden());
        u.mouse(60.0, 10.0);
        u.press(60.0, 10.0);
        assert!(u.release(60.0, 10.0).is_empty());
        u.tick(15.0);
        assert!(!u.is_hidden());
    }

    #[test]
    fn adding_apps_with_the_plus() {
        let mut u = ui();
        assert_eq!(click(&mut u, Hit::Add), [Act::Focus]);
        u.tick(500.0);
        assert_eq!(u.rows().len(), 4);
        assert_eq!(click(&mut u, Hit::Row(3)), [Act::Save]);
        assert_eq!(u.pins, ["ex", "br", "vs", "np"]);
        assert!(u.is_open());
        assert_eq!(click(&mut u, Hit::Row(0)), [Act::Save]);
        assert_eq!(u.pins, ["br", "vs", "np"]);
        say(&mut u, "expl");
        assert_eq!(u.key(Key::Enter), [Act::Save]);
        assert_eq!(u.pins, ["br", "vs", "np", "ex"]);
        u.key(Key::Esc);
        assert_eq!(u.page, Page::Adding);
        u.key(Key::Esc);
        assert_eq!(u.page, Page::Windows);
        assert_eq!(click(&mut u, Hit::Add), [Act::Focus]);
        assert_eq!(click(&mut u, Hit::Add), [Act::Unfocus(true)]);
        u.pins.clear();
        assert_eq!(click(&mut u, Hit::Add), [Act::Focus]);
    }

    #[test]
    fn right_click_adds_an_open_window() {
        let mut u = ui();
        u.wins = vec![win(1, "C:\\n.exe"), win(2, "D:\\own tool.exe")];
        u.show();
        u.tick(500.0);
        for i in [0, 1] {
            let (x, y) = spot(&u, Hit::Row(i));
            assert_eq!(u.right(x, y), [Act::Save]);
        }
        assert_eq!(u.pins[3..], ["np", "D:\\own tool.exe"]);
    }

    #[test]
    fn help_and_the_plain_commands() {
        let mut u = ui();
        u.show();
        say(&mut u, "/help");
        assert!(u.key(Key::Enter).is_empty());
        // All the help shows at once. Only the coffee is further down.
        assert_eq!(u.rows().iter().position(|r| r.name == "like peeko?"), Some(MOST));
        assert_eq!(u.rows().len(), MOST + 1);
        assert!(u.rows().iter().all(|r| fit(&r.note, FONT, OPEN_W - 217.0) == r.note && fit(&r.name, FONT, 146.0) == r.name));
        assert!(u.key(Key::Enter).is_empty());
        u.key(Key::Down);
        u.key(Key::Enter);
        assert_eq!(u.page, Page::Adding);
        say(&mut u, "/");
        assert!(u.rows().iter().all(|r| fit(&r.note, FONT, OPEN_W - 217.0) == r.note));
        say(&mut u, "add");
        u.key(Key::Enter);
        assert_eq!(u.page, Page::Adding);
        for n in ["add apps", "settings", "help", "calendar", "music", "pc status"] {
            u.lost();
            let (x, y) = spot(&u, Hit::Clock);
            u.right(x, y);
            let i = u.menu_items().iter().position(|m| m.0 == n).unwrap();
            assert_eq!(click(&mut u, Hit::Menu(i)), [Act::Focus]);
            assert_eq!(u.page, match n { "help" => Page::Help, "settings" => Page::Settings, "calendar" => Page::Clock, "music" => Page::Music, "pc status" => Page::Pc, _ => Page::Adding });
        }
    }

    #[test]
    fn coffee_opens_the_page() {
        let page = [Act::Unfocus(false), Act::Open("https://buymeacoffee.com/ivxnzzz".into())];
        let mut u = ui();
        u.show();
        say(&mut u, "/coffee");
        assert_eq!(u.rows().len(), 1);
        assert_eq!(u.key(Key::Enter), page);
        u.show();
        say(&mut u, "/help");
        u.key(Key::Enter);
        (0..MOST).for_each(|_| drop(u.key(Key::Down)));
        assert_eq!(u.key(Key::Enter), page);
        // It does not get in the way of the others.
        for (t, first) in [("/c", "/clock"), ("/co", "/code")] {
            let mut u = ui();
            u.show();
            say(&mut u, t);
            assert_eq!(u.rows()[0].name, first);
        }
        let mut u = ui();
        u.show();
        say(&mut u, "/");
        assert!(u.rows().iter().all(|r| r.name != "/coffee"));
    }

    fn song() -> Music {
        Music { title: "Slow Harbor".into(), artist: "Low Tide Radio".into(), app: "np".into(), playing: true, pos: 84, len: 222, seek: true, art: None }
    }

    #[test]
    fn the_calendar() {
        let mut u = ui();
        u.now = Now { year: 2027, month: 1, day: 1, weekday: 5, hour: 13, minute: 5 };
        assert_eq!(click(&mut u, Hit::Clock), [Act::Focus]);
        u.tick(500.0);
        assert_eq!(u.day, (2027, 1, 1));
        click(&mut u, Hit::Turn(-1));
        assert_eq!(u.day, (2026, 12, 1));
        click(&mut u, Hit::Day(31));
        assert_eq!(u.day, (2026, 12, 31));
        u.key(Key::Right);
        assert_eq!(u.day, (2027, 1, 1));
        u.wheel(false);
        assert_eq!(u.day, (2027, 2, 1));
        click(&mut u, Hit::Today);
        assert_eq!(u.day, (2027, 1, 1));
        // Every month fits, the longest ones too
        for _ in 0..40 {
            let p = u.plan();
            for (r, _) in p.hits.iter().filter(|h| matches!(h.1, Hit::Day(_))) {
                assert!(r.y + r.h <= p.input_y && r.x + r.w <= p.w - 16.0);
            }
            u.key(Key::Down);
            u.draw().unwrap();
            u.wheel(false);
        }
        say(&mut u, "note");
        assert_eq!(u.rows()[0].name, "notepad");
        u.key(Key::Esc);
        assert!(u.is_open());
        assert_eq!(click(&mut u, Hit::Clock), [Act::Focus]);
        assert_eq!(click(&mut u, Hit::Clock), [Act::Unfocus(true)]);
    }

    #[test]
    fn put_anywhere() {
        let mut u = ui();
        u.now = Now { year: 2027, month: 1, day: 30, weekday: 6, hour: 12, minute: 59 };
        let take = |u: &mut Ui, h: Hit| {
            let (x, y) = spot(u, h);
            assert!(u.grab(x + 3.0, y));
        };
        // The part under the mouse stays under the mouse.
        let under = |u: &Ui| u.plan().along + u.plan().bar.x + u.grip_at(Hit::Clock) + 3.0;
        take(&mut u, Hit::Clock);
        for x in [700.0, 1300.0, 1500.5] {
            assert!(u.haul(x, 1020.0));
            assert!((under(&u) - x).abs() <= 1.0, "{} {x}", under(&u));
            assert_eq!(u.cfg.edge, Edge::Bottom);
        }
        // Into the corners, without jumping to the side
        for (x, s) in [(1919.0, 1.0), (0.0, 0.0)] {
            u.haul(x, 1030.0);
            assert_eq!((u.cfg.edge, u.cfg.spot), (Edge::Bottom, s));
            let p = u.plan();
            assert_eq!(if s == 0.0 { p.along } else { 1920.0 - p.along - p.w }, EDGE);
        }
        // Up along the side, and to the right one
        u.haul(5.0, 500.0);
        assert_eq!(u.cfg.edge, Edge::Left);
        assert!((u.plan().along + u.plan().bar.y + u.grip_at(Hit::Clock) - 500.0).abs() <= 1.0);
        u.haul(1900.0, 700.0);
        assert_eq!(u.cfg.edge, Edge::Right);
        // Near the middle it finds the middle.
        u.haul(1900.0, 520.0 - u.plan().bar.h / 2.0 + u.grip_at(Hit::Clock) + 7.0);
        assert_eq!(u.cfg.spot, 0.5);
        assert!(!u.haul(1900.0, 520.0 - u.plan().bar.h / 2.0 + u.grip_at(Hit::Clock) + 8.0));
    }

    #[test]
    fn every_edge() {
        for (e, at) in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right].into_iter().flat_map(|e| [0.0, 0.2, 0.5, 1.0].map(|s| (e, s))) {
            let mut u = ui();
            u.cfg.spot = at;
            u.area = (1280.0, 680.0);
            u.set_edge(e);
            u.cfg.show = 1;
            u.music = Some(song());
            u.pc = Pc { cpu: Some(1), battery: Some((82, false, None)), volume: Some((50, false)), bright: Some(5), ..Default::default() };
            u.wins = vec![win(7, "C:\\b.exe"), win(8, "C:\\b.exe")];
            u.now = Now { year: 2027, month: 1, day: 30, weekday: 6, hour: 12, minute: 59 };
            // Everything is inside the window, and nothing lies on something else.
            let check = |u: &Ui, what: &str| {
                let p = u.plan();
                let (size, long) = if u.side() { (p.h, 680.0) } else { (p.w, 1280.0) };
                assert!(p.along >= 0.0 && p.along + size <= long, "{e:?} {at} {what} {} {size}", p.along);
                for (i, a) in p.hits.iter().enumerate() {
                    let r = a.0;
                    assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= p.w && r.y + r.h <= p.h, "{e:?} {what} {:?}", a.1);
                    for b in &p.hits[i + 1..] {
                        let q = b.0;
                        assert!(r.x + r.w <= q.x + 0.6 || q.x + q.w <= r.x + 0.6 || r.y + r.h <= q.y + 0.6 || q.y + q.h <= r.y + 0.6, "{e:?} {what} {:?} {:?}", a.1, b.1);
                    }
                }
                u.draw().unwrap();
            };
            // The dock must not move when something opens next to it. It is measured from the middle and from its edge.
            let place = |u: &Ui| {
                let (p, b) = (u.plan(), u.plan().bar);
                match e {
                    Edge::Bottom => (p.h - b.y, 0.0),
                    Edge::Top => (b.y, 0.0),
                    Edge::Left => (b.x, p.along + b.y),
                    Edge::Right => (p.w - b.x, p.along + b.y),
                }
            };
            let rest = place(&u);
            check(&u, "rest");
            let (x, y) = spot(&u, Hit::Pin(1));
            u.mouse(x, y);
            assert!(u.plan().tip.is_some());
            check(&u, "tip");
            assert_eq!(place(&u), rest);
            let (x, y) = spot(&u, Hit::Pin(1));
            u.right(x, y);
            check(&u, "menu");
            assert_eq!(place(&u), rest);
            assert_eq!(click(&mut u, Hit::Menu(1)), [Act::Front(8)]);
            // Previews, from one to more than fit
            let dock = |u: &Ui| {
                let p = u.plan();
                (p.along + if u.side() { p.bar.y } else { p.bar.x }, p.bar.w, p.bar.h)
            };
            let old = (u.wins.clone(), dock(&u));
            for n in [1, 2, 5, 9, 60] {
                u.wins = (0..n).map(|i| win(i, "C:\\b.exe")).collect();
                stay(&mut u, Hit::Pin(1), 500.0);
                check(&u, &format!("{n} previews"));
                assert_eq!((place(&u), dock(&u)), (rest, old.1), "{n} previews");
                let p = u.plan();
                assert!(p.w <= 1280.0 && p.h <= 680.0, "{e:?} {n} {} {}", p.w, p.h);
                assert!(u.views().len() == n as usize || n > 9);
                assert_eq!(click(&mut u, Hit::View(0)), [Act::Front(0)]);
            }
            u.wins = old.0;
            for page in [Page::Windows, Page::Clock, Page::Music, Page::Pc, Page::Settings, Page::Help] {
                u.show_page(page);
                for _ in 0..12 {
                    u.tick(16.0);
                    u.draw().unwrap();
                }
                check(&u, &format!("{page:?}"));
                assert_eq!(place(&u), rest, "{page:?}");
            }
            u.show_page(Page::Music);
            assert_eq!(click(&mut u, Hit::Bar), [Act::Music(Player::Seek(111.0))]);
            u.lost();
            // Icons are moved along the dock.
            let (x, y) = spot(&u, Hit::Pin(0));
            u.press(x, y);
            let (x, y) = spot(&u, Hit::Pin(2));
            u.mouse(x, y);
            assert_eq!(u.release(x, y), [Act::Save]);
            assert_eq!(u.pins, ["br", "vs", "ex"]);
            // It can be held by the clock, not by an icon.
            let (x, y) = spot(&u, Hit::Clock);
            assert!(u.grab(x, y));
            let (x, y) = spot(&u, Hit::Pin(0));
            assert!(!u.grab(x, y));
            u.pins.clear();
            u.ghost = true;
            check(&u, "empty");
            u.ghost = false;
            u.pins.push("br".into());
            u.leave();
            for _ in 0..3 {
                u.tick(3000.0);
            }
            assert!(u.is_hidden());
            check(&u, "hidden");
        }
    }

    #[test]
    fn learns_what_is_used() {
        let mut u = ui();
        u.apps.push(App { id: "nl".into(), name: "Note List".into(), target: "C:\\l.exe".into() });
        let first = |u: &mut Ui, q: &str| {
            u.show();
            say(u, q);
            u.rows()[0].name.clone()
        };
        assert_eq!(first(&mut u, "note"), "notepad");
        u.key(Key::Down);
        u.key(Key::Enter);
        assert_eq!(first(&mut u, "note"), "note list");
        for _ in 0..2 {
            first(&mut u, "notepad");
            u.key(Key::Enter);
        }
        assert_eq!(first(&mut u, "note"), "notepad");
        assert_eq!(first(&mut u, "/"), "/add");
        first(&mut u, "/light");
        u.key(Key::Enter);
        first(&mut u, "/dark");
        u.key(Key::Enter);
        assert!(["/light", "/dark"].contains(&first(&mut u, "/").as_str()));
        for _ in 0..200 {
            u.uses("x");
        }
        assert_eq!(u.used.len(), 1);
    }

    #[test]
    fn first_start_and_dropped_apps() {
        let mut u = ui();
        assert_eq!(u.welcome(), [Act::Focus]);
        assert_eq!(u.page, Page::Help);
        for id in ["NP", "np", "nothing"] {
            u.drop_app(id);
        }
        assert_eq!(u.pins[3..], ["np"]);
        assert!(u.rows().iter().all(|r| r.act != Do::Follow));
    }

    #[test]
    fn the_timer() {
        let mut u = ui();
        u.pass(1000);
        u.show();
        say(&mut u, "/timer 20");
        assert!(u.key(Key::Enter).is_empty());
        assert_eq!(u.dock_text().1, "20:00");
        assert!(u.pass(1001).is_empty());
        assert_eq!(u.dock_text().1, "19:59");
        assert_eq!(u.rows()[0].name, "timer 19:59");
        u.lost();
        u.leave();
        for _ in 0..4 {
            u.tick(3000.0);
        }
        assert!(u.is_hidden());
        assert_eq!(u.pass(2205), [Act::Alarm]); // the pc slept a little
        assert!(u.pass(2206).is_empty());
        assert_eq!(u.pass(2209), [Act::Alarm]);
        assert!(u.pass(2230).is_empty());
        u.tick(3000.0);
        assert!(!u.is_hidden() && u.dock_text().1 == "time's up");
        u.draw().unwrap();
        assert!(click(&mut u, Hit::Clock).is_empty());
        assert!(u.up.is_none() && !u.is_open());
        click(&mut u, Hit::Clock);
        u.tick(500.0);
        click(&mut u, Hit::Timer(5));
        assert_eq!(u.left(), "5:00");
        u.draw().unwrap();
        click(&mut u, Hit::Stop);
        assert!(u.timer.is_none());
        for bad in ["/timer 0", "/timer 9999", "/timer x"] {
            u.show();
            say(&mut u, bad);
            u.key(Key::Enter);
            assert!(u.timer.is_none(), "{bad}");
        }
    }

    #[test]
    fn notes() {
        let mut u = ui();
        u.show();
        say(&mut u, "/note Buy milk");
        assert_eq!(u.key(Key::Enter), [Act::Save]);
        say(&mut u, "call Ana");
        assert_eq!(u.key(Key::Enter), [Act::Save]);
        assert_eq!(u.notes, ["call Ana", "Buy milk"]);
        assert_eq!(u.key(Key::Enter), [Act::Copy("call Ana".into())]);
        u.key(Key::Down);
        assert_eq!(u.key(Key::Del), [Act::Save]);
        assert_eq!(u.notes, ["call Ana"]);
        u.tick(500.0);
        let (x, y) = spot(&u, Hit::Row(0));
        assert_eq!(u.right(x, y), [Act::Save]);
        assert!(u.notes.is_empty());
        assert!(u.key(Key::Del).is_empty());
        u.draw().unwrap();
        // Half a note is not lost with the page, and Del in it takes a letter
        say(&mut u, "ab");
        u.key(Key::Home);
        assert!(u.key(Key::Del).is_empty());
        assert_eq!(u.typed(), "b");
    }

    #[test]
    fn copies() {
        let mut u = ui();
        let text = |t: &str| Clip { text: t.into(), ..Default::default() };
        for t in ["one", "https://a.b/c", "one", "  ", "two\nlines"] {
            u.copied(text(t));
        }
        for i in 0..5 {
            u.copied(Clip { pic: Some(Arc::new(vec![i])), size: (1280, 720), ..Default::default() });
        }
        assert_eq!(u.clips.len(), 6);
        u.show();
        say(&mut u, "/clip");
        u.key(Key::Enter);
        let names: Vec<_> = u.rows().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["picture", "picture", "picture", "text", "text", "link", "forget all"]);
        assert_eq!(u.rows()[3].note, "two lines");
        say(&mut u, "a.b");
        assert_eq!(u.rows().len(), 1);
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(true), Act::Paste(text("https://a.b/c"))]);
        u.show_page(Page::Clips);
        u.key(Key::Del);
        assert_eq!(u.clips.len(), 5);
        u.key(Key::Up);
        u.key(Key::Enter);
        assert!(u.clips.is_empty());
        u.draw().unwrap();
        u.cfg.copies = false;
        u.copied(text("secret"));
        assert!(u.clips.is_empty());
    }

    #[test]
    fn files_in_the_search() {
        let mut u = ui();
        u.show();
        say(&mut u, "not");
        u.set_files(Arc::new(vec![File::new("C:\\u\\Docs\\My Notes.md".into()), File::new("C:\\u\\Docs\\x.md".into())]));
        let names: Vec<_> = u.rows().into_iter().map(|r| (r.name, r.note)).collect();
        assert_eq!(names[..2], [("notepad".into(), "app".into()), ("My Notes.md".into(), "Docs".into())]);
        u.key(Key::Down);
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(false), Act::Open("C:\\u\\Docs\\My Notes.md".into())]);
        u.show();
        assert!(u.found.is_empty());
    }

    #[test]
    fn a_date_finds_files_too() {
        let mut u = ui();
        u.show();
        u.set_files(Arc::new(vec![File::new("C:\\u\\Docs\\2027-01-15 report.pdf".into()), File::new("C:\\u\\Docs\\x.md".into())]));
        say(&mut u, "2027-01-15");
        let names: Vec<_> = u.rows().into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["= 2,011", "2027-01-15 report.pdf", "search web"]);
        u.key(Key::Down);
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(false), Act::Open("C:\\u\\Docs\\2027-01-15 report.pdf".into())]);
    }

    #[test]
    fn app_sets() {
        let mut u = ui();
        u.apps.push(App { id: "spot".into(), name: "Spotify".into(), target: String::new() });
        u.show();
        say(&mut u, "/play");
        assert_eq!(u.key(Key::Enter), [Act::Save]);
        assert_eq!((u.cfg.profile, u.pins.clone()), (2, vec!["spot".to_string()]));
        u.pins.push("np".into());
        for (c, n) in [("/work", 3), ("/play", 2), ("/play", 2)] {
            say(&mut u, c);
            u.key(Key::Enter);
            assert_eq!(u.pins.len(), n);
        }
        u.pins.clear();
        u.draw().unwrap();
    }

    #[test]
    fn numbers_and_switches() {
        let mut u = ui();
        u.show();
        say(&mut u, "/vol 40");
        assert!(u.watching().1);
        assert_eq!(u.key(Key::Enter), [Act::Volume(40)]);
        say(&mut u, "/bright 900");
        assert_eq!(u.key(Key::Enter), [Act::Bright(100)]);
        say(&mut u, "/wifi");
        assert!(u.key(Key::Enter).is_empty()); // none here
        u.pc.wifi = Some(true);
        assert_eq!(u.key(Key::Enter), [Act::Wifi(false)]);
        say(&mut u, "/shot");
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(true), Act::Shot]);
        u.pc.bright = Some(50);
        u.pc.bluetooth = Some(true);
        u.show_page(Page::Pc);
        assert_eq!(u.key(Key::Right), [Act::Bright(55)]);
        let bt = u.rows().len() - 1;
        u.at = bt;
        assert_eq!(u.key(Key::Enter), [Act::Bluetooth(false)]);
        assert!(u.is_open() && u.page == Page::Pc);
    }

    #[test]
    fn small_screens_and_dragging() {
        let mut u = ui();
        u.room = 400.0;
        u.show();
        say(&mut u, "/");
        assert_eq!(u.rows().len(), FIRST.len() + 1);
        u.key(Key::Up);
        assert!(u.key(Key::Enter).is_empty()); // more
        assert!(u.rows().len() > 20);
        u.at = 0;
        u.top = 0;
        u.tick(500.0);
        assert!(u.size().1 <= 400.0);
        u.key(Key::Up);
        assert_eq!(u.top + u.most(), u.rows().len());
        u.lost();
        let w = u.size().0;
        u.ghost = true;
        assert_eq!(u.size().0, w + 40.0);
        u.draw().unwrap();
        u.cfg.look = 2;
        assert!(u.missing().is_empty());
        u.pins.push("gone".into());
        u.draw().unwrap();
    }

    #[test]
    fn the_player() {
        let mut u = ui();
        assert!(!u.plan().hits.iter().any(|h| h.1 == Hit::Music));
        let w = u.size().0;
        u.music = Some(song());
        assert_eq!(u.size().0, w + CHIP);
        assert_eq!(click(&mut u, Hit::Music), [Act::Focus]);
        u.tick(500.0);
        assert_eq!(u.watching(), (true, false, true, false));
        assert_eq!(click(&mut u, Hit::Play(Player::Next)), [Act::Music(Player::Next)]);
        assert_eq!(click(&mut u, Hit::Play(Player::Toggle)), [Act::Music(Player::Toggle)]);
        assert!(!u.music.as_ref().unwrap().playing);
        assert_eq!(click(&mut u, Hit::Bar), [Act::Music(Player::Seek(111.0))]);
        assert_eq!(u.key(Key::Left), [Act::Music(Player::Back)]);
        assert_eq!(u.key(Key::Enter), [Act::Music(Player::Toggle)]);
        u.draw().unwrap();
        u.music = None;
        assert!(u.key(Key::Enter).is_empty());
        u.draw().unwrap();
        u.key(Key::Esc);
        u.music = Some(song());
        assert_eq!(u.rows()[0].name, "slow harbor");
        u.key(Key::Enter);
        assert_eq!(u.page, Page::Music);
    }

    #[test]
    fn the_pc() {
        let mut u = ui();
        u.cfg.show = 1;
        u.pc = Pc { cpu: Some(12), memory: Some((7600, 16300)), disk: Some((180, 476)), battery: Some((82, false, Some(190))), volume: Some((60, false)), net: Some(("home".into(), true)), wifi: Some(true), bluetooth: Some(false), bright: Some(80) };
        assert_eq!(click(&mut u, Hit::Pc), [Act::Focus]);
        u.tick(500.0);
        assert_eq!(u.watching(), (false, true, true, true));
        let v = u.rows().iter().position(|r| r.name == "volume").unwrap();
        assert!(u.rows().iter().all(|r| fit(&r.note, FONT, OPEN_W - 349.0) == r.note));
        let (_, y) = spot(&u, Hit::Row(v));
        u.mouse(BAR.0 + BAR.1 / 4.0, y);
        assert_eq!(u.release(BAR.0 + BAR.1 / 4.0, y), [Act::Volume(25)]);
        assert_eq!(u.wheel(true), [Act::Volume(29)]);
        assert_eq!(u.key(Key::Right), [Act::Volume(34)]);
        u.pc.volume = Some((2, true));
        assert_eq!(u.key(Key::Left), [Act::Volume(0)]);
        u.pc = Pc::default();
        u.key(Key::Up);
        u.key(Key::Enter);
        u.draw().unwrap();
        u.lost();
        u.leave();
        for _ in 0..3 {
            u.tick(5000.0);
        }
        assert_eq!(u.watching(), (false, false, false, false));
    }

    #[test]
    fn clicking_an_app() {
        let mut u = ui();
        assert_eq!(click(&mut u, Hit::Pin(1)), [Act::Open("br".into())]);
        u.wins = vec![win(7, "c:\\B.exe")];
        assert_eq!(click(&mut u, Hit::Pin(1)), [Act::Front(7)]);
        u.front = 7;
        assert_eq!(click(&mut u, Hit::Pin(1)), [Act::Minimize(7)]);
        u.wins = vec![win(7, "C:\\b.exe"), win(8, "C:\\b.exe"), win(9, "C:\\b.exe")];
        assert_eq!(click(&mut u, Hit::Pin(1)), [Act::Front(9)]);
    }

    #[test]
    fn previews() {
        let mut u = ui();
        u.wins = vec![win(7, "C:\\b.exe"), win(8, "C:\\b.exe"), win(5, "C:\\c.exe")];
        // Passing over an icon shows only its name.
        stay(&mut u, Hit::Pin(1), 300.0);
        assert!(u.views().is_empty() && u.waiting() && u.tip().is_some());
        u.tick(150.0);
        assert_eq!(u.views().iter().map(|v| v.0).collect::<Vec<_>>(), [7, 8]);
        assert!(!u.waiting());
        assert_eq!(click(&mut u, Hit::View(1)), [Act::Front(8)]);
        assert!(u.views().is_empty());
        // Another icon shows its own, but not when the mouse only crosses it on the way to a picture.
        stay(&mut u, Hit::Pin(1), 500.0);
        stay(&mut u, Hit::Pin(2), 100.0);
        stay(&mut u, Hit::View(0), 900.0);
        assert_eq!(u.views().len(), 2);
        stay(&mut u, Hit::Pin(2), 250.0);
        assert_eq!(u.views()[0].0, 5);
        // An app that is not open has none.
        stay(&mut u, Hit::Pin(0), 250.0);
        assert!(u.views().is_empty() && u.menu.is_none());
        // The x closes one, and the rest stays until the last is gone.
        stay(&mut u, Hit::Pin(1), 500.0);
        assert_eq!(click(&mut u, Hit::Shut(0)), [Act::Close(vec![7])]);
        u.wins.remove(0);
        u.tick(15.0);
        assert_eq!(u.views().len(), 1);
        u.wins.remove(0);
        assert!(u.views().is_empty());
        u.draw().unwrap();
        u.tick(15.0);
        assert!(u.menu.is_none());
        // Left alone they go away.
        stay(&mut u, Hit::Pin(2), 500.0);
        assert!(!u.views().is_empty());
        u.leave();
        u.tick(800.0);
        assert!(u.views().is_empty());
        // A click works at once, and they do not come back until the mouse was somewhere else.
        stay(&mut u, Hit::Pin(2), 500.0);
        assert_eq!(click(&mut u, Hit::Pin(2)), [Act::Front(5)]);
        u.tick(5000.0);
        assert!(u.views().is_empty() && !u.waiting());
        u.leave();
        stay(&mut u, Hit::Pin(2), 500.0);
        assert!(!u.views().is_empty());
        // The rest of the dock works while they show: a click, a right click, and taking hold of it.
        assert_eq!(click(&mut u, Hit::Prompt), [Act::Focus]);
        u.lost();
        stay(&mut u, Hit::Pin(2), 500.0);
        let (x, y) = spot(&u, Hit::Clock);
        assert!(u.grab(x, y) && u.menu.is_none());
        u.leave();
        stay(&mut u, Hit::Pin(2), 500.0);
        let (x, y) = spot(&u, Hit::Pin(2));
        u.right(x, y);
        u.tick(5000.0);
        assert!(matches!(u.menu, Some(Menu::App(_))));
    }

    #[test]
    fn finding_and_opening() {
        let mut u = ui();
        assert_eq!(click(&mut u, Hit::Prompt), [Act::Focus]);
        u.tick(500.0);
        say(&mut u, "note");
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(false), Act::Open("np".into())]);
        assert!(!u.is_open());
        u.show();
        u.wins = vec![win(3, "C:\\n.exe")];
        u.front = 3;
        say(&mut u, "note");
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(false), Act::Front(3)]);
        u.show();
        say(&mut u, "zebra facts");
        assert_eq!(u.key(Key::Enter), [Act::Unfocus(false), Act::Web("zebra facts".into())]);
    }

    #[test]
    fn sums_and_commands() {
        let mut u = ui();
        u.show();
        say(&mut u, "1250*12+300");
        assert_eq!(u.key(Key::Enter), [Act::Copy("15,300".into())]);
        u.key(Key::Esc);
        assert!(u.is_open());
        say(&mut u, "/li");
        assert_eq!(u.key(Key::Enter), [Act::Save]);
        assert!(!u.cfg.dark);
        say(&mut u, "/pin note");
        assert_eq!(u.key(Key::Enter), [Act::Save]);
        assert_eq!(u.pins.len(), 4);
        say(&mut u, "/pin note");
        u.key(Key::Enter);
        assert_eq!(u.pins.len(), 3);
        say(&mut u, "/pin zzz");
        assert!(u.key(Key::Enter).is_empty());
        u.key(Key::Esc);
        assert_eq!(u.key(Key::Esc), [Act::Unfocus(true)]);
    }

    #[test]
    fn settings() {
        let mut u = ui();
        u.screens = 2;
        u.show();
        say(&mut u, "/set");
        u.key(Key::Enter);
        for _ in 0..13 {
            let r = u.rows()[u.at].name.clone();
            if r == "shortcut" {
                u.key = "alt+space".into();
                assert_eq!(u.key(Key::Enter), [Act::Hotkey(HOTKEYS[1].into())]);
            } else if r != "start with pc" {
                assert_eq!(u.key(Key::Enter), [Act::Save], "{r}");
            } else {
                assert_eq!(u.key(Key::Enter), [Act::Startup(true)]);
            }
            u.key(Key::Down);
        }
        let c = Config::default();
        assert_eq!(u.cfg, Config { dark: !c.dark, accent: 1, look: 1, size: 2, hide: false, h24: true, date: false, show: 1, copies: false, profile: 0, follow: false, edge: Edge::Left, spot: 0.5, hotkey: c.hotkey });
        assert!(u.key(Key::Enter).is_empty()); // done
        assert!(u.page != Page::Settings);
    }

    #[test]
    fn menu() {
        let mut u = ui();
        u.wins = vec![win(7, "C:\\b.exe"), win(8, "C:\\b.exe")];
        let (x, y) = spot(&u, Hit::Pin(1));
        u.right(x, y);
        let names: Vec<_> = u.menu_items().into_iter().map(|m| m.0).collect();
        assert_eq!(names, ["w7", "w8", "new window", "remove from dock", "close all"]);
        assert_eq!(click(&mut u, Hit::Menu(4)), [Act::Close(vec![7, 8])]);
        let (x, y) = spot(&u, Hit::Pin(1));
        u.right(x, y);
        assert_eq!(click(&mut u, Hit::Menu(3)), [Act::Save]);
        assert_eq!(u.pins, ["ex", "vs"]);
        let (x, y) = spot(&u, Hit::Clock);
        u.right(x, y);
        assert_eq!(click(&mut u, Hit::Menu(4)), [Act::Focus]);
        assert!(u.page == Page::Settings);
    }

    #[test]
    fn hiding() {
        let mut u = ui();
        u.away = 0.0;
        assert!(u.waiting());
        u.tick(400.0);
        assert!(!u.is_hidden());
        u.tick(400.0);
        assert!(u.is_hidden() && !u.waiting());
        assert_eq!(u.size(), FACE);
        u.mouse(60.0, 10.0);
        u.tick(DWELL_MS);
        assert!(u.is_hidden() && u.waiting());
        u.tick(16.0);
        assert!(!u.is_hidden());
        u.show();
        u.leave();
        u.tick(5000.0);
        assert!(!u.is_hidden()); // not while the box is open
    }

    #[test]
    fn moving_an_icon() {
        let mut u = ui();
        let (x, y) = spot(&u, Hit::Pin(0));
        let (x2, _) = spot(&u, Hit::Pin(2));
        u.press(x, y);
        u.mouse(x + 2.0, y);
        assert_eq!(u.pins[0], "ex");
        u.mouse(x2, y);
        assert_eq!(u.release(x2, y), [Act::Save]);
        assert_eq!(u.pins, ["br", "vs", "ex"]);
    }

    #[test]
    fn long_lists_and_text() {
        let mut u = ui();
        u.wins = (0..25).map(|i| win(i, "C:\\b.exe")).collect();
        u.show();
        u.tick(500.0);
        u.key(Key::Up);
        assert_eq!((u.at, u.top), (24, 13));
        u.key(Key::Down);
        assert_eq!((u.at, u.top), (0, 0));
        (0..30).for_each(|_| drop(u.wheel(false)));
        assert_eq!(u.at, 24);
        u.wins.truncate(2); // windows close while the list is open
        u.key(Key::Enter);
        u.show();
        u.paste(&"long ".repeat(100));
        assert_eq!(u.text.len(), 200);
        u.key(Key::Home);
        u.key(Key::Del);
        u.key(Key::Right);
        u.key(Key::Back);
        assert_eq!(u.text.len(), 198);
        for s in [1.0, 1.25, 1.5, 2.0] {
            u.scale = s;
            assert!(u.draw().is_some());
        }
    }

    #[test]
    fn dropping_a_file() {
        let mut u = ui();
        u.drop_file("C:\\N.EXE", "");
        assert_eq!(u.pins.last().unwrap(), "np");
        u.drop_file("D:\\my game.lnk", "D:\\game\\run.exe");
        assert_eq!(u.app(&u.pins[4]).name, "my game");
        u.drop_file("D:\\my game.lnk", "D:\\game\\run.exe");
        assert_eq!(u.pins.len(), 5);
        // Shortcuts to known apps, by name and by what they point to
        u.pins.clear();
        u.drop_file("C:\\Desktop\\Notepad - Shortcut.lnk", "");
        u.drop_file("C:\\Desktop\\my browser.lnk", "c:\\B.exe");
        assert_eq!(u.pins, ["np", "br"]);
    }
}
