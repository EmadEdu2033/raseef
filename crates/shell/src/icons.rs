//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image, wins};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Logos of services whose programs may not be here.
const LOGO: &str = "logo:";
pub fn logo(maker: &str) -> Option<String> {
    logo_file(maker).map(|_| format!("{LOGO}{maker}"))
}
fn logo_file(maker: &str) -> Option<&'static [u8]> {
    match maker {
        "Claude" => Some(include_bytes!("../res/logos/claude.png")),
        "Codex" => Some(include_bytes!("../res/logos/codex.png")),
        "Antigravity" => Some(include_bytes!("../res/logos/antigravity.png")),
        _ => None,
    }
}

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// The picture of an app that has these windows open. What has no icon of its own takes that of its window,
/// as on the taskbar of Windows. Slow; runs on a worker thread.
pub fn load_app(key: &str, windows: &[isize]) -> Option<Pixels> {
    if windows.is_empty() {
        return load(key);
    }
    let own = if apps::faceless(key) { None } else { load(key) };
    own.or_else(|| {
        // A window that has just opened gets its icon a moment later.
        [0, 300, 900].into_iter().find_map(|wait| {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            windows.iter().find_map(|w| wins::icon(*w, SIZE.load(Relaxed)))
        })
    })
    .or_else(|| load(key))
}

/// Slow; runs on a worker thread.
pub fn load(key: &str) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if let Some(m) = key.strip_prefix(LOGO) {
        return image::decode(logo_file(m)?, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    apps::icon(key, SIZE.load(Relaxed)).or_else(|| apps::sender_icon(key))
}
