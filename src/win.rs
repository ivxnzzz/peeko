//! The part that talks to Windows. The dock is one small layered window that never takes the keyboard,
//! except while the box is open.
//!
//! Peeko starts itself again for three short jobs, so their memory is free as soon as they are done:
//!   peeko scan           writes the list of installed apps
//!   peeko icons <size>   writes the icons whose ids come in on its input
//!   peeko open <what>    starts an app, a file or a web page
use crate::side::{self, Ask, News, Watch};
use peeko::{
    apps::{self, App, Win},
    config::{self, Config, Edge, HOTKEYS},
    draw::{Pic, Rect4},
    files,
    live::Clip,
    ui::{Act, Key, Now, Ui},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::{EnhancedStorage::*, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{StructuredStorage::*, *},
            DataExchange::*,
            LibraryLoader::GetModuleHandleW,
            Diagnostics::Debug::MessageBeep,
            Memory::*,
            Ole::*,
            Registry::*,
            Shutdown::LockWorkStation,
            SystemInformation::GetLocalTime,
            SystemServices::MODIFIERKEYS_FLAGS,
            Threading::*,
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{PropertiesSystem::*, *},
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: PCWSTR = w!("PeekoDock");
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const QUIET: u32 = 0x0800_0000; // CREATE_NO_WINDOW

const T_MOVE: usize = 1; // while something moves
const T_LOOK: usize = 2; // looks after windows and the clock
const T_SOON: usize = 3; // a window changed, look again in a moment

const T_PASTE: usize = 5; // the window from before has the keyboard again
const T_SHOT: usize = 6; // the box is out of the picture
const T_BEAT: usize = 7; // while a timer runs

const M_SHOW: u32 = WM_APP + 1; // a second Peeko was started
const M_APPS: u32 = WM_APP + 2; // the list of apps is ready
const M_ICONS: u32 = WM_APP + 3; // icons are ready
const M_NEWS: u32 = WM_APP + 4; // something new about the music or the pc
const M_FILES: u32 = WM_APP + 5; // the list of files is ready
const HOT: i32 = 1;

struct Peeko {
    hwnd: HWND,
    ui: Ui,
    shell: u32, // the message that tells about windows
    screen: HMONITOR,
    work: RECT, // the screen without the taskbar
    last: Instant,
    moving: bool,
    tracking: bool,
    fetching: bool, // icons are on their way
    carried: bool,  // something that fits is being dragged over us
    covered: bool, // a game or a film has the whole screen
    back: HWND,    // had the keyboard before the box
    seen: HashMap<(isize, u32), (String, String)>,
    asked: HashSet<(String, u32)>,
    first: bool,
    scanned: Instant,
    side: std::sync::mpsc::Sender<Ask>,
    news: News,
    watch: Watch,
    gave: HWND, // got the keyboard back from the box
    beating: bool,
    beat: u64, // the last second it looked at
    files: Arc<Mutex<Vec<files::File>>>,
    looked: Option<Instant>, // for files
    notes: Vec<String>, // as they are saved
    used: Vec<(String, f32)>,
    drop: Option<IDropTarget>,
    views: Vec<(isize, isize)>, // windows with a live picture, and what Windows calls that picture
    held: Option<(POINT, bool)>, // where the dock was taken hold of, and whether it moved since
}

thread_local!(static P: RefCell<Option<Peeko>> = const { RefCell::new(None) });

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scan") => return scan(),
        Some("icons") => return icons(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(24)),
        Some("open") => return open(&args[1..].join(" ")),
        _ => {}
    }
    if let Err(e) = run() {
        let t = HSTRING::from(format!("Peeko could not start.\n\n{e}"));
        unsafe { MessageBoxW(None, &t, w!("Peeko"), MB_ICONERROR) };
    }
}

// ---------------------------------------------------------------- files

fn dir() -> PathBuf {
    let d = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Peeko");
    let _ = fs::create_dir_all(&d);
    d
}

fn cache() -> PathBuf {
    let d = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Peeko").join("icons");
    let _ = fs::create_dir_all(&d);
    d
}

fn list_file() -> PathBuf {
    cache().with_file_name("apps.txt")
}

fn used_file() -> PathBuf {
    dir().join("used.txt")
}

fn notes_file() -> PathBuf {
    dir().join("notes.txt")
}

/// Each set of apps has its own list.
fn pins_file(set: usize) -> PathBuf {
    dir().join(["pins.txt", "pins-code.txt", "pins-play.txt"][set.min(2)])
}

fn icon_file(id: &str, px: u32) -> PathBuf {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in id.to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    cache().join(format!("{h:016x}-{px}"))
}

/// Written next to it first, so a crash never leaves half a file.
fn save(path: PathBuf, data: &[u8]) {
    let new = path.with_extension("new");
    if fs::write(&new, data).is_ok() {
        let _ = fs::rename(&new, &path);
    }
}

fn read_icon(id: &str, px: u32) -> Option<Pic> {
    let b = fs::read(icon_file(id, px)).ok()?;
    let n = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    Pic::new(n(0)?, n(4)?, b[8..].to_vec())
}

// ---------------------------------------------------------------- the short jobs

fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}

fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

fn scan() {
    com();
    // Icons change with updates, so old ones are fetched again.
    for f in fs::read_dir(cache()).into_iter().flatten().flatten() {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.is_some_and(|t| t.as_secs() > 14 * 86400) {
            let _ = fs::remove_file(f.path());
        }
    }
    let mut out: Vec<App> = vec![];
    let r: Result<()> = (|| unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut one = [None];
            let mut n = 0;
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let (Ok(name), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) else { continue };
            let target = item.cast::<IShellItem2>().and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath)).map(take).unwrap_or_default();
            let a = App { id: take(id), name: take(name), target };
            if apps::useful(&a) {
                out.push(a);
            }
        }
        Ok(())
    })();
    if r.is_ok() && !out.is_empty() {
        out.sort_by_key(|a| a.name.to_lowercase());
        save(list_file(), apps::write(&out).as_bytes());
    }
}

