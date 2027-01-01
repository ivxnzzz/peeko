//! Draws Peeko in different states into one picture per state, to look at it without Windows.
//! cargo run --example shots -- <folder with name_px.png icons> <folder for the pictures>
use peeko::{apps::*, config::*, draw::Pic, live::*, ui::*};
use std::{fs::File, io::BufWriter};

fn load(dir: &str, id: &str, px: u32) -> Option<Pic> {
    let d = png::Decoder::new(File::open(format!("{dir}/{id}_{px}.png")).ok()?);
    let mut r = d.read_info().ok()?;
    let mut b = vec![0; r.output_buffer_size()];
    r.next_frame(&mut b).ok()?;
    for p in b.chunks_exact_mut(4) {
        for i in 0..3 {
            p[i] = (p[i] as u32 * p[3] as u32 / 255) as u8;
        }
    }
    Pic::new(px, px, b)
}

fn song(art: Option<Pic>) -> Music {
    Music { title: "Slow Harbor".into(), artist: "Low Tide Radio".into(), app: "music".into(), playing: true, pos: 84, len: 222, seek: true, art: art.map(std::sync::Arc::new) }
}

fn art() -> Pic {
    let d = (0..180u32 * 180).flat_map(|i| [(i % 180) as u8, (i / 180) as u8, 160, 255]).collect();
    Pic::new(180, 180, d).unwrap()
}

fn pc() -> Pc {
    Pc { cpu: Some(12), memory: Some((7600, 16300)), disk: Some((180, 476)), battery: Some((82, false, Some(190))), volume: Some((60, false)), net: Some(("home".into(), true)), wifi: Some(true), bluetooth: Some(false), bright: Some(80) }
}

