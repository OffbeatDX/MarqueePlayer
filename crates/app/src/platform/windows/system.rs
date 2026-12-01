//! Windows: facts about the system, read where the app needs them (About, the visualizer,
//! the tray, smart playlists, the details).

use std::sync::OnceLock;
use std::time::Duration;

/// Where the app keeps its files (`paths`): the roaming application data folder for
/// settings, the library and the log, the local one for the caches.
pub fn app_dirs() -> crate::paths::Dirs {
    use std::path::PathBuf;
    let env_dir = |var: &str| std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let roaming = env_dir("APPDATA").join("MarqueePlayer");
    crate::paths::Dirs { config: roaming.clone(), data: roaming.clone(), state: roaming, cache: env_dir("LOCALAPPDATA").join("MarqueePlayer") }
}

/// Renderers to try, in order (`main::select_renderer`): Skia through wgpu, on Direct3D 12
/// (see there for why not OpenGL); then the software renderer.
/// Skia's OpenGL surface only in builds with the `bench-opengl` feature (`select_renderer`).
pub const HAS_SKIA_OPENGL: bool = false;

/// The tray icon's bars move while music plays (`tray::anim`, Settings > System).
pub const TRAY_ANIMATES: bool = true;

/// Settings > Playback offers exclusive mode (WASAPI exclusive).
pub const EXCLUSIVE_OFFERED: bool = true;

/// Settings > System offers what a click on the tray icon does.
pub const TRAY_CLICK_CHOOSES: bool = true;

/// The visualizer's paths are all anti-aliased at any scale factor (`visualizer::aa_policy`;
/// only macOS draws its fills without at 2x).
pub const VIZ_FILLS_ALIASED_AT_2X: bool = false;

/// The visualizer's line and glow are anti-aliased by Skia (`visualizer::aa_policy`; only
/// macOS smooths them in passes at 2x).
pub const VIZ_LINES_IN_PASSES_AT_2X: bool = false;

/// The seek bar is set at every physical pixel it moves (`playback::bar_due`: no step; only
/// macOS, where any change redraws the whole window, sets it with the time label).
pub const SEEK_STEP: f32 = 0.0;

pub const RENDERERS: &[(&str, &str)] = &[("skia-wgpu", "Skia (wgpu)")];

/// The theme's default font (theme.toml, `[type] font_family`).
pub const THEME_FONT: &str = "\"Segoe UI Variable Text\"";

/// The font an empty `font_family` stands for: Windows 11's Segoe UI Variable, or on
/// Windows 10, which does not have it, Segoe UI.
pub fn ui_font() -> String {
    if segoe_variable() { "Segoe UI Variable Text" } else { "Segoe UI" }.to_owned()
}

/// The theme's family as it can be drawn here: the Windows 11 default named in a theme
/// (`THEME_FONT`, written there on first start) becomes Segoe UI on Windows 10.
pub fn font_here(family: &str) -> String {
    if family.to_lowercase().starts_with("segoe ui variable") && !segoe_variable() { "Segoe UI".to_owned() } else { family.to_owned() }
}

/// The fonts Han text is drawn with in the forms asked for (`cjk_fonts`), in order: those
/// Windows 10 and 11 install for every language, each region's UI cut first.
pub fn han_fonts(forms: crate::cjk_fonts::Han) -> &'static [&'static str] {
    use crate::cjk_fonts::Han;
    match forms {
        Han::Simplified => &["Microsoft YaHei UI", "Microsoft YaHei"],
        Han::Traditional => &["Microsoft JhengHei UI", "Microsoft JhengHei"],
        Han::Japanese => &["Yu Gothic UI", "Meiryo UI", "Meiryo"],
        Han::Korean => &["Malgun Gothic"],
    }
}

/// After all of `han_fonts`: the rarer characters (CJK extensions B and on), where installed.
pub const HAN_RARE: &[&str] = &["SimSun", "SimSun-ExtB", "SimSun-ExtG", "MingLiU-ExtB"];