fn icons(px: u32) {
    com();
    let px = px.clamp(8, 512);
    for id in std::io::stdin().lines().map_while(|l| l.ok()) {
        if let Some((w, h, data)) = icon(&id, px) {
            let mut b = Vec::with_capacity(data.len() + 8);
            b.extend(w.to_le_bytes());
            b.extend(h.to_le_bytes());
            b.extend(data);
            save(icon_file(&id, px), &b);
        }
    }
}

fn icon(id: &str, px: u32) -> Option<(u32, u32, Vec<u8>)> {
    let name = if apps::is_path(id) { id.to_string() } else { format!("shell:AppsFolder\\{id}") };
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
        let bmp = f.GetImage(SIZE { cx: px as i32, cy: px as i32 }, SIIGBF_ICONONLY).ok()?;
        let mut b = BITMAP::default();
        let ok = GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void));
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut out = None;
        if ok != 0 && w > 0 && h > 0 && w <= 1024 && h <= 1024 {
            let mut data = vec![0u8; (w * h * 4) as usize];
            let mut bi = header(w, h);
            let dc = CreateCompatibleDC(None);
            let got = GetDIBits(dc, bmp, 0, h as u32, Some(data.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
            let _ = DeleteDC(dc);
            if got == h {
                let solid = data.chunks_exact(4).all(|p| p[3] == 0); // an old icon without transparency
                // The colors should already be multiplied by the transparency. A color above it says they are not.
                let plain = data.chunks_exact(4).any(|p| p[..3].iter().any(|v| *v > p[3]));
                for p in data.chunks_exact_mut(4) {
                    p.swap(0, 2);
                    if solid {
                        p[3] = 255;
                    } else if plain {
                        for i in 0..3 {
                            p[i] = (p[i] as u32 * p[3] as u32 / 255) as u8;
                        }
                    }
                }
                out = Some((w as u32, h as u32, data));
            }
        }
        let _ = DeleteObject(bmp.into());
        out
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    }
}

fn open(what: &str) {
    com();
    let web = what.starts_with("https://") || what == "ms-screenclip:";
    let file = if web || apps::is_path(what) { what.to_string() } else { format!("shell:AppsFolder\\{what}") };
    let file = HSTRING::from(file);
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        let _ = ShellExecuteExW(&mut i);
    }
}

fn me() -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap_or_else(|_| "peeko.exe".into()));
    c.creation_flags(QUIET);
    c
}

fn start(what: &str) {
    // Lets the new program come to the front.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let _ = me().arg("open").arg(what).spawn();
}

/// Runs a job on the side and tells the window when it is done.
fn aside(hwnd: HWND, msg: u32, job: impl FnOnce() + Send + 'static) {
    let to = hwnd.0 as isize;
    std::thread::spawn(move || {
        job();
        unsafe {
            let _ = PostMessageW(Some(HWND(to as *mut c_void)), msg, WPARAM(0), LPARAM(0));
        }
    });
}

fn ask_apps(hwnd: HWND) {
    aside(hwnd, M_APPS, || {
        let _ = me().arg("scan").status();
    });
}

