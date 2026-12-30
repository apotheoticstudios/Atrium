//! The bar above a website, with **Back**, **Forward** and **Reload**. It is a page of Atrium in a
//! window of its own inside the window of the site, and the website gets the room below it. Like
//! the card in `progress.rs`, it can ask for nothing: its buttons are addresses that never open.
//!
//! Only Windows has it. Tauri cannot make the page of a window smaller on a Mac, and to have two
//! pages in one window it needs its feature `unstable`, which changes every window of Atrium.
use super::sites;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
};
use tauri::{
    webview::{Color, PageLoadEvent},
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Rect, Url, Webview, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

/// The style of the page has the same height.
const HEIGHT: f64 = 36.0;

/// What the bar shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shown {
    /// The site of the page, without the rest of its address.
    pub host: String,
    pub back: bool,
    pub forward: bool,
    pub loading: bool,
    /// The page cannot be reached, which the bar says in the place of the website.
    pub failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Back,
    Forward,
    Reload,
    Stop,
}
/// The button that an address of the bar stands for.
fn pressed(url: &Url) -> Option<Press> {
    Some(match url.path() {
        "/back" => Press::Back,
        "/forward" => Press::Forward,
        "/reload" => Press::Reload,
        "/stop" => Press::Stop,
        _ => return None,
    })
}

/// By the window of the site. Whoever has this must not ask a window for anything, since the
/// thread of the windows waits for it too.
static ALL: Mutex<BTreeMap<String, Shown>> = Mutex::new(BTreeMap::new());
fn all() -> MutexGuard<'static, BTreeMap<String, Shown>> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}
fn name(label: &str) -> String {
    format!("bar:{label}")
}
/// The window that a bar belongs to.
pub fn owner(bar: &str) -> Option<&str> {
    bar.strip_prefix("bar:")
}

/// A window begins to load its first page.
pub fn opening(label: &str, host: &str) {
    let first = Shown {
        host: host.into(),
        back: false,
        forward: false,
        loading: true,
        failed: false,
    };
    all().insert(label.into(), first);
}
pub fn closed(label: &str) {
    all().remove(label);
}
/// Something is different in the window of a site. Others have no bar.
pub fn tell(app: &AppHandle, label: &str, change: impl FnOnce(&mut Shown)) {
    {
        let mut all = all();
        let Some(one) = all.get_mut(label) else {
            return;
        };
        let before = one.clone();
        change(one);
        if *one == before {
            return;
        }
    }
    let (app, label) = (app.clone(), label.to_owned());
    // Not from inside the event of the window.
    thread::spawn(move || draw(&app, &label));
}

fn draw(app: &AppHandle, label: &str) {
    // Of two at once, the last one has to show what is true by then.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let shown = all().get(label).cloned();
    let Some((shown, bar)) = shown.zip(app.get_webview_window(&name(label))) else {
        return;
    };
    if let Ok(shown) = serde_json::to_string(&shown) {
        let _ = bar.eval(format!("window.bar?.({shown})"));
    }
    let (handle, label) = (app.clone(), label.to_owned());
    let _ = app.run_on_main_thread(move || moved(&handle, &label));
}

/// The room of the bar and that of the website, from the top, in a window with this height.
fn split(height: u32, scale: f64, failed: bool, full: bool) -> (u32, u32) {
    let bar = match (failed, full) {
        // The bar says in the place of the website that it cannot be reached.
        (true, _) => height,
        // A video that fills the screen needs all of it.
        (_, true) => 0,
        _ => ((HEIGHT * scale).round() as u32).min(height),
    };
    (bar, height - bar)
}
/// The window of a site has another size. Windows then gives all of it to the website first. This
/// has to run on the thread of the windows, so that the last size counts.
pub fn moved(app: &AppHandle, label: &str) {
    let Some(failed) = all().get(label).map(|one| one.failed) else {
        return;
    };
    let bar = app.get_webview_window(&name(label));
    let Some((window, bar)) = app.get_webview_window(label).zip(bar) else {
        return;
    };
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    if let Err(error) = place(&window, &bar, failed) {
        atrium_storage::logs::error(format!("Bar of a site: {error}"));
    }
}
fn place(window: &WebviewWindow, bar: &WebviewWindow, failed: bool) -> tauri::Result<()> {
    let PhysicalSize { width, height } = window.inner_size()?;
    let full = window.is_fullscreen()?;
    let (above, below) = split(height, window.scale_factor()?, failed, full);
    bar.set_position(PhysicalPosition::new(0, 0))?;
    bar.set_size(PhysicalSize::new(width, above))?;
    page(window).set_bounds(Rect {
        position: PhysicalPosition::new(0, above as i32).into(),
        size: PhysicalSize::new(width, below).into(),
    })
}
fn page(window: &WebviewWindow) -> &Webview {
    window.as_ref()
}