/// Is Segoe UI Variable installed (Windows 11 has it; Windows 10 does not)?
fn segoe_variable() -> bool {
    static HAS: OnceLock<bool> = OnceLock::new();
    *HAS.get_or_init(|| registry_string(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts", "Segoe UI Variable (TrueType)").is_some())
}

struct WindowsVersion {
    major: u32,
    minor: u32,
    build: u32,
    display: String,
    ubr: Option<u32>,
}

/// "Windows 11 24H2 (build 26100.2605)": raw OS facts read once, formatted in the active language.
pub fn os_version() -> String {
    static V: OnceLock<Option<WindowsVersion>> = OnceLock::new();
    match V.get_or_init(read_windows_facts) {
        Some(v) => windows_name(v.major, v.minor, v.build, &v.display, v.ubr),
        None => tr!("Windows (version unknown)"),
    }
}

/// The Windows release by its build number: Windows 11 reports itself as 10.0, from
/// build 22000 on.
pub fn windows_name(major: u32, minor: u32, build: u32, display: &str, ubr: Option<u32>) -> String {
    let name = match (major, minor) {
        (10, 0) if build >= 22_000 => tr!("Windows 11"),
        (10, 0) => tr!("Windows 10"),
        _ => tr!("Windows {}.{}", major, minor),
    };
    let display = if display.is_empty() { String::new() } else { format!(" {display}") };
    let build = match ubr {
        Some(u) => format!("{build}.{u}"),
        None => build.to_string(),
    };
    tr!("{}{} (build {})", name, display, build)
}

fn read_windows_facts() -> Option<WindowsVersion> {
    #[repr(C)]
    struct OsVersionInfoW {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        // GetVersionEx answers what the manifest says the app supports; this the truth.
        fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    }
    let mut v = OsVersionInfoW { size: std::mem::size_of::<OsVersionInfoW>() as u32, major: 0, minor: 0, build: 0, platform: 0, service_pack: [0; 128] };
    // SAFETY: RtlGetVersion fills the structure it is given, whose size field is set.
    if unsafe { RtlGetVersion(&mut v) } != 0 {
        return None;
    }
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    Some(WindowsVersion { major: v.major, minor: v.minor, build: v.build, display: registry_string(KEY, "DisplayVersion").unwrap_or_default(), ubr: registry_dword(KEY, "UBR") })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn registry_string(key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let (key, name) = (wide(key), wide(name));
    let mut buf = [0u16; 128];
    let mut len = std::mem::size_of_val(&buf) as u32;
    // SAFETY: a string read into a local buffer whose size in bytes is passed; the names
    // are NUL-terminated.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    if r != 0 {
        return None;
    }
    let chars = (len as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..chars]);
    Some(s.trim_end_matches('\0').trim().to_owned()).filter(|s| !s.is_empty())
}

fn registry_dword(key: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    let (key, name) = (wide(key), wide(name));
    let mut value: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: a DWORD read into a local of the right size; the names are NUL-terminated.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut len) };
    (r == 0).then_some(value)
}

/// Windows' "Show animations in Windows" (Settings > Accessibility > Visual effects), off.
pub fn reduced_motion() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: i32 = 1;
    // SAFETY: a BOOL out-parameter, as the call documents.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    ok != 0 && on == 0
}

/// The power source is not followed on Windows: the visualizer draws at the rate stored, as
/// chosen (60 unless 30 was), and Settings offers no automatic choice (`platform::Power`).
pub fn power() -> Option<crate::platform::Power> {
    None
}

/// Nothing to watch here (`power`).
pub fn watch_power(_changed: fn()) {}

/// The refreshes of the display named `monitor` (winit's name for it, the GDI device's:
/// `\\.\DISPLAY1`), as the graphics kernel tells them (`D3DKMTWaitForVerticalBlankEvent`, the
/// call Chromium's vsync thread waits on): a thread waits for one about four times a second
/// and notes when it came, and from those when one begins and the time between two
/// (`nominal`, the reported refresh's, to count them by). `None` where the display cannot be
/// opened (a remote session, the basic display driver): the timer alone then.
pub fn vblanks(monitor: &str, nominal: Duration) -> Option<std::sync::Arc<crate::platform::VBlanks>> {
    let adapter = Adapter::open(monitor)?;
    let out = std::sync::Arc::new(crate::platform::VBlanks::default());
    let seen = out.clone();
    std::thread::Builder::new().name("vblank".into()).spawn(move || watch_vblanks(&adapter, nominal, &seen)).ok()?;
    Some(out)
}

/// A display's adapter and source, opened for waiting on its refreshes; closed when dropped.
struct Adapter {
    handle: u32,
    source: u32,
}

