//! The list of installed apps, finding one by name, and which app a window belongs to.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// What Windows calls it in its apps folder, or a full path for something dropped on the dock.
    pub id: String,
    pub name: String,
    /// The program behind it, when Windows tells.
    pub target: String,
}

/// One open window. `id` is the app id the window gives itself, often empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    pub id: String,
    pub exe: String,
}

pub fn read(text: &str) -> Vec<App> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let (id, name, target) = (p.next()?, p.next()?, p.next().unwrap_or(""));
            (!id.is_empty() && !name.is_empty()).then(|| App { id: id.into(), name: name.into(), target: target.into() })
        })
        .collect()
}

pub fn write(apps: &[App]) -> String {
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    apps.iter().map(|a| format!("{}\t{}\t{}\n", clean(&a.id), clean(&a.name), clean(&a.target))).collect()
}

/// Uninstallers, manuals and web links only get in the way.
pub fn useful(a: &App) -> bool {
    let (n, t) = (a.name.to_lowercase(), a.target.to_lowercase());
    !(n.starts_with("uninstall") || n.ends_with(" uninstall") || n.contains("readme") || n.contains("release notes"))
        && ![".txt", ".chm", ".html", ".htm", ".pdf", ".url", ".rtf"].iter().any(|e| t.ends_with(e))
        && !a.id.to_lowercase().starts_with("http")
}

/// The drawing that fits an app, for the line icons.
pub fn kind(a: &App) -> Option<&'static str> {
    const KINDS: [(&str, &[&str]); 18] = [
        ("calc", &["calculator"]),
        ("folder", &["explorer"]),
        ("editor", &["studio code", "visual studio", "cursor", "sublime", "notepad++", "intellij", "pycharm", "android studio"]),
        ("web", &["chrome", "edge", "firefox", "brave", "opera", "vivaldi", "browser"]),
        ("mail", &["outlook", "mail", "thunderbird"]),
        ("sheets", &["excel", "sheets"]),
        ("calendar", &["calendar"]),
        ("settings", &["settings", "control panel", "task manager"]),
        ("start", &["terminal", "powershell", "command prompt"]),
        ("git", &["git"]),
        ("database", &["sql", "database", "dbeaver"]),
        ("games", &["steam", "game", "xbox", "roblox", "minecraft", "valorant", "riot", "counter-strike"]),
        ("music", &["spotify", "music", "itunes", "audacity"]),
        ("chat", &["discord", "messenger", "telegram", "whatsapp", "slack", "teams", "zoom", "viber", "claude", "chatgpt"]),
        ("videos", &["vlc", "video", "youtube", "netflix", "movies", "media player", "capcut", "obs studio"]),
        ("capture", &["snip", "camera", "capture"]),
        ("notes", &["notepad", "notes", "word", "notion", "onenote", "obsidian"]),
        ("photos", &["photo", "paint", "figma", "canva", "blender"]),
    ];
    let n = a.name.to_lowercase();
    KINDS.iter().find(|k| k.1.iter().any(|w| n.contains(w))).map(|k| k.0)
}

pub fn is_path(id: &str) -> bool {
    id.as_bytes().get(1) == Some(&b':') || id.starts_with("\\\\")
}

/// C:\x\My App.lnk as My App
pub fn stem(path: &str) -> String {
    let f = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match f.rfind('.') {
        Some(i) if i > 0 => f[..i].into(),
        _ => f.into(),
    }
}

/// Lower is better.
fn score(name: &str, q: &str) -> Option<u32> {
    if name.starts_with(q) {
        return Some(0);
    }
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.iter().any(|w| w.starts_with(q)) {
        return Some(1);
    }
    // "vsc" finds Visual Studio Code
    let first: String = words.iter().filter_map(|w| w.chars().next()).collect();
    if q.chars().count() > 1 && first.starts_with(q) {
        return Some(2);
    }
    name.contains(q).then_some(3)
}

/// `weight` is how much an app is used. Those come first, unless the letters are only somewhere inside the name.
pub fn find<'a>(apps: &'a [App], q: &str, most: usize, weight: impl Fn(&str) -> f32) -> Vec<&'a App> {
    let q = q.trim().to_lowercase();
    let mut hits: Vec<_> = apps
        .iter()
        .filter_map(|a| {
            let n = a.name.to_lowercase();
            score(&n, &q).map(|s| (s, n.chars().count(), n, a, if s < 3 { weight(&a.id) } else { 0.0 }))
        })
        .collect();
    hits.sort_by(|a, b| b.4.total_cmp(&a.4).then((a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2))));
    hits.into_iter().take(most).map(|h| h.3).collect()
}

