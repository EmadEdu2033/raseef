//! Open windows: which there are, whose they are, and what can be done with them.
use crate::image::{self, Pixels};
use crate::util::{file_stem, hwnd, id, process_path, reg_keys, reg_text, text};
use crate::Post;
use smooth_core::layout::land;
use smooth_core::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    /// The app's own id if it has one.
    pub aumid: String,
    pub exe: String,
    pub pid: u32,
    pub minimized: bool,
    pub monitor: isize,
}

#[derive(Clone)]
struct Owner {
    aumid: String,
    exe: String,
    pid: u32,
}

/// Remembers who owns which window, so listing them is cheap.
#[derive(Default)]
pub struct Lister {
    owners: RefCell<HashMap<isize, Owner>>,
}

fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as _, 4);
    }
    v != 0
}
pub fn title(h: isize) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// A transparent window that lets clicks through.
fn click_through(ex: WINDOW_EX_STYLE) -> bool {
    ex.contains(WS_EX_TRANSPARENT | WS_EX_LAYERED)
}
/// Overlays that never take focus or clicks do not count as full-screen apps.
fn overlay_style(ex: WINDOW_EX_STYLE) -> bool {
    click_through(ex) || ex.contains(WS_EX_NOACTIVATE)
}

/// Would the taskbar show it?
fn on_taskbar(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if click_through(ex) {
            return false;
        }
        let forced = ex.contains(WS_EX_APPWINDOW);
        if !forced && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return false;
        }
        // Apps may ask the taskbar to leave a window out.
        if !GetPropW(h, w!("ITaskList_Deleted")).is_invalid() || cloaked(h) {
            return false;
        }
        !matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
    }
}

fn window_text(h: HWND, k: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let t = s.GetValue(k).ok()?.to_string();
        (!t.is_empty()).then_some(t)
    }
}
fn window_aumid(h: HWND) -> Option<String> {
    window_text(h, &PKEY_AppUserModel_ID)
}
/// What a window wants its app to be called, if it says so.
pub fn app_name(h: isize) -> Option<String> {
    window_text(hwnd(h), &PKEY_AppUserModel_RelaunchDisplayNameResource).filter(|n| !n.starts_with('@'))
}
/// The icon a window shows in its corner, for programs that have none in their file. `px` is the wanted size.
pub fn icon(h: isize, px: i32) -> Option<Pixels> {
    let w = hwnd(h);
    let ask = |kind: u32| unsafe {
        let mut r = 0usize;
        SendMessageTimeoutW(w, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 200, Some(&mut r));
        r
    };
    let class = |i| unsafe { GetClassLongPtrW(w, i) };
    // The large ones first.
    let icons: [&dyn Fn() -> usize; 5] = [&|| ask(ICON_BIG), &|| class(GCLP_HICON), &|| ask(ICON_SMALL2), &|| ask(ICON_SMALL), &|| class(GCLP_HICONSM)];
    icons.iter().map(|i| HICON(i() as _)).filter(|i| !i.is_invalid()).find_map(|i| {
        let sharp = image::icon_source(i).and_then(|(file, n)| crate::apps::icon_in(&file, n, px));
        sharp.or_else(|| image::from_hicon(i).map(image::trim))
    })
}
pub(crate) fn process_aumid(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 256], 256u32);
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        r.is_ok().then(|| text(&b))
    }
}
fn owner_of(h: HWND) -> Owner {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        // Store apps live inside a frame that belongs to someone else.
        if class(h) == "ApplicationFrameWindow" {
            if let Ok(c) = FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) {
                GetWindowThreadProcessId(c, Some(&mut pid));
            }
        }
        Owner { aumid: window_aumid(h).or_else(|| process_aumid(pid)).unwrap_or_default(), exe: process_path(pid).unwrap_or_default(), pid }
    }
}