impl Adapter {
    fn open(monitor: &str) -> Option<Adapter> {
        use windows_sys::Wdk::Graphics::Direct3D::{D3DKMT_OPENADAPTERFROMHDC, D3DKMTOpenAdapterFromHdc};
        use windows_sys::Win32::Graphics::Gdi::{CreateDCW, DeleteDC};
        let name: Vec<u16> = monitor.encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated device name; the DC is deleted once the adapter is open
        // (the adapter does not need it), and the out-struct is a local.
        unsafe {
            let dc = CreateDCW(name.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null());
            if dc.is_null() {
                return None;
            }
            let mut open: D3DKMT_OPENADAPTERFROMHDC = std::mem::zeroed();
            open.hDc = dc;
            let status = D3DKMTOpenAdapterFromHdc(&mut open);
            DeleteDC(dc);
            (status >= 0).then_some(Adapter { handle: open.hAdapter, source: open.VidPnSourceId })
        }
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        use windows_sys::Wdk::Graphics::Direct3D::{D3DKMT_CLOSEADAPTER, D3DKMTCloseAdapter};
        // SAFETY: the handle `open` was given, closed once.
        unsafe {
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.handle });
        }
    }
}

/// Until `seen` is stopped: wait for a refresh, note when it came and, counting the refreshes
/// since the first one seen, the time between two; then a quarter of a second's rest. A wait
/// that fails (the display gone) ends it, with nothing more to tell.
fn watch_vblanks(adapter: &Adapter, nominal: Duration, seen: &crate::platform::VBlanks) {
    use windows_sys::Wdk::Graphics::Direct3D::{D3DKMT_WAITFORVERTICALBLANKEVENT, D3DKMTWaitForVerticalBlankEvent};
    let wait = D3DKMT_WAITFORVERTICALBLANKEVENT { hAdapter: adapter.handle, hDevice: 0, VidPnSourceId: adapter.source };
    let (mut first, mut period) = (None::<std::time::Instant>, nominal.as_secs_f64());
    while !seen.stopped() {
        // SAFETY: a struct naming the adapter this thread holds open.
        if unsafe { D3DKMTWaitForVerticalBlankEvent(&wait) } < 0 {
            seen.set(None);
            return;
        }
        let now = std::time::Instant::now();
        match first {
            None => first = Some(now),
            Some(f) => {
                let since = (now - f).as_secs_f64();
                let n = (since / period).round();
                if n >= 1.0 {
                    period = since / n;
                }
            }
        }
        seen.set(Some((now, Duration::from_secs_f64(period))));
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Does the taskbar use the light theme (Windows' "default app mode" for the system,
/// `SystemUsesLightTheme`)?
pub fn light_panel() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize".encode_utf16().chain([0]).collect();
    let name: Vec<u16> = "SystemUsesLightTheme".encode_utf16().chain([0]).collect();
    let mut value: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: a DWORD read into a local of the right size; strings are NUL-terminated.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut len)
    };
    r == 0 && value == 1
}

/// The notification area's icon size here (the small icon at the system DPI).
pub fn tray_icon_size() -> u32 {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    // SAFETY: plain queries, no pointers.
    let px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    if (8..=256).contains(&px) {
        return px as u32;
    }
    16
}

/// The notification area is always there on Windows (the shell may still refuse an icon:
/// `Tray::new` then fails).
pub fn tray_host() -> bool {
    true
}

/// The local time's offset from UTC now, in seconds (daylight saving included).
pub fn local_offset_secs() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // SAFETY: a plain out-parameter struct, zeroed.
    let mut tz: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `tz` is valid for writes.
    let id = unsafe { GetTimeZoneInformation(&mut tz) };
    let bias = match id {
        1 => tz.Bias + tz.StandardBias,
        2 => tz.Bias + tz.DaylightBias,
        0 => tz.Bias,
        _ => 0,
    };
    -i64::from(bias) * 60
}

/// The local time's offset from UTC at a Unix time, in seconds (Windows' time zone rules for
/// that instant: daylight saving included, whether or not it is in force now). The offset now
/// (`local_offset_secs`) when the conversion fails.
pub fn offset_at(unix_secs: i64) -> i64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let t = unix_secs.max(0);
    let ticks = (t + 11_644_473_600) as u64 * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: plain conversions between structures we own; null means the current zone.
    let ok = unsafe { FileTimeToSystemTime(&ft, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0 };
    if !ok {
        return local_offset_secs();
    }
    let days = library::smart::days_from_civil(i64::from(local.wYear), u32::from(local.wMonth), u32::from(local.wDay));
    days * 86_400 + i64::from(local.wHour) * 3600 + i64::from(local.wMinute) * 60 + i64::from(local.wSecond) - t
}