fn type_in(u: &mut Ui, t: &str) {
    u.show();
    t.chars().for_each(|c| u.char(c));
    u.key(Key::Enter);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let app = |i: &str, n: &str| App { id: i.into(), name: n.into(), target: format!("C:\\{i}.exe") };
    let w = |h, t: &str, e: &str| Win { hwnd: h, title: t.into(), exe: format!("C:\\{e}.exe"), id: String::new() };
    let make = |s: f32, set: &dyn Fn(&mut Ui)| {
        let mut u = Ui::new(Config::default(), ["files", "browser", "editor", "terminal", "settings"].map(String::from).to_vec());
        u.apps = vec![app("files", "File Explorer"), app("browser", "Google Chrome"), app("editor", "Visual Studio Code"), app("terminal", "Terminal"), app("settings", "Settings"), app("notes", "Notepad"), app("music", "Spotify"), app("sheets", "Excel")];
        u.wins = vec![w(1, "main.rs - peeko - Visual Studio Code", "editor"), w(2, "Downloads", "files"), w(3, "Documents", "files")];
        u.now = Now { year: 2027, month: 1, day: 1, weekday: 5, hour: 1, minute: 40 };
        (u.scale, u.calm) = (s, true);
        set(&mut u);
        if u.calm {
            u.tick(1.0);
            u.tick(4000.0);
            u.tick(4000.0);
        }
        for (id, px) in u.missing() {
            let p = load(&a[1], &id, px);
            u.icons.insert((id, px), p);
        }
        u
    };
    let ty = |u: &mut Ui, t: &str| {
        u.show();
        t.chars().for_each(|c| u.char(c));
    };
    let list: Vec<(&str, f32, Box<dyn Fn(&mut Ui)>)> = vec![
        ("rest", 1.0, Box::new(|u| u.cfg.hide = false)),
        ("rest150", 1.5, Box::new(|u| u.cfg.hide = false)),
        ("hover", 1.0, Box::new(|u| { u.mouse(70.0, 20.0); })),
        ("menu", 1.0, Box::new(|u| { u.mouse(200.0, 2.0); u.right(20.0, 20.0); })),
        ("views", 1.0, Box::new(|u| { u.mouse(20.0, 20.0); u.tick(1000.0); u.mouse(204.0, 40.0); })),
        ("hidden", 1.0, Box::new(|_| {})),
        ("hidden200", 2.0, Box::new(|_| {})),
        ("open", 1.0, Box::new(|u| { u.show(); })),
        ("search", 1.0, Box::new(move |u| ty(u, "no"))),
        ("add", 1.0, Box::new(move |u| { ty(u, "/add"); u.key(Key::Enter); u.key(Key::Down); })),
        ("coffee", 1.5, Box::new(move |u| ty(u, "/coffee"))),
        ("help2", 1.0, Box::new(move |u| { ty(u, "/help"); u.key(Key::Enter); (0..12).for_each(|_| drop(u.key(Key::Down))); })),
        ("help", 1.0, Box::new(move |u| { ty(u, "/help"); u.key(Key::Enter); })),
        ("peekomenu", 1.0, Box::new(|u| { let w = u.size().0; u.mouse(w - 30.0, 20.0); u.right(w - 30.0, 20.0); })),
        ("commands", 1.0, Box::new(move |u| ty(u, "/"))),
        ("sum", 1.25, Box::new(move |u| ty(u, "1250*12+300"))),
        ("settings", 1.0, Box::new(move |u| { ty(u, "/settings"); u.key(Key::Enter); })),
        ("light", 1.5, Box::new(|u| { u.cfg.dark = false; u.show(); })),
        ("half", 2.0, Box::new(|u| { u.calm = false; u.tick(4000.0); u.tick(4000.0); u.tick(4000.0); u.mouse(60.0, 10.0); u.tick(70.0); })),
        ("clock", 1.0, Box::new(move |u| { ty(u, "/clock"); u.key(Key::Enter); })),
        ("clock2", 1.5, Box::new(move |u| { u.cfg.dark = false; ty(u, "/clock"); u.key(Key::Enter); u.key(Key::Down); u.wheel(true); })),
        ("music", 1.0, Box::new(move |u| { u.music = Some(song(None)); ty(u, "/music"); u.key(Key::Enter); })),
        ("music2", 1.5, Box::new(move |u| { u.cfg.show = 1; u.pc = pc(); u.music = Some(song(Some(art()))); ty(u, "/music"); u.key(Key::Enter); })),
        ("nomusic", 1.0, Box::new(move |u| { ty(u, "/music"); u.key(Key::Enter); })),
        ("pc", 1.0, Box::new(move |u| { u.pc = pc(); u.music = Some(song(None)); ty(u, "/pc"); u.key(Key::Enter); for _ in 0..4 { u.key(Key::Down); } })),
        ("dockall", 1.0, Box::new(move |u| { u.cfg.show = 1; u.cfg.hide = false; u.pc = pc(); u.music = Some(song(None)); })),
        ("clip", 1.0, Box::new(|u| {
            let t = |s: &str| Clip { text: s.into(), ..Default::default() };
            u.copied(t("cargo build --release"));
            u.copied(Clip { pic: Some(Default::default()), size: (1280, 720), ..Default::default() });
            u.copied(t("https://github.com/ivxnzzz"));
            u.copied(t("the meeting moved to 3 pm"));
            type_in(u, "/clip");
        })),
        ("note", 1.0, Box::new(|u| { u.notes = ["send resume to maria", "renew domain", "fix icon cache"].map(String::from).to_vec(); type_in(u, "/note"); })),
        ("files", 1.0, Box::new(|u| {
            u.set_files(std::sync::Arc::new(["C:\\u\\Documents\\notes 2026.docx", "C:\\u\\Downloads\\my notes.pdf"].map(|f| peeko::files::File::new(f.into())).to_vec()));
            u.show();
            "note".chars().for_each(|c| u.char(c));
        })),
        ("vol", 1.0, Box::new(|u| { u.pc = pc(); u.show(); "/vol 40".chars().for_each(|c| u.char(c)); })),
        ("timer", 1.0, Box::new(|u| { type_in(u, "/timer 20"); u.pass(7); type_in(u, "/clock"); })),
        ("up", 1.0, Box::new(|u| { type_in(u, "/timer 1"); u.pass(90); u.lost(); })),
        ("ghost", 1.0, Box::new(|u| { u.mouse(150.0, 20.0); u.ghost = true; })),
        ("linelook", 1.0, Box::new(|u| { u.cfg.look = 2; u.cfg.hide = false; u.pins.push("sheets".into()); u.pins.push("music".into()); })),
        ("faint", 1.0, Box::new(|u| { u.pins.push("music".into()); u.apps.retain(|a| a.id != "music"); u.cfg.hide = false; })),
        ("setpage", 1.0, Box::new(|u| { u.key = "alt+space".into(); type_in(u, "/settings"); })),
        ("top", 1.0, Box::new(|u| { u.cfg.edge = Edge::Top; u.cfg.hide = false; })),
        ("topopen", 1.0, Box::new(|u| { u.cfg.edge = Edge::Top; u.show(); })),
        ("tophidden", 1.0, Box::new(|u| u.cfg.edge = Edge::Top)),
        ("toptip", 1.0, Box::new(|u| { u.cfg.edge = Edge::Top; u.cfg.show = 1; u.pc = pc(); u.music = Some(song(None)); let (w, h) = u.size(); let _ = h; if Edge::Top == Edge::Top { u.mouse(70.0, 30.0); } else { u.mouse(if Edge::Top == Edge::Left { 30.0 } else { w - 30.0 }, 70.0); } })),
        ("left", 1.0, Box::new(|u| { u.cfg.edge = Edge::Left; u.cfg.hide = false; })),
        ("leftopen", 1.0, Box::new(|u| { u.cfg.edge = Edge::Left; u.show(); })),
        ("lefthidden", 1.0, Box::new(|u| u.cfg.edge = Edge::Left)),
        ("lefttip", 1.0, Box::new(|u| { u.cfg.edge = Edge::Left; u.cfg.show = 1; u.pc = pc(); u.music = Some(song(None)); let (w, h) = u.size(); let _ = h; if Edge::Left == Edge::Top { u.mouse(70.0, 30.0); } else { u.mouse(if Edge::Left == Edge::Left { 30.0 } else { w - 30.0 }, 70.0); } })),
        ("right", 1.0, Box::new(|u| { u.cfg.edge = Edge::Right; u.cfg.hide = false; })),
        ("rightopen", 1.0, Box::new(|u| { u.cfg.edge = Edge::Right; u.show(); })),
        ("righthidden", 1.0, Box::new(|u| u.cfg.edge = Edge::Right)),
        ("righttip", 1.0, Box::new(|u| { u.cfg.edge = Edge::Right; u.cfg.show = 1; u.pc = pc(); u.music = Some(song(None)); let (w, h) = u.size(); let _ = h; if Edge::Right == Edge::Top { u.mouse(70.0, 30.0); } else { u.mouse(if Edge::Right == Edge::Left { 30.0 } else { w - 30.0 }, 70.0); } })),
        ("corner", 1.0, Box::new(|u| { u.cfg.edge = Edge::Left; u.cfg.spot = 1.0; u.area = (1280.0, 680.0); u.music = Some(song(None)); type_in(u, "/clock"); })),
        ("corner2", 1.0, Box::new(|u| { u.cfg.edge = Edge::Right; u.cfg.spot = 0.0; u.area = (1280.0, 680.0); u.show(); })),
        ("leftmusic", 1.0, Box::new(|u| { u.cfg.edge = Edge::Left; u.music = Some(song(None)); type_in(u, "/music"); })),
        ("empty", 1.0, Box::new(|u| { u.pins.clear(); u.wins.clear(); u.show(); })),
    ];
    for (name, s, set) in list {
        let c = make(s, &*set).draw().unwrap();
        let mut e = png::Encoder::new(BufWriter::new(File::create(format!("{}/{name}.png", a[2])).unwrap()), c.pm.width(), c.pm.height());
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let d: Vec<u8> = c.pm.pixels().iter().flat_map(|p| { let p = p.demultiply(); [p.red(), p.green(), p.blue(), p.alpha()] }).collect();
        e.write_header().unwrap().write_image_data(&d).unwrap();
    }
}