fn ask_icons(hwnd: HWND, px: u32, ids: Vec<String>) {
    aside(hwnd, M_ICONS, move || {
        if let Ok(mut c) = me().arg("icons").arg(px.to_string()).stdin(Stdio::piped()).spawn() {
            if let Some(mut i) = c.stdin.take() {
                let _ = i.write_all(ids.join("\n").as_bytes());
            }
            // One bad icon must not hold up the others for ever.
            let from = Instant::now();
            while matches!(c.try_wait(), Ok(None)) {
                if from.elapsed().as_secs() > 20 {
                    let _ = c.kill();
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
    });
}

// ---------------------------------------------------------------- start

fn run() -> Result<()> {
    unsafe {
        let one = CreateMutexW(None, false, w!("Local\\PeekoIsRunning"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(w) = FindWindowW(CLASS, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(w, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(w), M_SHOW, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Dragging things here needs the larger kind of COM.
        let _ = OleInitialize(None);
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_ACCEPTFILES;
        let hwnd = CreateWindowExW(style, CLASS, w!("Peeko"), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst), None)?;

        let cfg = fs::read_to_string(dir().join("peeko.txt")).ok();
        let cfg = Config::read(cfg.as_deref().unwrap_or(""));
        let pins = fs::read_to_string(pins_file(cfg.profile)).ok();
        let first = pins.is_none();
        let mut ui = Ui::new(cfg, config::read_pins(pins.as_deref().unwrap_or("")));
        ui.apps = apps::read(&fs::read_to_string(list_file()).unwrap_or_default());
        ui.startup = starts();
        ui.browser = browser();
        let notes: Vec<String> = fs::read(notes_file()).map(|b| String::from_utf8_lossy(&b).lines().filter(|l| !l.trim().is_empty()).map(String::from).collect()).unwrap_or_default();
        ui.notes = notes.clone();
        let used = config::read_used(&fs::read_to_string(used_file()).unwrap_or_default());
        ui.used = used.clone();
        for i in 0..3 {
            if i != ui.cfg.profile {
                ui.others[i] = fs::read_to_string(pins_file(i)).ok().map(|t| config::read_pins(&t));
            }
        }
        let to = hwnd.0 as isize;
        let (side, news) = side::start(move || {
            let _ = PostMessageW(Some(HWND(to as *mut c_void)), M_NEWS, WPARAM(0), LPARAM(0));
        });
        let mut p = Peeko {
            hwnd,
            ui,
            shell: RegisterWindowMessageW(w!("SHELLHOOK")),
            screen: HMONITOR::default(),
            work: RECT::default(),
            last: Instant::now(),
            moving: false,
            tracking: false,
            covered: false,
            fetching: false,
            carried: false,
            back: HWND::default(),
            seen: HashMap::new(),
            asked: HashSet::new(),
            first,
            scanned: Instant::now(),
            side,
            news,
            watch: Watch::default(),
            gave: HWND::default(),
            beating: false,
            beat: 0,
            files: Default::default(),
            looked: None,
            notes,
            used,
            drop: None,
            views: vec![],
            held: None,
        };
        p.first_pins();
        p.place();
        p.look();
        let key = p.ui.cfg.hotkey.clone();
        P.set(Some(p));

        let _ = RegisterShellHookWindow(hwnd);
        // Another program may have the shortcut already.
        let works = std::iter::once(key.as_str()).chain(["ctrl+alt+space", "ctrl+shift+space"]).find(|k| hotkey(hwnd, k)).unwrap_or("none").to_string();
        with(|p| p.ui.key = works);
        let _ = AddClipboardFormatListener(hwnd);
        SetTimer(Some(hwnd), T_LOOK, 1500, None);
        let drop: IDropTarget = Target.into();
        if RegisterDragDrop(hwnd, &drop).is_ok() {
            with(|p| p.drop = Some(drop));
        }
        ask_apps(hwnd);
        with(|p| {
            p.wake();
            p.paint();
        });
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        P.set(None);
        OleUninitialize();
        let _ = CloseHandle(one);
    }
    Ok(())
}

/// "alt+space" and the like
fn hotkey(hwnd: HWND, text: &str) -> bool {
    let mut mods = MOD_NOREPEAT;
    let mut key = 0;
    for t in text.split('+').map(str::trim) {
        match t {
            "alt" => mods |= MOD_ALT,
            "ctrl" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "win" => mods |= MOD_WIN,
            "space" => key = VK_SPACE.0 as u32,
            _ if t.len() == 1 => key = t.to_ascii_uppercase().as_bytes()[0] as u32,
            _ => {
                if let Some(n @ 1..=24) = t.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
                    key = VK_F1.0 as u32 + n - 1;
                }
            }
        }
    }
    key != 0 && unsafe { RegisterHotKey(Some(hwnd), HOT, mods, key).is_ok() }
}

fn starts() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Peeko"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

fn set_starts(on: bool) {
    unsafe {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            let v: Vec<u16> = format!("\"{}\"\0", exe.display()).encode_utf16().collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Peeko"), REG_SZ.0, Some(v.as_ptr() as *const c_void), (v.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Peeko"));
        }
    }
}

/// The name Windows has for the default browser, such as ChromeHTML
fn browser() -> String {
    let mut b = [0u16; 128];
    let mut n = size_of_val(&b) as u32;
    let key = w!("Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice");
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("ProgId"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut c_void), Some(&mut n)) };
    if r.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase()
}

/// Runs with the dock, unless it is already busy further up.
fn with<R>(f: impl FnOnce(&mut Peeko) -> R) -> Option<R> {
    P.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

// ---------------------------------------------------------------- open windows

unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
    unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
    true.into()
}

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// What Alt+Tab would show.
fn counts(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !ex.contains(WS_EX_APPWINDOW) && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        cloaked == 0 && GetWindowTextLengthW(h) > 0 && class_of(h) != "Progman"
    }
}

fn title(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// The app id a window or its program gives itself, and the program's path.
fn origin(h: HWND, pid: u32) -> (String, String) {
    if ["CabinetWClass", "ExploreWClass"].contains(&class_of(h).as_str()) {
        return ("Microsoft.Windows.Explorer".into(), String::new());
    }
    unsafe {
        let mut id = SHGetPropertyStoreForWindow::<IPropertyStore>(h)
            .and_then(|s| s.GetValue(&PKEY_AppUserModel_ID))
            .ok()
            .and_then(|v| PropVariantToStringAlloc(&v).ok())
            .map(take)
            .unwrap_or_default();
        let mut exe = String::new();
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut b = [0u16; 1024];
            let mut n = b.len() as u32;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok() {
                exe = String::from_utf16_lossy(&b[..n as usize]);
            }
            if id.is_empty() {
                let mut b = [0u16; 256];
                let mut n = b.len() as u32;
                if GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS {
                    id = String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1).min(255)]);
                }
            }
            let _ = CloseHandle(p);
        }
        (id, exe)
    }
}