/// The local date of a Unix time (Windows' time zone rules, daylight saving included).
pub fn local_date(unix_secs: i64) -> Option<(i64, u32, u32)> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (unix_secs + 11_644_473_600).max(0) as u64 * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: plain conversions between structures we own; null means the current zone.
    let ok = unsafe { FileTimeToSystemTime(&ft, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0 };
    ok.then(|| (i64::from(local.wYear), u32::from(local.wMonth), u32::from(local.wDay)))
}

/// This process's CPU time (user + kernel), for the bench.
#[cfg_attr(not(feature = "bench"), allow(dead_code))]
pub fn cpu_time() -> Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    // SAFETY: plain out-parameters on the current process's pseudo handle.
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) } != 0 {
        let t = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        return Duration::from_nanos((t(k) + t(u)) * 100);
    }
    Duration::ZERO
}

/// This process's CPU cycles (all threads), precise where `GetProcessTimes` counts in
/// 15.6 ms ticks (the bench).
#[cfg(feature = "bench")]
pub fn cycles() -> Option<u64> {
    use windows_sys::Win32::System::{Threading::GetCurrentProcess, WindowsProgramming::QueryProcessCycleTime};
    let mut c = 0u64;
    // SAFETY: an out-parameter on this process's pseudo handle.
    (unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut c) } != 0).then_some(c)
}

/// GDI and USER objects this process holds (the bench checks the tray animation leaks none).
#[cfg(feature = "bench")]
pub fn gui_objects() -> (u32, u32) {
    use windows_sys::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};
    // SAFETY: plain queries on this process's pseudo handle.
    unsafe { (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS)) }
}

/// About's credits for what only the Windows build links (`about::credits`).
pub const CREDITS_SOUND: &[crate::about::Credit] =
    &[crate::about::Credit { name: "wasapi", what: tr_noop!("Sound output through Windows"), licence: "MIT", package: "wasapi", package_licence: "MIT" }];
pub const CREDITS_DESKTOP: &[crate::about::Credit] = &[crate::about::Credit {
    name: "souvlaki",
    what: tr_noop!("Media keys and the Windows media overlay"),
    licence: "MIT",
    package: "souvlaki",
    package_licence: "MIT",
}];
pub const CREDITS_SYSTEM: &[crate::about::Credit] = &[crate::about::Credit {
    name: "windows-sys",
    what: tr_noop!("Windows API bindings"),
    licence: "MIT or Apache-2.0",
    package: "windows-sys",
    package_licence: "MIT OR Apache-2.0",
}];
/// What wgpu drives under Skia here.
pub const GPU_API_UNDER_SKIA: &str = tr_noop!("Direct3D 12 under Skia");
/// The target About's credits test checks the dependencies of.
#[cfg_attr(not(test), allow(dead_code))]
pub const TARGET_TRIPLE: &str = "x86_64-pc-windows-msvc";

/// The words that name the system in the UI.
pub const WORDS: crate::platform::Words = crate::platform::Words {
    tagline: tr_noop!("A local-first, artwork-forward music player for Windows."),
    show_in: tr_noop!("Show in Explorer"),
    show_file: tr_noop!("Show the file in Explorer"),
    show_folder: tr_noop!("Show the album's folder in Explorer"),
    open_folder_in: tr_noop!(" in Explorer"),
    copy_names: tr_noop!("Windows"),
    copy_label: tr_noop!("Copy the version, Windows version and renderer, for a bug report"),
    default_output: tr_noop!("System default: follows Windows' choice."),
    exclusive_title: tr_noop!("Exclusive mode"),
    exclusive_hint: tr_noop!("Bit-perfect. Other apps go silent while it plays."),
    exclusive_more: tr_noop!("The device is let go a few seconds into a pause, and when playback stops."),
    profile: tr_noop!("user profile (AppData)"),
    tray_place: tr_noop!("the tray"),
    output_more: "",
    autostart: tr_noop!("Start with Windows"),
};

/// `WORDS` in the language in use.
pub fn words() -> crate::platform::Words {
    WORDS.translated()
}

