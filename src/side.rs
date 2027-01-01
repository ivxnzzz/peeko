//! Asks Windows about the music and the pc, on a thread of its own, because an answer can take a moment.
//! It rests completely while the dock is hidden.
use peeko::{
    draw::Pic,
    live::{Music, Pc, Player},
};
use std::{
    sync::{
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    core::*,
    Devices::Radios::{Radio, RadioKind, RadioState},
    Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Sessions, *},
    Networking::Connectivity::NetworkInformation,
    Storage::Streams::IRandomAccessStreamReference,
    Win32::{
        Devices::Display::*,
        Foundation::{FILETIME, POINT},
        Graphics::{
            Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY},
            Imaging::*,
        },
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Com::*, Power::*, Rpc::*, SystemInformation::*, Threading::GetSystemTimes, Variant::VARIANT, WinRT::CreateStreamOverRandomAccessStream, Wmi::*},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    /// The player is open
    pub player: bool,
    /// The pc page is open
    pub pc: bool,
    /// The dock shows whether something plays
    pub song: bool,
    /// The dock shows the battery
    pub battery: bool,
    /// How large the cover is, in real pixels
    pub cover: u32,
}

pub enum Ask {
    Watch(Watch),
    Player(Player),
    Volume(u32),
    Bright(u32),
    Wifi(bool),
    Bluetooth(bool),
}

pub type News = Arc<Mutex<(Option<Music>, Pc)>>;

/// `tell` is called when something new is in the news.
pub fn start(tell: impl Fn() + Send + 'static) -> (Sender<Ask>, News) {
    let (tx, rx) = channel();
    let news = News::default();
    let n = news.clone();
    let _ = std::thread::Builder::new().name("side".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        run(rx, n, tell);
    });
    (tx, news)
}