impl Peeko {
    /// Reads the open windows, the clock, and whether something covers the screen.
    fn look(&mut self) -> bool {
        let mut all: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        }
        let mut seen = HashMap::new();
        let mut wins = vec![];
        for h in all.into_iter().filter(|h| counts(*h)) {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            let k = (h.0 as isize, pid);
            let o = self.seen.remove(&k).unwrap_or_else(|| origin(h, pid));
            wins.push(Win { hwnd: k.0, title: title(h), id: o.0.clone(), exe: o.1.clone() });
            seen.insert(k, o);
        }
        self.seen = seen;
        let t = unsafe { GetLocalTime() };
        let now = Now { year: t.wYear as i32, month: t.wMonth as u32, day: t.wDay as u32, weekday: t.wDayOfWeek as usize, hour: t.wHour as u32, minute: t.wMinute as u32 };
        let front = unsafe { GetForegroundWindow() };
        self.hop();
        self.cover(front);
        if self.used != self.ui.used {
            self.used = self.ui.used.clone();
            save(used_file(), config::write_used(&self.used).as_bytes());
        }
        let front = front.0 as isize;
        let u = &mut self.ui;
        u.secs = secs();
        let new = u.wins != wins || u.now != now || u.front != front;
        // While the list or the previews are open their order stays, so nothing moves away under the mouse.
        if u.is_open() || !u.views().is_empty() {
            let place = |h: isize| u.wins.iter().position(|w| w.hwnd == h).unwrap_or(usize::MAX);
            wins.sort_by_key(|w| place(w.hwnd));
        }
        u.wins = wins;
        u.now = now;
        u.front = front;
        new
    }

    /// Steps aside for games and films.
    fn cover(&mut self, front: HWND) {
        unsafe {
            let mut r = RECT::default();
            let mut covered = false;
            if front != self.hwnd && !front.is_invalid() && GetWindowRect(front, &mut r).is_ok() {
                let m = info(self.screen).rcMonitor;
                let full = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
                covered = full && !["Progman", "WorkerW", "XamlExplorerHostIslandWindow", "ForegroundStaging"].contains(&class_of(front).as_str());
                // A maximized window also reaches the edges when the taskbar hides itself.
                covered &= !(IsZoomed(front).as_bool() && WINDOW_STYLE(GetWindowLongPtrW(front, GWL_STYLE) as u32).contains(WS_CAPTION));
            }
            if covered != self.covered {
                self.covered = covered;
                let _ = ShowWindow(self.hwnd, if covered { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
        }
    }

    /// The first start pins what nearly everyone uses.
    fn first_pins(&mut self) {
        if !self.first || self.ui.apps.is_empty() {
            return;
        }
        self.first = false;
        self.ui.pins = self.ui.starters(self.ui.cfg.profile);
        self.store();
    }

    fn store(&mut self) {
        save(dir().join("peeko.txt"), self.ui.cfg.write().as_bytes());
        for i in 0..3 {
            if let Some(l) = if i == self.ui.cfg.profile { Some(&self.ui.pins) } else { self.ui.others[i].as_ref() } {
                save(pins_file(i), config::write_pins(l).as_bytes());
            }
        }
        if self.notes != self.ui.notes {
            self.notes = self.ui.notes.clone();
            save(notes_file(), self.notes.iter().map(|n| format!("{n}\r\n")).collect::<String>().as_bytes());
        }
    }

    /// Reads the names in your own folders again, at most once a minute.
    fn look_for_files(&mut self) {
        if self.looked.is_some_and(|t| t.elapsed().as_secs() < 60) {
            return;
        }
        self.looked = Some(Instant::now());
        let all = [&FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Videos, &FOLDERID_Music];
        let from: Vec<PathBuf> = all.iter().filter_map(|f| unsafe { SHGetKnownFolderPath(*f, KF_FLAG_DEFAULT, None).ok() }).map(|p| take(p).into()).collect();
        let to = self.files.clone();
        aside(self.hwnd, M_FILES, move || {
            let l = files::walk(from, 20_000, 5);
            if let Ok(mut t) = to.lock() {
                *t = l;
            }
        });
    }

    /// The screen Peeko belongs on now.
    fn wanted(&self) -> HMONITOR {
        let mut at = POINT::default();
        unsafe {
            if self.ui.cfg.follow {
                let _ = GetCursorPos(&mut at);
            }
            MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY)
        }
    }

    /// Goes along to another screen, but never while it is in use.
    fn hop(&mut self) {
        if !self.ui.is_open() && !self.tracking && !self.carried && self.held.is_none() && self.wanted() != self.screen {
            self.place();
            self.wake();
        }
    }

    /// Reads the size of the screen.
    fn place(&mut self) {
        unsafe {
            if !self.ui.is_open() || info(self.screen).rcMonitor == RECT::default() {
                self.screen = self.wanted();
            }
            self.ui.screens = GetSystemMetrics(SM_CMONITORS).max(1) as usize;
            let m = self.screen;
            self.work = info(m).rcWork;
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            self.ui.scale = x as f32 / 96.0;
            self.ui.area = ((self.work.right - self.work.left) as f32 / self.ui.scale, (self.work.bottom - self.work.top) as f32 / self.ui.scale);
            self.ui.room = (self.work.bottom - self.work.top) as f32 / self.ui.scale - 10.0;
            let mut on = BOOL(1);
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            self.ui.calm = !on.as_bool();
        }
    }

    fn want_icons(&mut self) {
        let mut ask: Vec<(String, u32)> = vec![];
        for (id, px) in self.ui.missing() {
            if self.asked.contains(&(id.clone(), px)) {
                continue;
            }
            if let Some(p) = read_icon(&id, px) {
                self.ui.icons.insert((id, px), Some(p));
            } else {
                ask.push((id, px));
            }
        }
        // One job at a time, so scrolling a long list does not start one for every row.
        if self.fetching || ask.is_empty() {
            return;
        }
        self.fetching = true;
        let px = ask[0].1;
        ask.retain(|k| k.1 == px);
        self.asked.extend(ask.iter().cloned());
        ask_icons(self.hwnd, px, ask.into_iter().map(|k| k.0).collect());
    }

    /// Those that did not come stay asked for, and show letters instead.
    fn got_icons(&mut self) {
        self.fetching = false;
        let done: Vec<_> = self.asked.iter().filter(|k| icon_file(&k.0, k.1).exists()).cloned().collect();
        for k in done {
            self.asked.remove(&k);
            let p = read_icon(&k.0, k.1);
            self.ui.icons.insert(k, p);
        }
    }

    fn paint(&mut self) {
        let (player, pc, song, battery) = if self.covered { Default::default() } else { self.ui.watching() };
        let w = Watch { player, pc, song, battery, cover: (120.0 * self.ui.scale).round() as u32 };
        let beat = self.ui.timer.is_some() || self.ui.up.is_some();
        if beat != self.beating {
            self.beating = beat;
            unsafe {
                if beat {
                    SetTimer(Some(self.hwnd), T_BEAT, 500, None);
                } else {
                    let _ = KillTimer(Some(self.hwnd), T_BEAT);
                }
            }
        }
        if w != self.watch {
            self.watch = w;
            let _ = self.side.send(Ask::Watch(w));
        }
        self.want_icons();
        let Some(c) = self.ui.draw() else { return };
        let views = self.ui.views();
        self.views.retain(|v| {
            let stays = views.iter().any(|n| n.0 == v.0);
            if !stays {
                let _ = unsafe { DwmUnregisterThumbnail(v.1) };
            }
            stays
        });
        let (w, h) = (c.pm.width() as i32, c.pm.height() as i32);
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(Some(dc), &header(w, h), DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return;
            };
            let to = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
            for (o, p) in to.chunks_exact_mut(4).zip(c.pm.data().chunks_exact(4)) {
                o.copy_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
            let old = SelectObject(dc, bmp.into());
            let r = self.work;
            let along = (self.ui.along_edge() * self.ui.scale).round() as i32;
            let (x, y) = (r.left + along, r.top + along);
            let at = match self.ui.cfg.edge {
                Edge::Bottom => POINT { x, y: r.bottom - h },
                Edge::Top => POINT { x, y: r.top },
                Edge::Left => POINT { x: r.left, y },
                Edge::Right => POINT { x: r.right - w, y },
            };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&at), Some(&SIZE { cx: w, cy: h }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
        }
        for (h, r) in views {
            self.show_view(h, r);
        }
    }

    /// Windows draws the live picture of this window over ours, as large as fits in there.
    fn show_view(&mut self, h: isize, r: Rect4) {
        unsafe {
            let id = match self.views.iter().find(|v| v.0 == h) {
                Some(v) => v.1,
                None => {
                    let Ok(id) = DwmRegisterThumbnail(self.hwnd, HWND(h as *mut c_void)) else { return };
                    self.views.push((h, id));
                    id
                }
            };
            let Ok(s) = DwmQueryThumbnailSourceSize(id) else { return };
            if s.cx <= 0 || s.cy <= 0 {
                return;
            }
            let k = self.ui.scale;
            let (x, y, w, h) = (r.x * k, r.y * k, r.w * k, r.h * k);
            let fit = (w / s.cx as f32).min(h / s.cy as f32).min(1.0);
            let (pw, ph) = (s.cx as f32 * fit, s.cy as f32 * fit);
            let (left, top) = ((x + (w - pw) / 2.0).round() as i32, (y + (h - ph) / 2.0).round() as i32);
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left, top, right: left + pw.round() as i32, bottom: top + ph.round() as i32 },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(id, &p);
        }
    }

    /// Something may move from now on.
    fn wake(&mut self) {
        if !self.moving {
            self.moving = true;
            self.last = Instant::now();
            unsafe { SetTimer(Some(self.hwnd), T_MOVE, 15, None) };
        }
    }

    fn step(&mut self) {
        let ms = self.last.elapsed().as_secs_f32() * 1000.0;
        self.last = Instant::now();
        let more = self.ui.tick(ms.min(100.0));
        if !more && !self.ui.waiting() {
            self.moving = false;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), T_MOVE);
            }
        }
        self.paint();
    }

    /// The dock itself is being dragged: it goes along with the mouse, on the edge that is closest.
    fn haul(&mut self) -> bool {
        let Some((from, moved)) = self.held else { return false };
        let mut at = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut at);
        }
        let far = ((at.x - from.x).abs().max((at.y - from.y).abs())) as f32 > 8.0 * self.ui.scale;
        if !moved && !far {
            return true;
        }
        self.held = Some((from, true));
        let r = self.work;
        let s = self.ui.scale;
        if self.ui.haul((at.x - r.left) as f32 / s, (at.y - r.top) as f32 / s) {
            self.paint();
        }
        true
    }

    /// Something is dragged over the dock, at this place on the screen, or it went away again.
    fn carry(&mut self, at: Option<POINTL>) {
        self.carried = at.is_some();
        self.ui.ghost = self.carried;
        if let Some(at) = at {
            let mut r = RECT::default();
            unsafe {
                let _ = GetWindowRect(self.hwnd, &mut r);
            }
            self.ui.mouse((at.x - r.left) as f32 / self.ui.scale, (at.y - r.top) as f32 / self.ui.scale);
        } else {
            self.ui.leave();
        }
        self.wake();
        self.paint();
    }

    fn store_new(&mut self) {
        self.store();
        self.wake();
    }
}