impl Lister {
    /// Front to back.
    pub fn list(&self) -> Vec<Win> {
        unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
            unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
            true.into()
        }
        let mut all: Vec<HWND> = Vec::with_capacity(256);
        unsafe {
            let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
        }
        let mut owners = self.owners.borrow_mut();
        let out: Vec<Win> = all
            .into_iter()
            .filter(|h| on_taskbar(*h))
            .filter_map(|h| {
                let t = title(id(h));
                if t.is_empty() {
                    return None;
                }
                let o = owners.entry(id(h)).or_insert_with(|| owner_of(h)).clone();
                let monitor = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize };
                Some(Win { hwnd: id(h), title: t, aumid: o.aumid, exe: o.exe, pid: o.pid, minimized: unsafe { IsIconic(h).as_bool() }, monitor })
            })
            .collect();
        let live: std::collections::HashSet<isize> = out.iter().map(|w| w.hwnd).collect();
        owners.retain(|h, _| live.contains(h));
        out.iter().for_each(|w| note(hwnd(w.hwnd)));
        snapped().retain(|s| live.contains(&s.0));
        out
    }
}

pub fn foreground() -> isize {
    unsafe { id(GetForegroundWindow()) }
}
/// The window itself, or the main one if it is a dialog of it.
pub fn root_owner(h: isize) -> isize {
    unsafe { id(GetAncestor(hwnd(h), GA_ROOTOWNER)) }
}
pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
pub fn exists(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}
/// Is it minimised, by a program that would bring it back at once if asked to?
pub fn rests(h: isize) -> bool {
    unsafe { IsIconic(hwnd(h)).as_bool() && !IsHungAppWindow(hwnd(h)).as_bool() }
}
pub fn activate(h: isize) {
    unsafe {
        let w = hwnd(h);
        // Windows refuses this for programs that run as administrator, but lets us switch to them,
        // which brings them back as well.
        if IsIconic(w).as_bool() && !ShowWindowAsync(w, SW_RESTORE).as_bool() {
            crate::util::earn_foreground();
            SwitchToThisWindow(w, true);
        }
    }
    front(h);
}
/// Give it the keyboard, whatever state it is in.
pub fn front(h: isize) {
    crate::util::earn_foreground();
    unsafe {
        // Bring its open dialog, if there is one.
        let _ = SetForegroundWindow(GetLastActivePopup(hwnd(h)));
    }
}

/// Let whoever wants to come to the front, as far as this is ours to give.
pub fn let_forward() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Where a window ends up when it is dropped somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub monitor: isize,
    /// What will be seen of it, on the desktop.
    pub seen: Rect,
    /// Its real place, which includes the invisible edges that are there to be grabbed.
    place: Rect,
    maximized: bool,
}
fn from(r: RECT) -> Rect {
    rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}
