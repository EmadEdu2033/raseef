//! The small bubble in which Windows shows the volume or the brightness.
//!
//! Explorer keeps one window for it and only shows and hides that. Hiding it once it is there comes too late: it has
//! been seen by then. So it is made fully transparent beforehand, and can be seen only when it has something to say
//! that is not said by us.
use crate::util::{hwnd, monitors, Monitor};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("XamlExplorerHostIslandWindow");

fn all() -> Vec<isize> {
    let (mut out, mut after) = (vec![], None);
    while let Ok(h) = unsafe { FindWindowExW(None, after, CLASS, None) } {
        out.push(h.0 as isize);
        after = Some(h);
    }
    out
}
fn place(h: isize) -> Option<((i32, i32, i32, i32), Monitor)> {
    let (mut r, m) = (RECT::default(), unsafe { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST) });
    unsafe { GetWindowRect(hwnd(h), &mut r).ok()? };
    let s = monitors().into_iter().find(|s| s.id == m.0 as isize)?;
    Some(((r.left, r.top, r.right, r.bottom), s))
}
/// Low and wide, in the middle above the taskbar? The same kind of window holds much larger things.
pub fn is_one(h: isize) -> bool {
    place(h).is_some_and(|(r, s)| shaped(r, &s))
}
fn shaped((l, t, r, b): (i32, i32, i32, i32), s: &Monitor) -> bool {
    let (w, h) = ((r - l) as f32 / s.scale, (b - t) as f32 / s.scale);
    (40.0..110.0).contains(&h) && (120.0..420.0).contains(&w) && ((l + r) / 2 - (s.x + s.w / 2)).abs() <= 4 && t > s.y + s.h / 2
}
/// The one for the brightness has no number beside its line, so it is the narrowest.
pub fn is_brightness(h: isize) -> bool {
    place(h).is_some_and(|(r, s)| shaped(r, &s) && narrow(r, &s))
}
fn narrow((l, _, r, _): (i32, i32, i32, i32), s: &Monitor) -> bool {
    // 212 for the brightness, 234 for the volume, and 169 before anything is in it.
    (r - l) as f32 / s.scale < 223.0
}
pub fn shown(h: isize) -> bool {
    unsafe { IsWindowVisible(hwnd(h)).as_bool() }
}
fn layered(h: isize) -> bool {
    unsafe { GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0 }
}

/// Let it be seen, or not.
pub fn veil(h: isize, on: bool) {
    let alpha = if on { 0 } else { 255 };
    if layered(h) {
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd(h), COLORREF(0), alpha, LWA_ALPHA);
        }
    } else if on {
        // This waits for Explorer.
        crate::taskbar::ask(move || unsafe {
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(hwnd(h), COLORREF(0), alpha, LWA_ALPHA);
        });
    }
}
/// Before it is shown for the first time.
pub fn veil_all() {
    all().into_iter().filter(|h| is_one(*h)).for_each(|h| veil(h, true));
}
/// Leave everything the way Explorer made it. Safe to call at any time, from any process, but it waits for Explorer.
pub fn give_back() {
    for h in all().into_iter().filter(|h| layered(*h) && is_one(*h)) {
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd(h), COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as isize));
        }
    }
}
pub fn hide(h: isize) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), SW_HIDE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_small_bubble_in_the_middle_is_taken_for_the_level() {
        let s = Monitor { id: 1, name: String::new(), x: 0, y: 0, w: 1366, h: 768, scale: 1.0, primary: true };
        assert!(shaped((566, 658, 800, 720), &s));
        assert!(shaped((577, 659, 789, 720), &s));
        assert!(!shaped((0, 0, 1366, 768), &s), "the task view");
        assert!(!shaped((400, 200, 966, 500), &s), "Alt+Tab");
        assert!(!shaped((1000, 658, 1234, 720), &s));
    }
    #[test]
    fn the_brightness_has_the_narrow_one() {
        let s = |scale| Monitor { id: 1, name: String::new(), x: 0, y: 0, w: 1366, h: 768, scale, primary: true };
        assert!(narrow((577, 659, 789, 720), &s(1.0)));
        assert!(!narrow((566, 658, 800, 720), &s(1.0)), "the volume");
        assert!(narrow((524, 640, 842, 732), &s(1.5)));
        assert!(!narrow((507, 640, 858, 732), &s(1.5)), "the volume");
    }
}