fn info(m: HMONITOR) -> MONITORINFO {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
    }
    i
}

// ---------------------------------------------------------------- doing things

/// Runs outside of `with`, because Windows may send us messages in between.
fn act(hwnd: HWND, all: Vec<Act>) {
    for a in all {
        unsafe {
            match a {
                Act::Open(id) => start(&id),
                Act::Web(q) => start(&format!("https://www.google.com/search?q={}", encode(&q))),
                Act::Front(h) => front(HWND(h as *mut c_void)),
                Act::Minimize(h) => {
                    let _ = ShowWindowAsync(HWND(h as *mut c_void), SW_MINIMIZE);
                }
                Act::Close(l) => {
                    for h in l {
                        let _ = PostMessageW(Some(HWND(h as *mut c_void)), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
                Act::Copy(t) => copy(hwnd, &t),
                Act::Save => {
                    with(|p| p.store_new());
                }
                Act::Startup(on) => {
                    set_starts(on);
                    with(|p| p.ui.startup = starts());
                }
                Act::Music(a) => {
                    with(|p| p.side.send(Ask::Player(a)));
                }
                Act::Volume(v) => {
                    with(|p| p.side.send(Ask::Volume(v)));
                }
                Act::Bright(v) => {
                    with(|p| p.side.send(Ask::Bright(v)));
                }
                Act::Wifi(on) => {
                    with(|p| p.side.send(Ask::Wifi(on)));
                }
                Act::Bluetooth(on) => {
                    with(|p| p.side.send(Ask::Bluetooth(on)));
                }
                Act::Paste(c) => {
                    match &c.pic {
                        Some(d) => put(hwnd, CF_DIB.0 as u32, d),
                        None => copy(hwnd, &c.text),
                    }
                    SetTimer(Some(hwnd), T_PASTE, 150, None);
                }
                Act::Shot => {
                    SetTimer(Some(hwnd), T_SHOT, 400, None);
                }
                Act::Snip => start("ms-screenclip:"),
                Act::Alarm => {
                    let _ = MessageBeep(MB_ICONEXCLAMATION);
                }
                Act::Hotkey(want) => {
                    // Goes on to the next one when another program has it. The present one always works again.
                    let old = with(|p| p.ui.key.clone()).unwrap_or_default();
                    let from = HOTKEYS.iter().position(|h| *h == want).unwrap_or(0);
                    let all = HOTKEYS.iter().cycle().skip(from).take(HOTKEYS.len()).copied().chain([old.as_str()]);
                    let _ = UnregisterHotKey(Some(hwnd), HOT);
                    let works = all.into_iter().find(|k| hotkey(hwnd, k)).map(String::from);
                    if let Some(k) = works {
                        with(|p| {
                            (p.ui.key, p.ui.cfg.hotkey) = (k.clone(), k);
                            p.store();
                        });
                    }
                }
                Act::Folder => {
                    start(&dir().to_string_lossy());
                }
                Act::Lock => {
                    let _ = LockWorkStation();
                }
                Act::Quit => {
                    let _ = DestroyWindow(hwnd);
                }
                Act::Focus => {
                    let f = GetForegroundWindow();
                    with(|p| {
                        if f != hwnd {
                            p.back = f;
                        }
                        // New programs show up without a restart.
                        if p.scanned.elapsed().as_secs() > 300 {
                            p.scanned = Instant::now();
                            ask_apps(hwnd);
                        }
                        p.look_for_files();
                    });
                    active(hwnd, true);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = SetFocus(Some(hwnd));
                }
                Act::Unfocus(give) => {
                    let back = with(|p| std::mem::take(&mut p.back)).unwrap_or_default();
                    if give && !back.is_invalid() && IsWindow(Some(back)).as_bool() {
                        let _ = SetForegroundWindow(back);
                        with(|p| p.gave = back);
                    } else {
                        with(|p| p.gave = HWND::default());
                    }
                    active(hwnd, false);
                }
            }
        }
    }
    with(|p| p.wake());
}

/// Only the open box may have the keyboard.
fn active(hwnd: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if on { ex & !bit } else { ex | bit });
    }
}

fn front(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn copy(hwnd: HWND, text: &str) {
    let t: Vec<u8> = text.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect();
    put(hwnd, CF_UNICODETEXT.0 as u32, &t);
}

fn put(hwnd: HWND, format: u32, data: &[u8]) {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, data.len()) {
            let p = GlobalLock(m) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
                let _ = GlobalUnlock(m);
                if SetClipboardData(format, Some(HANDLE(m.0))).is_err() {
                    let _ = GlobalFree(Some(m));
                }
            }
        }
        let _ = CloseClipboard();
    }
}