/// Where window `h` goes when it is dropped at that point of the desktop. A maximised one stays
/// maximised and a full-screen one full-screen, so on the screen they are on they go nowhere.
/// Others keep their size.
pub fn landing(h: isize, x: i32, y: i32) -> Option<Landing> {
    unsafe {
        let w = hwnd(h);
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(w, &mut p).ok()?;
        let info = |m: HMONITOR| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(m, &mut i).as_bool().then_some(i)
        };
        let dpi = |m: HMONITOR| {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            x as f32
        };
        let (was, to) = (MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST));
        let (old, new) = (info(was)?, info(to)?);
        let hidden = IsIconic(w).as_bool();
        let maximized = IsZoomed(w).as_bool() || hidden && p.flags.contains(WPF_RESTORETOMAXIMIZED);
        if maximized && !hidden && was == to {
            return None;
        }
        let mut place = from(p.rcNormalPosition);
        let mut edges = [0.0; 4];
        if !hidden && !maximized {
            let mut r = RECT::default();
            GetWindowRect(w, &mut r).ok()?;
            place = from(r);
            if r == old.rcMonitor {
                let all = from(new.rcMonitor);
                return (was != to).then_some(Landing { monitor: id_of(to), seen: all, place: all, maximized });
            }
            let mut q = RECT::default();
            if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_ok() {
                edges = [q.left - r.left, q.top - r.top, r.right - q.right, r.bottom - q.bottom].map(|e| e.max(0) as f32);
            }
        }
        let k = dpi(to) / dpi(was);
        let [l, t, r, b] = edges;
        let seen = land(((place.w - l - r) * k, (place.h - t - b) * k), (x as f32, y as f32), from(new.rcWork));
        let place = rect(seen.x - l * k, seen.y - t * k, seen.w + (l + r) * k, seen.h + (t + b) * k);
        Some(Landing { monitor: id_of(to), seen: if maximized { from(new.rcWork) } else { seen }, place, maximized })
    }
}
/// Move it there. `false` when Windows does not allow it, because the program
/// runs as administrator. A program that hangs moves when it is back.
pub fn move_to(h: isize, l: &Landing) -> bool {
    unsafe {
        let (w, r) = (hwnd(h), l.place);
        if IsIconic(w).as_bool() || IsZoomed(w).as_bool() {
            let p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags: WPF_ASYNCWINDOWPLACEMENT,
                showCmd: SW_SHOWNOACTIVATE.0 as u32,
                rcNormalPosition: RECT { left: r.x as i32, top: r.y as i32, right: r.right() as i32, bottom: r.bottom() as i32 },
                ..Default::default()
            };
            if SetWindowPlacement(w, &p).is_err() {
                return false;
            }
        }
        // On a screen with another scale it changes its size by itself, so it is told twice.
        for _ in 0..2 {
            if SetWindowPos(w, None, r.x as i32, r.y as i32, r.w as i32, r.h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_err() {
                return false;
            }
        }
        if l.maximized {
            let _ = ShowWindowAsync(w, SW_MAXIMIZE);
        }
        true
    }
}
fn id_of(m: HMONITOR) -> isize {
    m.0 as isize
}
pub fn minimize(h: isize) {
    unsafe {
        // A program that runs as administrator does not take this from us, but it does take the command of its own menu.
        if !ShowWindowAsync(hwnd(h), SW_MINIMIZE).as_bool() {
            let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
        }
    }
}
pub fn close(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
    }
}
pub fn hung(h: isize) -> bool {
    unsafe { IsHungAppWindow(hwnd(h)).as_bool() }
}
/// The process that draws the desktop.
pub fn is_shell(pid: u32) -> bool {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut p)) };
    pid == 0 || pid == p
}
/// End a program, but never the desktop.
pub fn end_task(pid: u32) -> bool {
    !is_shell(pid) && end(pid)
}
pub fn end(pid: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return false };
        let r = TerminateProcess(p, 1).is_ok();
        let _ = CloseHandle(p);
        r
    }
}
/// End every process of a program. True when none of them is left.
pub fn end_all(exe: &str) -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut all = true;
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let pid = e.th32ProcessID;
            if crate::util::process_path(pid).is_some_and(|p| p == exe) {
                // One that is gone by now went with its parent.
                all &= end_task(pid) || crate::util::process_path(pid).is_none();
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    all
}
pub fn elevated(pid: u32) -> bool {
    use windows::Win32::Security::*;
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let mut t = HANDLE::default();
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0;
        let ok = OpenProcessToken(p, TOKEN_QUERY, &mut t).is_ok() && GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok();
        let _ = CloseHandle(t);
        let _ = CloseHandle(p);
        !ok || e.TokenIsElevated != 0
    }
}

fn is_fullscreen_window(class: &str, style: WINDOW_STYLE, zoomed: bool, r: RECT, q: RECT) -> bool {
    if matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow" | "IslandWindow" | "Windows.UI.Core.CoreWindow" | "ForegroundStaging" | "MultitaskingViewFrame") {
        return false;
    }
    // Programs that draw their own title bar clear `WS_CAPTION`, or resize to `rcWork` without
    // `WS_MAXIMIZE`, and while the taskbar is hidden `rcWork` is the whole screen.
    // Being maximised alone says nothing: a browser that was maximised still is while it plays a video in full
    // screen, but it has taken its frame off.
    let resizable = style.contains(WS_THICKFRAME);
    let maximised = zoomed || style.contains(WS_MAXIMIZE);
    if maximised && (resizable || style.contains(WS_CAPTION)) || resizable && !style.contains(WS_POPUP) {
        return false;
    }
    r.left <= q.left && r.top <= q.top && r.right >= q.right && r.bottom >= q.bottom
}

/// The monitor a window covers completely, taskbar area included.
pub fn fullscreen(h: isize) -> Option<isize> {
    unsafe {
        let w = hwnd(h);
        if h == 0 || !IsWindowVisible(w).as_bool() || cloaked(w) {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32);
        if overlay_style(ex) {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let m = MonitorFromWindow(w, MONITOR_DEFAULTTONULL);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(m, &mut i).as_bool() {
            return None;
        }
        let style = WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32);
        is_fullscreen_window(&class(w), style, IsZoomed(w).as_bool(), r, i.rcMonitor).then_some(m.0 as isize)
    }
}
/// Does what is visible of a window reach into this part of a monitor (`left, top, right, bottom`)?
pub fn reaches(h: isize, monitor: isize, (l, t, r, b): (i32, i32, i32, i32)) -> bool {
    unsafe {
        let w = hwnd(h);
        // A maximised window hangs a little over the edges, into the next monitor.
        if IsZoomed(w).as_bool() && MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST).0 as isize != monitor {
            return false;
        }
        let mut q = RECT::default();
        // Without the invisible edges that are there to be grabbed.
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_err() && GetWindowRect(w, &mut q).is_err() {
            return false;
        }
        q.left < r && q.right > l && q.top < b && q.bottom > t
    }
}
/// All of a window and the part of it without its invisible edges, as `left, top, right, bottom`.
pub type Frame = ([i32; 4], [i32; 4]);