/// Puts the bar into the window of a site. Without it, the website has all the room.
pub fn open(window: &WebviewWindow) -> tauri::Result<()> {
    let label = window.label().to_owned();
    let app = window.app_handle();
    let size = window
        .inner_size()?
        .to_logical::<f64>(window.scale_factor()?);
    let url = WebviewUrl::App("sitebar.html".into());
    let bar = WebviewWindowBuilder::new(app, name(&label), url);
    // It then moves along with the window, and never gets out of it.
    #[cfg(windows)]
    let bar = bar.parent_raw(window.hwnd()?);
    #[cfg(not(windows))]
    let bar = bar.parent(window)?;
    let (site, handle) = (window.clone(), app.clone());
    bar.title("Atrium")
        .position(0.0, 0.0)
        .inner_size(size.width, HEIGHT)
        .decorations(false)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .background_color(Color(0x1b, 0x1c, 0x1c, 0xff))
        .disable_drag_drop_handler()
        // F5 is for the website.
        .browser_accelerator_keys(false)
        .on_navigation(move |url| {
            if let Some(what) = pressed(url) {
                let site = site.clone();
                // Not from inside the event of the bar.
                thread::spawn(move || press(&site, what));
            }
            url.path() == "/sitebar.html"
        })
        .on_page_load(move |_, load| {
            if load.event() == PageLoadEvent::Finished {
                let (app, label) = (handle.clone(), label.clone());
                thread::spawn(move || draw(&app, &label));
            }
        })
        .build()
        .map(drop)
}
fn press(window: &WebviewWindow, what: Press) {
    if what == Press::Stop {
        tell(window.app_handle(), window.label(), |one| {
            one.loading = false
        });
    }
    #[cfg(windows)]
    super::webview2::press(window, what);
    // The keys are for the website again.
    let _ = page(window).set_focus();
}
/// The page of a window is at this address now.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn host(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    url.host_str().map(|host| sites::plain(host).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_buttons_of_the_bar_do_something() {
        let press = |text: &str| pressed(&Url::parse(text).unwrap());
        assert_eq!(press("http://tauri.localhost/back"), Some(Press::Back));
        assert_eq!(
            press("http://tauri.localhost/forward"),
            Some(Press::Forward)
        );
        assert_eq!(press("http://tauri.localhost/reload"), Some(Press::Reload));
        assert_eq!(press("tauri://localhost/stop"), Some(Press::Stop));
        for none in ["/sitebar.html", "/", "/back/x", "/hide", "/?/back"] {
            assert_eq!(press(&format!("http://tauri.localhost{none}")), None);
        }
    }

    #[test]
    fn the_bar_and_the_website_share_the_window_without_a_gap() {
        assert_eq!(split(800, 1.0, false, false), (36, 764));
        assert_eq!(split(1200, 1.5, false, false), (54, 1146));
        assert_eq!(split(1000, 1.75, false, false), (63, 937));
        assert_eq!(split(800, 1.0, true, false), (800, 0));
        assert_eq!(split(20, 1.0, false, false), (20, 0));
        assert_eq!(split(800, 1.5, false, true), (0, 800));
        assert_eq!(split(800, 1.5, true, true), (800, 0));
    }

    #[test]
    fn the_bar_names_only_the_site() {
        let at = |address| host(address);
        let long = "https://me:key@www.mods.example/files/1?token=2#top";
        assert_eq!(at(long).as_deref(), Some("mods.example"));
        assert_eq!(
            at("https://files.mods.example/").as_deref(),
            Some("files.mods.example")
        );
        // A letter that only looks like another one shows.
        assert_eq!(
            at("https://mоds.example/").as_deref(),
            Some("xn--mds-sed.example")
        );
        assert_eq!(at("about:blank"), None);
        assert_eq!(at(""), None);
        assert_eq!(owner(&name("site:mods_example")), Some("site:mods_example"));
        assert_eq!(owner("progress:site:mods_example"), None);
    }
}