/// Presses keys: down in this order, then up again.
fn press(keys: &[VIRTUAL_KEY]) {
    let one = |k: &VIRTUAL_KEY, up| {
        let mut f = if [VK_LWIN, VK_SNAPSHOT].contains(k) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        if up {
            f |= KEYEVENTF_KEYUP;
        }
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: f, ..Default::default() } } }
    };
    let all: Vec<INPUT> = keys.iter().map(|k| one(k, false)).chain(keys.iter().rev().map(|k| one(k, true))).collect();
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}

/// What was just copied, unless the program asks not to keep it, as password managers do.
fn copied(hwnd: HWND) -> Option<Clip> {
    unsafe {
        if GetClipboardOwner().is_ok_and(|o| o == hwnd) {
            return None;
        }
        let there = |n: PCWSTR| IsClipboardFormatAvailable(RegisterClipboardFormatW(n)).is_ok();
        if there(w!("ExcludeClipboardContentFromMonitorProcessing")) || there(w!("Clipboard Viewer Ignore")) {
            return None;
        }
        // The program that copied may still be busy with it.
        if !(0..5).any(|i| {
            std::thread::sleep(std::time::Duration::from_millis(i * 10));
            OpenClipboard(Some(hwnd)).is_ok()
        }) {
            return None;
        }
        let get = |format: u32, most: usize| -> Option<Vec<u8>> {
            let m = HGLOBAL(GetClipboardData(format).ok()?.0);
            let n = GlobalSize(m);
            let p = GlobalLock(m) as *const u8;
            if p.is_null() {
                return None;
            }
            let b = (n <= most).then(|| std::slice::from_raw_parts(p, n).to_vec());
            let _ = GlobalUnlock(m);
            b
        };
        let keep = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        let no = IsClipboardFormatAvailable(keep).is_ok() && get(keep, 64).is_some_and(|b| b.iter().all(|v| *v == 0));
        let clip = if no {
            None
        } else if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            get(CF_UNICODETEXT.0 as u32, 400_000).map(|b| {
                let t: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                Clip { text: String::from_utf16_lossy(&t), ..Default::default() }
            })
        } else if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
            get(CF_DIB.0 as u32, 40_000_000).filter(|b| b.len() > 40).map(|b| {
                let n = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]).unsigned_abs();
                Clip { size: (n(4), n(8)), pic: Some(Arc::new(b)), ..Default::default() }
            })
        } else {
            None
        };
        let _ = CloseClipboard();
        clip
    }
}