/// Where the windows are that were snapped to a part of the screen. Once one is minimised, Windows only tells where it
/// was before that. Also those without a title bar (true), which fill the screen in a way of their own.
static SNAPPED: Mutex<Vec<(isize, Frame, bool)>> = Mutex::new(Vec::new());
fn snapped() -> std::sync::MutexGuard<'static, Vec<(isize, Frame, bool)>> {
    SNAPPED.lock().unwrap_or_else(|e| e.into_inner())
}
/// A window that draws all of itself, its title bar too. Windows takes it away without a movement and does not ask `gate`.
pub fn bare(h: isize) -> bool {
    unsafe { GetWindowLongW(hwnd(h), GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0 }
}
/// Remember the place of a window if it is snapped, and forget it if it no longer is.
fn note(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            return;
        }
        let bare = bare(id(h));
        let place = if bare || IsWindowArranged(h).as_bool() && !IsZoomed(h).as_bool() { frame(id(h)) } else { None };
        let mut all = snapped();
        all.retain(|s| s.0 != id(h));
        all.extend(place.map(|p| (id(h), p, bare)));
    }
}
/// How large a minimised window is once it is back. Windows keeps its last picture at that size, but when asked for the
/// size tells that of the button it has become.
pub fn resting_size(h: isize) -> Option<(i32, i32)> {
    if !unsafe { IsIconic(hwnd(h)).as_bool() } {
        return None;
    }
    let [l, t, r, b] = frame(h)?.0;
    Some((r - l, b - t))
}
/// For a minimised window this is where it will come back.
pub fn frame(h: isize) -> Option<Frame> {
    unsafe {
        let w = hwnd(h);
        let flat = |r: RECT| [r.left, r.top, r.right, r.bottom];
        let (mut all, mut seen) = (RECT::default(), RECT::default());
        if !IsIconic(w).as_bool() {
            GetWindowRect(w, &mut all).ok()?;
            DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as _, size_of::<RECT>() as u32).ok()?;
            // A maximised window hangs over the edges of its screen.
            if IsZoomed(w).as_bool() {
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
                    let _ = IntersectRect(&mut seen, &seen.clone(), &i.rcMonitor);
                }
            }
            return Some((flat(all), flat(seen)));
        }
        if let Some(s) = snapped().iter().find(|s| s.0 == h) {
            return Some(s.1);
        }
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetWindowPlacement(w, &mut p).ok()?;
        if !GetMonitorInfoW(MonitorFromRect(&p.rcNormalPosition, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
            return None;
        }
        let edge = GetSystemMetricsForDpi(SM_CXSIZEFRAME, GetDpiForWindow(w)) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, GetDpiForWindow(w));
        if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
            seen = i.rcWork;
            all = RECT { left: seen.left - edge, top: seen.top - edge, right: seen.right + edge, bottom: seen.bottom + edge };
        } else {
            // Counted from the corner of the work area.
            all = p.rcNormalPosition;
            let _ = OffsetRect(&mut all, i.rcWork.left - i.rcMonitor.left, i.rcWork.top - i.rcMonitor.top);
            // One pixel of the frame can be seen.
            let thick = GetWindowLongW(w, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
            let hidden = if thick { edge - 1 } else { 0 };
            seen = RECT { left: all.left + hidden, top: all.top, right: all.right - hidden, bottom: all.bottom - hidden };
        }
        Some((flat(all), flat(seen)))
    }
}
/// The desktop with its wallpaper and icons, and where it is: `left, top, right, bottom`.
pub fn desktop() -> Option<(isize, [i32; 4])> {
    unsafe {
        let h = FindWindowW(w!("Progman"), None).ok()?;
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        Some((id(h), [r.left, r.top, r.right, r.bottom]))
    }
}
/// What can be seen in this part of the desktop below our own windows, the lowest first. `without`: as if this one
/// were not there.
pub fn behind((l, t, r, b): (i32, i32, i32, i32), without: isize) -> Vec<(isize, [i32; 4])> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                (*(l.0 as *mut Vec<HWND>)).push(h);
            }
        }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::with_capacity(64);
    let mut out = vec![];
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
        let ours = GetCurrentProcessId();
        for h in all.into_iter().filter(|h| id(*h) != without) {
            let mut q = RECT::default();
            let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
            let mut seen = RECT::default();
            // The invisible edges of a window do not count, nor how far a maximised one hangs over its place.
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as _, size_of::<RECT>() as u32).is_err() && GetWindowRect(h, &mut seen).is_err() {
                continue;
            }
            if IsZoomed(h).as_bool() {
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
                    let _ = IntersectRect(&mut seen, &seen.clone(), &i.rcWork);
                }
            }
            if GetWindowRect(h, &mut q).is_err() || seen.left >= r || seen.right <= l || seen.top >= b || seen.bottom <= t || pid(h) == ours || click_through(ex) || cloaked(h) {
                continue;
            }
            if matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                continue;
            }
            out.push((id(h), [q.left, q.top, q.right, q.bottom]));
            // Nothing shows through a window that fills all of it.
            if IsZoomed(h).as_bool() && !ex.contains(WS_EX_LAYERED) && q.left <= l && q.right >= r && q.top <= t && q.bottom >= b {
                out.reverse();
                return out;
            }
        }
    }
    out.extend(desktop());
    out.reverse();
    out
}
/// Windows itself says a full-screen game is running.
pub fn game_running() -> bool {
    unsafe { SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN) }
}
/// Windows keeps a list of the games it has seen, for its Game Bar and Game Mode. It knows those that come from no shop
/// and those that fill the screen with an ordinary window. `exe` is a full path in small letters.
pub fn listed_game(exe: &str) -> bool {
    const LIST: &str = r"System\GameConfigStore\Children";
    /// A game started for the first time may join the list a moment later, so a no is asked about again.
    const AGAIN: Duration = Duration::from_secs(5);
    thread_local!(static LAST: RefCell<(String, bool, Option<Instant>)> = const { RefCell::new((String::new(), false, None)) });
    if exe.is_empty() {
        return false;
    }
    LAST.with_borrow_mut(|last| {
        if last.0 != exe || !last.1 && last.2.is_none_or(|t| t.elapsed() > AGAIN) {
            let yes = reg_keys(HKEY_CURRENT_USER, LIST).iter().any(|k| reg_text(HKEY_CURRENT_USER, &format!("{LIST}\\{k}"), "MatchedExeFullPath").is_some_and(|p| p.to_lowercase() == exe));
            *last = (exe.into(), yes, Some(Instant::now()));
        }
        last.1
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Something appeared, disappeared, moved between desktops, was dropped somewhere or minimised.
    List,
    /// Another process took the foreground.
    Foreground,
    /// This window is about to be minimised (true) or to come back, and waits for `let_go`.
    Leaving(isize, bool),
    /// This window was minimised and nobody was asked before.
    Gone(isize),
    /// The window in front moved or changed size; only with `FOLLOW`.
    Moved,
    /// A taskbar window of Explorer was shown.
    Taskbar,
    /// Explorer shows one of its small bubbles, which may be the one for the brightness.
    Bubble(isize),
}

/// Report `Change::Moved` as well.
pub static FOLLOW: AtomicBool = AtomicBool::new(false);
/// While a window is dragged it moves with every step of the mouse; this often is enough.
const MOVES: Duration = Duration::from_millis(15);

thread_local! {
    static POST: RefCell<Option<Post<Change>>> = const { RefCell::new(None) };
    static FOLLOWED: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    static MOVED: Cell<Option<Instant>> = const { Cell::new(None) };
    static SHELL: Cell<u32> = const { Cell::new(0) };
    static SHOWN: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The window that waits, 0 if none does, whether its place is covered, and since when it waits.
static WAITING: (Mutex<(isize, bool, Option<Instant>)>, Condvar) = (Mutex::new((0, false, None)), Condvar::new());
/// If nobody answers it goes on by itself. Windows waits no longer than 100 ms.
const PATIENCE: Duration = Duration::from_millis(90);
/// Until something is on the screen it takes this much of it.
const TO_SHOW: Duration = Duration::from_millis(40);

/// Does this window wait for `let_go` long enough for something to be shown before?
pub fn waits(h: isize) -> bool {
    let w = WAITING.0.lock().unwrap_or_else(|e| e.into_inner());
    w.0 == h && w.2.is_some_and(|t| t.elapsed() < PATIENCE - TO_SHOW)
}

/// The answer to `Change::Leaving`. `covered`: something lies over the place of the window for as long as Windows moves it.
/// `false` if it came too late.
pub fn let_go(h: isize, covered: bool) -> bool {
    let mut w = WAITING.0.lock().unwrap_or_else(|e| e.into_inner());
    let in_time = w.0 == h;
    if in_time {
        *w = (0, covered, None);
        WAITING.1.notify_all();
    }
    in_time
}
/// Windows asks its shell where a window goes when it is minimised, and where it comes from. Until that is answered
/// nothing on the screen changes, so there is time to lay a picture over it.
unsafe extern "system" fn gate(w: HWND, m: u32, what: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m != SHELL.get() || what.0 as u32 & 0x7fff != HSHELL_GETMINRECT || l.0 == 0 {
            return DefWindowProcW(w, m, what, l);
        }
        let info = &mut *(l.0 as *mut SHELLHOOKINFO);
        let h = id(info.hwnd);
        *WAITING.0.lock().unwrap_or_else(|e| e.into_inner()) = (h, false, Some(Instant::now()));
        POST.with_borrow(|p| p.as_ref().map(|p| p(Change::Leaving(h, IsIconic(info.hwnd).as_bool()))));
        let waits = WAITING.0.lock().unwrap_or_else(|e| e.into_inner());
        let covered = WAITING.1.wait_timeout_while(waits, PATIENCE, |w| w.0 == h).is_ok_and(|(mut w, _)| std::mem::take(&mut *w).1);
        let Some((_, [l, t, r, b])) = frame(h).filter(|_| covered) else { return LRESULT(0) };
        // The movement of Windows cannot be turned off any more, but under the cover nobody sees it.
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        info.rc = RECT { left: x - 8, top: y - 8, right: x + 8, bottom: y + 8 };
        LRESULT(1)
    }
}
/// The window that is asked. Belongs to the thread that calls this.
fn ask_us() -> Result<()> {
    unsafe {
        let name = w!("SmoothShellGate");
        let hi = GetModuleHandleW(None)?;
        SHELL.set(RegisterWindowMessageW(w!("SHELLHOOK")));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(gate), hInstance: hi.into(), lpszClassName: name, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, name, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        RegisterShellHookWindow(h).ok()
    }
}

/// Watch for what the shell hook does not report. Runs on its own thread; costs nothing while nothing happens.
pub fn watch(post: Post<Change>) {
    unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
        if obj != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
            return;
        }
        let what = match ev {
            EVENT_SYSTEM_FOREGROUND => {
                follow(h);
                Change::Foreground
            }
            // By now some have given themselves a title bar, too late to be asked about.
            EVENT_SYSTEM_MINIMIZESTART if snapped().iter().any(|s| s.0 == id(h) && s.2) => Change::Gone(id(h)),
            // It may be on another screen now, which changes the list.
            EVENT_SYSTEM_MOVESIZEEND => Change::List,
            EVENT_OBJECT_LOCATIONCHANGE => {
                let now = Instant::now();
                if unsafe { GetAncestor(h, GA_ROOT) } != h {
                    return;
                }
                // Nothing else tells when a window is snapped with the keyboard.
                note(h);
                if !FOLLOW.load(Relaxed) || MOVED.get().is_some_and(|t| now - t < MOVES) {
                    return;
                }
                MOVED.set(Some(now));
                Change::Moved
            }
            EVENT_OBJECT_SHOW if class(h) == "XamlExplorerHostIslandWindow" => Change::Bubble(id(h)),
            EVENT_OBJECT_SHOW => {
                if !matches!(class(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                    return;
                }
                // Explorer may show it as often as we hide it. Whoever hears of it looks again a little later.
                let now = Instant::now();
                if SHOWN.get().is_some_and(|t| now - t < MOVES) {
                    return;
                }
                SHOWN.set(Some(now));
                Change::Taskbar
            }
            _ => Change::List,
        };
        POST.with_borrow(|p| {
            if let Some(p) = p {
                p(what)
            }
        });
    }
    /// Places are reported for everything that moves, the pointer included, so listen to one thread only.
    fn follow(h: HWND) {
        unsafe {
            if let Some(old) = FOLLOWED.take() {
                let _ = UnhookWinEvent(old);
            }
            let thread = GetWindowThreadProcessId(h, None);
            if thread != 0 {
                let e = EVENT_OBJECT_LOCATIONCHANGE;
                FOLLOWED.set(Some(SetWinEventHook(e, e, None, Some(hook), 0, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)));
            }
        }
    }
    crate::util::thread("windows", move || unsafe {
        // Windows waits a tenth of a second for the answer of `gate`, however busy the computer is.
        crate::util::first_in_line();
        POST.set(Some(post));
        for (a, b) in [
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW),
        ] {
            SetWinEventHook(a, b, None, Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        // Without it windows go and come the way Windows does it.
        let _ = ask_us();
        follow(GetForegroundWindow());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
}

/// A readable name for a program without one: its file description, else the file name.
pub fn describe(exe: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    let read = || unsafe {
        let p = HSTRING::from(exe);
        let n = GetFileVersionInfoSizeW(&p, None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut q, mut len) = (std::ptr::null_mut(), 0u32);
        if !VerQueryValueW(b.as_ptr() as _, w!(r"\VarFileInfo\Translation"), &mut q, &mut len).as_bool() || len < 4 {
            return None;
        }
        let t = std::slice::from_raw_parts(q as *const u16, 2);
        let key = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", t[0], t[1]));
        if !VerQueryValueW(b.as_ptr() as _, &key, &mut q, &mut len).as_bool() || len < 2 {
            return None;
        }
        let s = text(std::slice::from_raw_parts(q as *const u16, len as usize));
        (!s.trim().is_empty()).then(|| s.trim().to_string())
    };
    read().unwrap_or_else(|| file_stem(exe))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_program_windows_never_saw_as_a_game_is_not_listed() {
        assert!(!listed_game(""));
        assert!(!listed_game(r"c:\windows\explorer.exe"));
    }
    #[test]
    #[ignore = "needs a computer that has played something"]
    fn games_windows_has_seen_are_listed() {
        let list = r"System\GameConfigStore\Children";
        let all: Vec<_> = reg_keys(HKEY_CURRENT_USER, list).iter().filter_map(|k| reg_text(HKEY_CURRENT_USER, &format!("{list}\\{k}"), "MatchedExeFullPath")).collect();
        assert!(!all.is_empty());
        for p in all {
            assert!(listed_game(&p.to_lowercase()), "{p}");
        }
    }
    #[test]
    fn borderless_maximised_windows_are_not_full_screen() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1600 };
        let over = RECT { left: -7, top: -7, right: 2567, bottom: 1607 };
        assert!(is_fullscreen_window("Chrome_WidgetWin_1", WS_POPUP, false, screen, screen));
        assert!(is_fullscreen_window("UnityWndClass", WINDOW_STYLE(0), false, screen, screen));
        assert!(is_fullscreen_window("Chrome_WidgetWin_1", WS_MAXIMIZE | WS_SYSMENU, true, screen, screen), "a video in a browser that was maximised");
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE, true, over, screen));
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE, true, screen, screen));
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_THICKFRAME, false, screen, screen));
        assert!(!is_fullscreen_window("IslandWindow", WS_POPUP, false, screen, screen));
        assert!(!is_fullscreen_window("Windows.UI.Core.CoreWindow", WS_POPUP, false, screen, screen));
    }
    #[test]
    fn click_through_and_overlay_styles() {
        assert!(click_through(WS_EX_TRANSPARENT | WS_EX_LAYERED));
        assert!(click_through(WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST));
        assert!(!click_through(WS_EX_TRANSPARENT));
        assert!(!click_through(WS_EX_LAYERED));
        assert!(!click_through(WINDOW_EX_STYLE(0)));
        assert!(overlay_style(WS_EX_TRANSPARENT | WS_EX_LAYERED));
        assert!(overlay_style(WS_EX_NOACTIVATE));
        assert!(!overlay_style(WS_EX_TOOLWINDOW));
        assert!(!overlay_style(WS_EX_TOPMOST));
    }
}