fn run(rx: Receiver<Ask>, news: News, tell: impl Fn()) {
    let mut w = Watch::default();
    let mut s = Side::default();
    loop {
        let wait = match w {
            Watch { player: true, .. } => 500,
            Watch { pc: true, .. } => 1000,
            Watch { song: true, .. } => 2500,
            Watch { battery: true, .. } => 5000,
            _ => 0,
        };
        let mut next = if wait == 0 { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { rx.recv_timeout(Duration::from_millis(wait)) };
        let (mut wait_for_player, mut asked) = (false, false);
        // Turning a wheel sends many of these, and only the last one counts.
        let (mut loud, mut bright) = (None, None);
        loop {
            match next {
                Ok(Ask::Watch(n)) => w = n,
                Ok(Ask::Player(a)) => {
                    let _ = s.player(a);
                    (wait_for_player, asked) = (true, true);
                }
                Ok(Ask::Volume(v)) => {
                    loud = Some(v);
                    asked = true;
                }
                Ok(Ask::Bright(v)) => {
                    bright = Some(v);
                    asked = true;
                }
                Ok(Ask::Wifi(on)) => {
                    let _ = switch(RadioKind::WiFi, on);
                    asked = true;
                }
                Ok(Ask::Bluetooth(on)) => {
                    let _ = switch(RadioKind::Bluetooth, on);
                    asked = true;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(_) => break,
            }
            next = rx.try_recv().map_err(|_| RecvTimeoutError::Timeout);
        }
        if let Some(v) = loud {
            let _ = set_volume(v);
        }
        if let Some(v) = bright {
            if set_brightness(v).is_ok() {
                s.bright = (Some(v), 0);
            }
        }
        if wait_for_player {
            // It needs a moment before it tells the new song.
            std::thread::sleep(Duration::from_millis(200));
        }
        let old = news.lock().map(|n| n.clone()).unwrap_or_default();
        let new = (
            if w.player || w.song { s.music(w.cover).ok() } else { old.0.clone() },
            if w.pc || w.battery || loud.is_some() || bright.is_some() { s.pc(w.pc, &old.1) } else { old.1.clone() },
        );
        // After a wish it always tells, because Peeko shows the change before it is certain.
        if new != old || asked {
            if let Ok(mut n) = news.lock() {
                *n = new;
            }
            tell();
        }
    }
}

#[derive(Default)]
struct Side {
    sessions: Option<Sessions>,
    /// For which song and size the cover is, how often it was looked for, and the cover
    art: ((String, String, u32), u32, Option<Arc<Pic>>),
    /// Idle and all time of the processor at the last look
    times: Option<(u64, u64)>,
    /// The brightness, and how many looks ago that was. Screens answer slowly.
    bright: (Option<u32>, u32),
}

const SECOND: i64 = 10_000_000;

impl Side {
    fn session(&mut self) -> Result<GlobalSystemMediaTransportControlsSession> {
        if self.sessions.is_none() {
            self.sessions = Some(Sessions::RequestAsync()?.join()?);
        }
        let s = self.sessions.as_ref().map(|s| s.GetCurrentSession());
        s.unwrap_or_else(|| Err(Error::empty()))
    }

    fn player(&mut self, a: Player) -> Result<()> {
        let s = self.session()?;
        match a {
            Player::Toggle => s.TryTogglePlayPauseAsync()?.join()?,
            Player::Next => s.TrySkipNextAsync()?.join()?,
            Player::Back => s.TrySkipPreviousAsync()?.join()?,
            Player::Seek(to) => s.TryChangePlaybackPositionAsync(s.GetTimelineProperties()?.StartTime()?.Duration + (to as f64 * SECOND as f64) as i64)?.join()?,
        };
        Ok(())
    }

    /// An error means nothing is there to play.
    fn music(&mut self, cover: u32) -> Result<Music> {
        let s = self.session()?;
        let p = s.TryGetMediaPropertiesAsync()?.join()?;
        let title = p.Title()?.to_string();
        if title.trim().is_empty() {
            return Err(Error::empty());
        }
        let mut m = Music { title, artist: p.Artist().unwrap_or_default().to_string(), app: s.SourceAppUserModelId().unwrap_or_default().to_string(), ..Default::default() };
        if let Ok(i) = s.GetPlaybackInfo() {
            m.playing = i.PlaybackStatus().is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
            m.seek = i.Controls().and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false);
        }
        if let Ok(t) = s.GetTimelineProperties() {
            let start = t.StartTime().unwrap_or_default().Duration;
            let len = t.EndTime().unwrap_or_default().Duration - start;
            let mut pos = t.Position().unwrap_or_default().Duration - start;
            let told = t.LastUpdatedTime().unwrap_or_default().UniversalTime;
            // The app tells the place only now and then, so the time since then is added.
            if m.playing && told > 0 {
                pos += (now() - told).max(0);
            }
            if len > 0 {
                m.len = (len / SECOND) as u32;
                m.pos = (pos.clamp(0, len) / SECOND) as u32;
            }
        }
        let key = (m.title.clone(), m.artist.clone(), cover);
        if self.art.0 != key {
            self.art = (key, 0, None);
        }
        // The cover often comes a little after the title.
        if self.art.2.is_none() && self.art.1 < 6 && cover > 0 {
            self.art.1 += 1;
            self.art.2 = p.Thumbnail().and_then(|t| picture(&t, cover)).ok().flatten().map(Arc::new);
        }
        m.art = self.art.2.clone();
        Ok(m)
    }

    fn pc(&mut self, all: bool, old: &Pc) -> Pc {
        let mut p = Pc { memory: memory(), battery: battery(), volume: volume().ok(), net: net().ok(), ..old.clone() };
        if !all {
            self.times = None;
            self.bright.1 = 0;
            return p;
        }
        p.disk = disk();
        if self.bright.1 % 8 == 0 {
            self.bright.0 = brightness().ok();
        }
        self.bright.1 += 1;
        p.bright = self.bright.0;
        (p.wifi, p.bluetooth) = radios().unwrap_or((None, None));
        let t = times();
        if let (Some(a), Some(b)) = (self.times, t) {
            let (idle, all) = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
            if all > 0 {
                p.cpu = Some(100 - peeko::live::percent(idle, all));
            }
        }
        self.times = t;
        p
    }
}

fn now() -> i64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    long(t) as i64
}

fn long(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

/// The middle of the cover, as a square of this size.
fn picture(from: &IRandomAccessStreamReference, px: u32) -> Result<Option<Pic>> {
    let px = px.clamp(16, 512);
    let s = from.OpenReadAsync()?.join()?;
    unsafe {
        let s: IStream = CreateStreamOverRandomAccessStream(&s)?;
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w > 8192 || h > 8192 {
            return Ok(None);
        }
        let small = w.min(h) as u64;
        let to = |n: u32| ((n as u64 * px as u64 / small) as u32).max(px);
        let (sw, sh) = (to(w), to(h));
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant)?;
        let out = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPRGBA, &scaler)?;
        let mut data = vec![0u8; (px * px * 4) as usize];
        let part = WICRect { X: ((sw - px) / 2) as i32, Y: ((sh - px) / 2) as i32, Width: px as i32, Height: px as i32 };
        out.CopyPixels(&part, px * 4, &mut data)?;
        Ok(Pic::new(px, px, data))
    }
}

fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

fn volume() -> Result<(u32, bool)> {
    let e = endpoint()?;
    unsafe { Ok(((e.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, e.GetMute()?.as_bool())) }
}

fn set_volume(v: u32) -> Result<()> {
    let e = endpoint()?;
    unsafe {
        e.SetMasterVolumeLevelScalar(v.min(100) as f32 / 100.0, std::ptr::null())?;
        e.SetMute(false, std::ptr::null())
    }
}

fn memory() -> Option<(u64, u64)> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m).ok()? };
    Some(((m.ullTotalPhys - m.ullAvailPhys) >> 20, m.ullTotalPhys >> 20))
}