fn paste(hwnd: HWND) -> String {
    let mut s = String::new();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_ok() {
            if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                let m = HGLOBAL(h.0);
                let p = GlobalLock(m) as *const u16;
                if !p.is_null() {
                    let most = GlobalSize(m) / 2;
                    let t = std::slice::from_raw_parts(p, most.min(4000));
                    s = String::from_utf16_lossy(&t[..t.iter().position(|c| *c == 0).unwrap_or(t.len())]);
                    let _ = GlobalUnlock(m);
                }
            }
            let _ = CloseClipboard();
        }
    }
    s
}

/// The program behind a shortcut
fn points_to(path: &str) -> String {
    if !path.to_lowercase().ends_with(".lnk") {
        return String::new();
    }
    unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None)
            .and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath))
            .map(take)
            .unwrap_or_default()
    }
}

fn dropped(d: HDROP) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        for i in 0..DragQueryFileW(d, u32::MAX, None).min(20) {
            let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
            let n = DragQueryFileW(d, i, Some(&mut b)) as usize;
            out.push(String::from_utf16_lossy(&b[..n]));
        }
        DragFinish(d);
    }
    out
}

/// Puts dropped things on the dock: files by their path, apps by their id.
fn pin_all(all: Vec<String>) {
    let all: Vec<_> = all.into_iter().map(|f| (points_to(&f), f)).collect();
    with(|p| {
        for (to, f) in &all {
            if apps::is_path(f) {
                p.ui.drop_file(f, to);
            } else {
                p.ui.drop_app(f);
            }
        }
        p.store_new();
        p.carry(None);
    });
}

/// Takes files, shortcuts, and apps from the list of apps in Windows.
#[implement(IDropTarget)]
struct Target;

impl Target {
    /// Never "move", or the file would be taken away from where it was.
    fn effect(allowed: DROPEFFECT, fits: bool) -> DROPEFFECT {
        [DROPEFFECT_LINK, DROPEFFECT_COPY].into_iter().find(|e| fits && allowed.0 & e.0 != 0).unwrap_or(DROPEFFECT_NONE)
    }

