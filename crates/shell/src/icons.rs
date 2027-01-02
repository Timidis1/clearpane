//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image, vault, wins};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Are they seen on a light ground? Some apps have another picture for it.
pub static LIGHT: AtomicBool = AtomicBool::new(false);

/// Do full squares get round corners?
pub static ROUND: AtomicBool = AtomicBool::new(false);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";
/// Pictures in notifications, larger than those of people.
pub const SCENE: &str = "scene:";
/// Pictures from the menus of other programs, by page and place.
pub const EXTRA: &str = "extra:";
pub fn extra(page: usize, n: usize) -> String {
    format!("{EXTRA}{page}:{n}")
}

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// Pictures of people and their servers, by their address. They are not kept on the disk.
pub const LINK: &str = "link:";
/// Emblems of teams, by their address.
pub const LOGO: &str = "logo:";
const DARK: &str = "dark:";
/// `dark`: the one made for a dark background, if there is one.
pub fn logo_key(url: &str, dark: bool) -> String {
    format!("{LOGO}{}{url}", if dark { DARK } else { "" })
}
/// They hardly ever change, so each is fetched once.
fn logo(url: &str) -> Option<Pixels> {
    let file = smooth_platform::util::data_dir().join("logos").join(format!("{:016x}.png", crate::jobs::hash(url)));
    if let Ok(p) = image::load(&file.to_string_lossy(), 96) {
        return Some(p);
    }
    let p = image::decode(&smooth_platform::web::fetch(url, 1 << 20, |_| {}).ok()?, 96).ok()?;
    let _ = std::fs::create_dir_all(file.parent()?);
    let _ = image::save_png(&file, &p);
    Some(p)
}

/// It may take long to get this one: it is on the internet, or a file on a disk that may be asleep.
pub fn slow(key: &str) -> bool {
    [LINK, LOGO, FACE, SCENE, BIG, "preview:", "wall:"].iter().any(|p| key.starts_with(p)) || key.contains(":\\") && !key.to_lowercase().ends_with(".exe")
}

/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    // Windows cannot look into the pictures that were copied.
    let ours = |p, max| vault::ours(p).then(|| image::decode(&vault::read(p).ok()?, max).ok()).flatten();
    if let Some(p) = key.strip_prefix("preview:") {
        return ours(p, 256).or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(BIG) {
        let big = crate::jobs::BIG;
        return ours(p, big).or_else(|| image::load(p, big).ok()).or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(u) = key.strip_prefix(LOGO) {
        return match u.strip_prefix(DARK) {
            Some(u) => logo(&u.replacen("/500/", "/500-dark/", 1)).or_else(|| logo(u)),
            None => logo(u),
        };
    }
    if let Some(u) = key.strip_prefix(LINK) {
        return image::decode(&smooth_platform::web::fetch(u, 1 << 20, |_| {}).ok()?, 96).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if let Some(p) = key.strip_prefix(SCENE) {
        return image::load(p, 720).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let round = |p| if ROUND.load(Relaxed) { image::round_off(p) } else { p };
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, SIZE.load(Relaxed).max(96) as u32).ok().map(round);
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| matches!(ext.as_str(), "exe" | "lnk") && !apps::has_icon(key)).and_then(wins::icon);
    let app = || apps::icon(key, SIZE.load(Relaxed), LIGHT.load(Relaxed));
    own.or_else(app).or_else(|| apps::sender_icon(key)).or_else(|| window.and_then(wins::icon)).map(round)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icons_of_apps_do_not_wait_for_files() {
        for app in ["Chrome", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", r"C:\Games\Play.EXE", "steam://rungameid/1"] {
            assert!(!slow(app), "{app}");
        }
        for other in ["link:https://a.b/c.png", "logo:dark:https://a.b/c.png", r"preview:C:\a.exe", r"E:\Old\Letter.txt", r"D:\Folder"] {
            assert!(slow(other), "{other}");
        }
    }
}