/// Whether this window belongs to the app. A window that names an app we know belongs to that one only,
/// so a web app does not light up the browser it runs in.
pub fn owns(app: &App, w: &Win, known: impl Fn(&str) -> bool) -> bool {
    if !w.id.is_empty() {
        if w.id.eq_ignore_ascii_case(&app.id) {
            return true;
        }
        if known(&w.id) {
            return false;
        }
    }
    let t = if !app.target.is_empty() { &app.target } else if is_path(&app.id) { &app.id } else { return false };
    if w.exe.is_empty() {
        return false;
    }
    let (exe, t) = (w.exe.to_lowercase(), t.to_lowercase());
    // Discord and others start through an updater that sits one folder above the real program.
    exe == t || t.strip_suffix("update.exe").is_some_and(|dir| dir.ends_with('\\') && dir.len() > 3 && exe.starts_with(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_owns_the_program_below_it() {
        let a = App { id: "com.squirrel.Discord.Discord".into(), name: "Discord".into(), target: r"C:\Users\h\AppData\Local\Discord\Update.exe".into() };
        let w = |exe: &str| Win { hwnd: 1, title: "x".into(), id: String::new(), exe: exe.into() };
        assert!(owns(&a, &w(r"C:\Users\h\AppData\Local\Discord\app-1.0.9\Discord.exe"), |_| false));
        assert!(!owns(&a, &w(r"C:\Users\h\AppData\Local\DiscordPTB\app-1\Discord.exe"), |_| false));
        assert!(!owns(&a, &w(r"C:\Windows\notepad.exe"), |_| false));
    }
    fn a(id: &str, name: &str, target: &str) -> App {
        App { id: id.into(), name: name.into(), target: target.into() }
    }
    #[test]
    fn finding() {
        let l = vec![a("1", "Visual Studio Code", ""), a("2", "Notepad", ""), a("3", "OneNote", ""), a("4", "Paint", ""), a("5", "Notepad++", "")];
        let names = |q| find(&l, q, 9, |_| 0.0).iter().map(|a| a.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("note"), ["Notepad", "Notepad++", "OneNote"]);
        assert_eq!(names("vsc"), ["Visual Studio Code"]);
        assert_eq!(names("CODE"), ["Visual Studio Code"]);
        assert!(names("zzz").is_empty());
        assert_eq!(find(&l, "", 2, |_| 0.0).len(), 2);
    }
    #[test]
    fn belonging() {
        let chrome = a("Chrome", "Google Chrome", "C:\\Chrome\\chrome.exe");
        let mail = a("Chrome.mail", "Mail", "C:\\Chrome\\chrome_proxy.exe");
        let known = |i: &str| ["Chrome", "Chrome.mail"].contains(&i);
        let w = |id: &str, exe: &str| Win { id: id.into(), exe: exe.into(), ..Default::default() };
        assert!(owns(&chrome, &w("", "c:\\chrome\\CHROME.exe"), known));
        assert!(owns(&chrome, &w("Chrome.profile2", "C:\\Chrome\\chrome.exe"), known));
        assert!(!owns(&chrome, &w("Chrome.mail", "C:\\Chrome\\chrome.exe"), known));
        assert!(owns(&mail, &w("chrome.MAIL", "C:\\Chrome\\chrome.exe"), known));
        assert!(!owns(&a("x", "X", ""), &w("", ""), known));
        assert!(owns(&a("D:\\t\\my.exe", "my", ""), &w("", "D:\\t\\my.exe"), known));
    }
    #[test]
    fn list() {
        let l = vec![a("i", "n\tx", "t")];
        assert_eq!(read(&write(&l))[0].name, "n x");
        assert_eq!(stem("C:\\x\\My App.lnk"), "My App");
        assert!(!useful(&a("1", "Uninstall Foo", "")));
        assert!(!useful(&a("1", "Foo help", "C:\\a.CHM")));
        assert!(useful(&a("1", "Foo", "C:\\a.exe")));
    }
}