/// The disk Windows is on.
fn disk() -> Option<(u64, u64)> {
    let (mut free, mut all) = (0u64, 0u64);
    let root = HSTRING::from(format!("{}\\", std::env::var("SystemDrive").unwrap_or("C:".into())));
    unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut all), None).ok()? };
    Some((free >> 30, all >> 30))
}

fn battery() -> Option<(u32, bool, Option<u32>)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // 128 is no battery and 255 is unknown, for both
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    let left = (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60);
    Some((s.BatteryLifePercent as u32, s.BatteryFlag & 8 != 0, left))
}

fn times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    Some((long(idle), long(kernel) + long(user))) // idle time is part of the kernel's
}

fn net() -> Result<(String, bool)> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    let wifi = p.IsWlanConnectionProfile().unwrap_or(false);
    let name = p.ProfileName().unwrap_or_default().to_string();
    Ok((if name.is_empty() { "connected".into() } else { name }, wifi))
}

/// Whether wifi and bluetooth are on. `None` for one that is not there.
fn radios() -> Result<(Option<bool>, Option<bool>)> {
    let (mut wifi, mut bt) = (None, None);
    for r in Radio::GetRadiosAsync()?.join()? {
        let on = r.State()? == RadioState::On;
        match r.Kind()? {
            RadioKind::WiFi => wifi = Some(on || wifi == Some(true)),
            RadioKind::Bluetooth => bt = Some(on || bt == Some(true)),
            _ => {}
        }
    }
    Ok((wifi, bt))
}

fn switch(kind: RadioKind, on: bool) -> Result<()> {
    Radio::RequestAccessAsync()?.join()?;
    for r in Radio::GetRadiosAsync()?.join()? {
        if r.Kind()? == kind {
            r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?;
        }
    }
    Ok(())
}

// ---- brightness: laptop screens answer through WMI, others over the monitor cable ----

fn wmi() -> Result<IWbemServices> {
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let no = BSTR::new();
        let s = l.ConnectServer(&BSTR::from("ROOT\\WMI"), &no, &no, &no, 0, &no, None)?;
        CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(s)
    }
}

/// The screen that is on now, in this WMI class.
fn screen(s: &IWbemServices, class: &str) -> Result<IWbemClassObject> {
    unsafe {
        let q = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
        let all = s.ExecQuery(&BSTR::from("WQL"), &q, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let (mut one, mut n) = ([None], 0);
        all.Next(3000, &mut one, &mut n).ok()?;
        one[0].take().ok_or_else(Error::empty)
    }
}

fn brightness() -> Result<u32> {
    let laptop = || -> Result<u32> {
        let o = screen(&wmi()?, "WmiMonitorBrightness")?;
        let mut v = VARIANT::default();
        unsafe { o.Get(w!("CurrentBrightness"), 0, &mut v, None, None)? };
        u32::try_from(&v)
    };
    laptop().or_else(|_| monitor(|_, _, now, max| Ok(peeko::live::percent(now as u64, max as u64))))
}

fn set_brightness(to: u32) -> Result<()> {
    let to = to.min(100);
    let laptop = || -> Result<()> {
        let s = wmi()?;
        let o = screen(&s, "WmiMonitorBrightnessMethods")?;
        unsafe {
            let mut path = VARIANT::default();
            o.Get(w!("__PATH"), 0, &mut path, None, None)?;
            let mut class = None;
            s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
            let (mut takes, mut gives) = (None, None);
            class.ok_or_else(Error::empty)?.GetMethod(w!("WmiSetBrightness"), 0, &mut takes, &mut gives)?;
            let with = takes.ok_or_else(Error::empty)?.SpawnInstance(0)?;
            with.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            with.Put(w!("Brightness"), 0, &VARIANT::from(to as u8), 0)?;
            s.ExecMethod(&BSTR::try_from(&path)?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &with, None, None)
        }
    };
    laptop().or_else(|_| {
        monitor(|h, min, _, max| unsafe {
            let v = (max * to / 100).max(min);
            if SetMonitorBrightness(h, v) != 0 { Ok(()) } else { Err(Error::from_thread()) }
        })
    })
}

/// The main monitor, with its least, present and most brightness.
fn monitor<T>(f: impl FnOnce(windows::Win32::Foundation::HANDLE, u32, u32, u32) -> Result<T>) -> Result<T> {
    unsafe {
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut one = [PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(m, &mut one)?;
        let h = one[0].hPhysicalMonitor;
        let (mut min, mut now, mut max) = (0, 0, 0);
        let r = if GetMonitorBrightness(h, &mut min, &mut now, &mut max) != 0 && max > 0 { f(h, min, now, max) } else { Err(Error::empty()) };
        let _ = DestroyPhysicalMonitors(&one);
        r
    }
}