/// This process's memory (private bytes and peak working set, in MB) and open handles (the
/// bench's long runs watch them for growth).
#[cfg(feature = "bench")]
pub fn resources() -> (f64, f64, u32) {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
    // SAFETY: plain out-parameters on this process's pseudo handle, sized as declared.
    unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mut handles = 0u32;
        GetProcessHandleCount(GetCurrentProcess(), &mut handles);
        if GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), m.cb) == 0 {
            return (0.0, 0.0, handles);
        }
        (m.PrivateUsage as f64 / 1_048_576.0, m.PeakWorkingSetSize as f64 / 1_048_576.0, handles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_names_follow_the_build() {
        assert_eq!(windows_name(10, 0, 26100, "24H2", Some(2605)), "Windows 11 24H2 (build 26100.2605)");
        assert_eq!(windows_name(10, 0, 19045, "22H2", Some(5131)), "Windows 10 22H2 (build 19045.5131)");
        assert_eq!(windows_name(10, 0, 22000, "", None), "Windows 11 (build 22000)");
        assert!(os_version().starts_with("Windows"), "{}", os_version());
    }

    /// Han text takes each language's own fonts first, the generic lists (no Han font on
    /// Windows) stay as they were, and every character of every catalog (translations/) has a
    /// font: the theme's, or one in Han's fallback for that language.
    #[test]
    fn every_catalog_character_has_a_font() {
        use crate::cjk_fonts::{has, plan, system_answers, Original};
        use slint::fontique_012::fontique::{Collection, CollectionOptions, SourceCache};
        let mut c = Collection::new(CollectionOptions { shared: false, system_fonts: true });
        let mut sc = SourceCache::default();
        let original = Original::read(&mut c);
        let system = ["en-GB"];
        let answers = system_answers(&system);
        let names = |c: &mut Collection, ids: &[_]| -> Vec<String> { ids.iter().filter_map(|id| c.family_name(*id).map(str::to_owned)).collect() };
        for (lang, lead) in [("zh-Hans", "Microsoft YaHei UI"), ("zh-Hant", "Microsoft JhengHei UI"), ("ja", "Yu Gothic UI"), ("ko", "Malgun Gothic")] {
            let p = plan(&mut c, &original, &answers, lang, &system);
            assert_eq!(names(&mut c, &p.hani)[0], lead, "{lang}");
            assert_eq!(p.lead.and_then(|id| c.family_name(id).map(str::to_owned)).as_deref(), Some(lead), "{lang}");
            for (g, ids) in &p.generics {
                assert!(original.generics_of(*g) == ids.as_slice(), "{lang}: {g:?} changed");
            }
        }
        // English: what the system chose leads, the regions' fonts follow.
        let p = plan(&mut c, &original, &answers, "en-GB", &system);
        let en = names(&mut c, &p.hani);
        assert!(en.iter().any(|n| n == "Microsoft YaHei UI") && en.iter().any(|n| n == "Microsoft JhengHei UI"), "{en:?}");
        assert!(p.lead.is_none());

        let theme = c.family_id(&ui_font()).expect("the UI font");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../translations");
        let mut missing = Vec::new();
        let mut languages = 0;
        for dir in std::fs::read_dir(&root).expect("translations/").flatten().filter(|d| d.path().is_dir()) {
            let lang = dir.file_name().to_string_lossy().into_owned();
            let ids = plan(&mut c, &original, &answers, &lang, &system).hani;
            let mut chars: Vec<char> = Vec::new();
            for po in std::fs::read_dir(dir.path().join("LC_MESSAGES")).expect("LC_MESSAGES").flatten() {
                let text = std::fs::read_to_string(po.path()).expect("catalog");
                chars.extend(text.lines().filter(|l| !l.starts_with('#')).flat_map(str::chars));
            }
            chars.sort_unstable();
            chars.dedup();
            languages += 1;
            for ch in chars.into_iter().filter(|ch| !ch.is_control() && !ch.is_whitespace()) {
                if !has(&mut c, &mut sc, theme, ch) && !ids.iter().any(|id| has(&mut c, &mut sc, *id, ch)) {
                    missing.push(format!("{lang}: {ch} U+{:04X}", ch as u32));
                }
            }
        }
        assert!(languages >= 14, "{languages} catalogs in {}", root.display());
        assert!(missing.is_empty(), "no font for:\n{}", missing.join("\n"));
    }

    /// The offset at an instant agrees with the offset now and with the local date, in summer
    /// and in winter (whatever this machine's zone).
    #[test]
    fn the_offset_at_an_instant_follows_the_zone_s_rules() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert_eq!(offset_at(now), local_offset_secs());
        // 2026-01-15 and 2026-07-15, 12:00 UTC.
        for (t, day) in [(1_768_478_400, (2026, 1, 15)), (1_784_116_800, (2026, 7, 15))] {
            let o = offset_at(t);
            assert!(o.abs() <= 14 * 3600 && o % 900 == 0, "{o}");
            let local = t + o;
            let (y, m, d) = library::smart::civil_from_days(local.div_euclid(86_400));
            assert_eq!(Some((y, m, d)), local_date(t));
            assert_eq!((y, m, d), day, "12:00 UTC is that day everywhere");
        }
    }
}