    fn fits(data: &IDataObject) -> bool {
        let shell = unsafe { RegisterClipboardFormatW(w!("Shell IDList Array")) };
        [CF_HDROP.0, shell as u16].into_iter().any(|f| {
            let f = FORMATETC { cfFormat: f, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            unsafe { data.QueryGetData(&f) == S_OK }
        })
    }

    fn names(data: &IDataObject) -> Vec<String> {
        unsafe {
            let Ok(all) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) else { return vec![] };
            (0..all.GetCount().unwrap_or(0).min(20))
                .filter_map(|i| all.GetItemAt(i).ok())
                .filter_map(|i| i.GetDisplayName(SIGDN_FILESYSPATH).or_else(|_| i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)).ok())
                .map(take)
                .collect()
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let fits = data.as_ref().is_some_and(Target::fits);
        if fits {
            with(|p| p.carry(Some(*at)));
        }
        unsafe { *effect = Target::effect(*effect, fits) };
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let fits = with(|p| {
            if p.carried {
                p.carry(Some(*at));
            }
            p.carried
        });
        unsafe { *effect = Target::effect(*effect, fits.unwrap_or(false)) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        with(|p| p.carry(None));
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let all = data.as_ref().map(Target::names).unwrap_or_default();
        unsafe { *effect = Target::effect(*effect, !all.is_empty()) };
        pin_all(all);
        Ok(())
    }
}

// ---------------------------------------------------------------- messages

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = |p: &Peeko| ((lp.0 & 0xffff) as i16 as f32 / p.ui.scale, (lp.0 >> 16 & 0xffff) as i16 as f32 / p.ui.scale);
    let again = |p: &mut Peeko| {
        p.wake();
        p.paint();
    };
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                with(|p| {
                    if p.haul() {
                        return;
                    }
                    if !p.tracking {
                        p.tracking = true;
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut t);
                        p.wake();
                    }
                    let (x, y) = at(p);
                    if p.ui.mouse(x, y) {
                        again(p);
                    }
                });
            }
            WM_MOUSELEAVE => {
                with(|p| {
                    p.tracking = false;
                    p.ui.leave();
                    again(p);
                });
            }
            WM_LBUTTONDOWN => {
                with(|p| {
                    let (x, y) = at(p);
                    p.ui.press(x, y);
                    if p.ui.grab(x, y) {
                        let mut at = POINT::default();
                        let _ = GetCursorPos(&mut at);
                        p.held = Some((at, false));
                    }
                });
                // Outside of `with`, because this sends messages at once.
                if with(|p| p.held.is_some()).unwrap_or(false) {
                    SetCapture(hwnd);
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let moved = with(|p| p.held.take().is_some_and(|h| h.1)).unwrap_or(false);
                let _ = ReleaseCapture();
                if moved {
                    with(|p| {
                        p.tracking = false;
                        p.ui.leave();
                        p.store_new();
                    });
                    return LRESULT(0);
                }
                let a = with(|p| {
                    let (x, y) = at(p);
                    let a = if msg == WM_LBUTTONUP { p.ui.release(x, y) } else { p.ui.right(x, y) };
                    again(p);
                    a
                });
                act(hwnd, a.unwrap_or_default());
            }
            WM_CAPTURECHANGED => {
                // Something else took the mouse, so the drag is over.
                with(|p| {
                    if p.held.take().is_some_and(|h| h.1) {
                        p.tracking = false;
                        p.ui.leave();
                        p.store_new();
                    }
                });
            }
            WM_MOUSEWHEEL => {
                let a = with(|p| {
                    let a = p.ui.wheel((wp.0 >> 16) as i16 > 0);
                    p.paint();
                    a
                });
                act(hwnd, a.unwrap_or_default());
            }
            // A click never takes the keyboard away from the window you work in.
            WM_MOUSEACTIVATE if with(|p| !p.ui.is_open()).unwrap_or(true) => return LRESULT(MA_NOACTIVATE as isize),
            WM_KEYDOWN => {
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                let key = match VIRTUAL_KEY(wp.0 as u16) {
                    VK_UP => Key::Up,
                    VK_DOWN | VK_TAB => Key::Down,
                    VK_LEFT => Key::Left,
                    VK_RIGHT => Key::Right,
                    VK_HOME => Key::Home,
                    VK_END => Key::End,
                    VK_RETURN => Key::Enter,
                    VK_ESCAPE => Key::Esc,
                    VK_BACK => Key::Back,
                    VK_DELETE => Key::Del,
                    VK_V if ctrl => {
                        let t = paste(hwnd);
                        with(|p| {
                            p.ui.paste(&t);
                            p.paint();
                        });
                        return LRESULT(0);
                    }
                    _ => return DefWindowProcW(hwnd, msg, wp, lp),
                };
                let a = with(|p| {
                    let a = p.ui.key(key);
                    p.paint();
                    a
                });
                act(hwnd, a.unwrap_or_default());
            }
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32) {
                    with(|p| {
                        p.ui.char(c);
                        p.paint();
                    });
                }
            }
            // Letting go of Alt after Alt+Space would open a window menu that does not exist and eat the next key.
            WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_KEYMENU as usize => {}
            WM_SYSCHAR => {}
            // Alt+F4 closes the box, not Peeko.
            WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_CLOSE as usize => {
                let a = with(|p| if p.ui.is_open() { p.ui.toggle() } else { vec![] });
                act(hwnd, a.unwrap_or_default());
            }
            WM_HOTKEY => {
                let a = with(|p| {
                    p.hop();
                    p.cover(GetForegroundWindow());
                    if p.covered { vec![] } else { p.ui.toggle() }
                });
                act(hwnd, a.unwrap_or_default());
            }
            M_SHOW => {
                let a = with(|p| p.ui.show());
                act(hwnd, a.unwrap_or_default());
            }
            WM_ACTIVATE if wp.0 & 0xffff == WA_INACTIVE as usize => {
                let a = with(|p| p.ui.lost());
                act(hwnd, a.unwrap_or_default());
            }
            WM_DROPFILES => {
                pin_all(dropped(HDROP(wp.0 as *mut c_void)));
            }
            WM_TIMER if wp.0 == T_MOVE => {
                with(|p| p.step());
            }
            WM_CLIPBOARDUPDATE => {
                if with(|p| p.ui.cfg.copies).unwrap_or(false) {
                    if let Some(c) = copied(hwnd) {
                        with(|p| {
                            p.ui.copied(c);
                            if p.ui.is_open() {
                                p.paint();
                            }
                        });
                    }
                }
            }
            WM_TIMER if wp.0 == T_PASTE => {
                let _ = KillTimer(Some(hwnd), T_PASTE);
                let to = with(|p| p.gave).unwrap_or_default();
                if !to.is_invalid() && GetForegroundWindow() == to {
                    press(&[VK_CONTROL, VK_V]);
                }
            }
            WM_TIMER if wp.0 == T_SHOT => {
                let _ = KillTimer(Some(hwnd), T_SHOT);
                press(&[VK_LWIN, VK_SNAPSHOT]);
            }
            WM_TIMER if wp.0 == T_BEAT => {
                let a = with(|p| {
                    let now = secs();
                    if p.beat == now {
                        return vec![];
                    }
                    p.beat = now;
                    let a = p.ui.pass(now);
                    again(p);
                    a
                });
                act(hwnd, a.unwrap_or_default());
            }
            WM_TIMER => {
                if wp.0 == T_SOON {
                    let _ = KillTimer(Some(hwnd), T_SOON);
                }
                with(|p| {
                    if p.look() {
                        again(p);
                    }
                });
            }
            M_APPS => {
                let a = with(|p| {
                    let l = apps::read(&fs::read_to_string(list_file()).unwrap_or_default());
                    if !l.is_empty() {
                        p.ui.apps = l;
                    }
                    let first = p.first;
                    p.first_pins();
                    p.look();
                    again(p);
                    // The first start shows how it works.
                    if first && !p.first { p.ui.welcome() } else { vec![] }
                });
                act(hwnd, a.unwrap_or_default());
            }
            M_FILES => {
                with(|p| {
                    let l = p.files.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default();
                    p.ui.set_files(Arc::new(l));
                    p.paint();
                });
            }
            M_NEWS => {
                with(|p| {
                    if let Ok(n) = p.news.lock() {
                        (p.ui.music, p.ui.pc) = n.clone();
                    }
                    p.paint();
                });
            }
            M_ICONS => {
                with(|p| {
                    p.got_icons();
                    p.paint();
                });
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                with(|p| {
                    p.place();
                    again(p);
                });
            }
            WM_DESTROY => {
                let _ = RevokeDragDrop(hwnd);
                let _ = UnregisterHotKey(Some(hwnd), HOT);
                let _ = RemoveClipboardFormatListener(hwnd);
                let _ = DeregisterShellHookWindow(hwnd);
                PostQuitMessage(0);
            }
            _ => {
                if msg >= 0xC000 && with(|p| p.shell == msg).unwrap_or(false) {
                    // Many of these come at once, one look is enough for all.
                    SetTimer(Some(hwnd), T_SOON, 80, None);
                    return LRESULT(0);
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
        }
    }
    LRESULT(0)
}
