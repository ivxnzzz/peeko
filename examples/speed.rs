//! How long drawing takes: cargo run --release --example speed
use peeko::{apps::App, config::Config, ui::*};
fn main() {
    let ids: Vec<String> = (0..8).map(|i| format!("app{i}")).collect();
    let mut u = Ui::new(Config::default(), ids);
    u.apps = (0..300).map(|i| App { id: format!("app{i}"), name: format!("Some Application {i}"), target: String::new() }).collect();
    u.wins = (0..12).map(|i| peeko::apps::Win { hwnd: i, title: format!("A window {i}"), id: format!("app{i}"), exe: String::new() }).collect();
    u.set_files(std::sync::Arc::new((0..20000).map(|i| peeko::files::File::new(format!("C:\\u\\Docs\\some file {i}.docx"))).collect()));
    for s in [1.0, 1.5, 2.0] {
        u.scale = s;
        for (name, open, q) in [("dock", false, ""), ("box", true, ""), ("search", true, "some")] {
            u.lost();
            if open {
                u.show();
                q.chars().for_each(|c| u.char(c));
            }
            u.tick(1000.0);
            let t = std::time::Instant::now();
            (0..200).for_each(|_| drop(u.draw()));
            println!("{s}x {name}: {:.2} ms", t.elapsed().as_secs_f64() * 5.0);
        }
    }
    let t = std::time::Instant::now();
    (0..20).for_each(|_| u.char('x'));
    println!("one letter with 20000 files: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
}
