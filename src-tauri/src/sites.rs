//! Windows with the websites that the user added. Each one stays on its site, and what it saves is
//! kept apart from the library. A page in it can ask Atrium for nothing. Atrium takes the archives
//! that people download there, and never presses anything itself.
use super::{bar, browse, downloads, progress, work};
use atrium_online::{Details, NO_MOD};
use atrium_storage::Failure;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    webview::{
        DownloadEvent, NewWindowFeatures, NewWindowResponse, PageLoadEvent, PermissionResponse,
    },
    AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
};

/// The only window with commands. The capability has the same name in it.
const MAIN: &str = "main";
/// Those that wry has by default, but for `msSmartScreenProtection`, which it would turn off.
const ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI";
/// Names what these windows save on a Mac, which has no folder for it.
#[cfg(target_os = "macos")]
const STORE: [u8; 16] = *b"atrium/sites/\0\0\x01";
/// Where they keep the size that the user gave one.
const SIZE: &str = "size.json";
/// A page that leads away this often in this time would go on forever.
const AWAY: (usize, Duration) = (3, Duration::from_secs(10));

/// Whether a window with this label may use commands.
pub fn may_ask(label: &str) -> bool {
    label == MAIN
}

const LOCAL: [&str; 5] = [".local", ".localhost", ".internal", ".lan", ".home.arpa"];
/// Reads the host that the user entered.
fn address(host: &str) -> Result<Url, Failure> {
    let url = Url::parse(&format!("https://{host}/")).ok();
    // Anything more than a host reads as something else, and an IP address has no domain.
    let good = !host.ends_with('.') && !host.contains('_') && host.contains('.');
    // These are only ever in the network at home.
    let good = good && !LOCAL.iter().any(|end| host.ends_with(end));
    url.filter(|url| good && url.domain() == Some(host))
        .ok_or_else(|| Failure::new("INVALID_ADDRESS", "This isn't a web address."))
}
pub fn plain(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}
/// Whether an address is on a site or one of its subdomains.
fn is_inside(site: &str, url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let before = host.strip_suffix(plain(site));
    url.scheme() == "https" && before.is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
}
/// Whether an address has no sign-in in it, and leads to where every website is.
fn is_open(url: &Url) -> bool {
    url.username().is_empty() && url.password().is_none() && url.port().is_none()
}
/// Says where people are, which the title of the page could lie about.
fn title(url: &Url) -> String {
    format!("{} - Atrium", plain(url.host_str().unwrap_or("Website")))
}
fn label(site: &str) -> String {
    // No host has an underscore, so no two sites have the same label.
    format!("site:{}", plain(site).replace('.', "_"))
}

/// The site where a free account has to begin its downloads.
const NEXUS: &str = "nexusmods.com";
/// The file that its window is open for.
static EXPECTED: Mutex<Option<Details>> = Mutex::new(None);
/// Counts what this window was asked for, so that an answer from before opens nothing any more.
static TURN: AtomicUsize = AtomicUsize::new(0);
fn expected() -> MutexGuard<'static, Option<Details>> {
    EXPECTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What happens with an address that a page wants to open.
#[derive(Debug, PartialEq)]
enum Way {
    Here,
    /// The same page, but encrypted.
    Safer(Url),
    Browser,
    /// It hands a download to Atrium, as it also can from the browser.
    Link,
    Nowhere,
}
/// Another site may load at first, since a download can come from there. If it turns out to be a
/// page, `Place::leave` ends that.
fn way(site: &str, url: &Url) -> Way {
    match url.scheme() {
        "https" => Way::Here,
        "about" if ["blank", "srcdoc"].contains(&url.path()) => Way::Here,
        "http" => {
            let mut safer = url.clone();
            let changed = safer.set_scheme("https").is_ok();
            if changed && url.port().is_none() && is_inside(site, &safer) {
                Way::Safer(safer)
            } else {
                Way::Browser
            }
        }
        "nxm" if plain(site) == NEXUS => Way::Link,
        _ => Way::Nowhere,
    }
}
/// Whether an address looks like a download instead of a page.
fn is_archive(url: &Url) -> bool {
    let name = url.path().to_ascii_lowercase();
    [".zip", ".7z", ".rar"]
        .iter()
        .any(|end| name.ends_with(end))
}

/// Where one window is.
struct Place {
    site: String,
    /// A small window that the site opened, such as one to sign in. It can go to other sites.
    popup: bool,
    /// The last page of the site. The address can have secrets in it, so it is only kept here.
    page: Mutex<Option<Url>>,
    left: Mutex<Vec<Instant>>,
}
impl Place {
    /// Takes a link of Nexus Mods, but not from the page of somebody else.
    fn follow(&self, app: &AppHandle, link: &Url) {
        let page = self.page.lock().unwrap_or_else(PoisonError::into_inner);
        if page.as_ref().is_some_and(|page| is_inside(NEXUS, page)) {
            let (handle, label) = (app.clone(), label(&self.site));
            downloads::follow(app, link.to_string(), move |id| {
                progress::show(&handle, &label, id)
            });
        }
    }
    /// A page of another site begins to load. That one belongs into the browser.
    fn leave(&self, window: WebviewWindow, url: Url) {
        let page = self.page.lock().unwrap_or_else(PoisonError::into_inner);
        let page = page.clone().filter(|_| !self.is_stuck(Instant::now()));
        // Not from inside the event of the window.
        thread::spawn(move || {
            let _ = match page {
                Some(page) => back(&window, page),
                // Nothing of the site ever showed up, or it leads away again and again.
                None => window.destroy(),
            };
            outside(&url);
        });
    }
    fn is_stuck(&self, now: Instant) -> bool {
        let (often, time) = AWAY;
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        left.retain(|then| now.duration_since(*then) < time);
        left.push(now);
        left.len() >= often
    }
}
/// Returns to the last page of a site.
fn back(window: &WebviewWindow, page: Url) -> tauri::Result<()> {
    // Opened again, that page would come after the other site. **Back** would then lead there, and
    // open it in the browser once more.
    #[cfg(windows)]
    super::webview2::back(window, page);
    #[cfg(not(windows))]
    window.navigate(page)?;
    Ok(())
}
/// The address of a page without anything that could be a key.
fn bare(url: &Url) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.into()
}

/// A file that a window downloads.
struct Coming {
    label: String,
    /// It can have a key in it, so this never leaves the memory.
    url: Url,
    path: PathBuf,
}
static COMING: Mutex<Vec<Coming>> = Mutex::new(Vec::new());
fn coming() -> MutexGuard<'static, Vec<Coming>> {
    COMING.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Which one of them ended. A Mac does not say where the file is.
fn which(all: &[Coming], label: &str, url: &Url, path: Option<&Path>) -> Option<usize> {
    let folder = path.and_then(Path::parent).and_then(Path::file_name);
    all.iter().position(|one| match folder {
        Some(folder) => one.path.parent().and_then(Path::file_name) == Some(folder),
        None => one.label == label && one.url == *url,
    })
}
/// Whether the window may go on with a download.
fn download(app: &AppHandle, label: &str, place: &Place, event: DownloadEvent) -> bool {
    match event {
        DownloadEvent::Requested { url, destination } => {
            // An address that is a file never becomes a page.
            progress::opened(label);
            bar::tell(app, label, |one| one.loading = false);
            let name = destination
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let page = place.page.lock().unwrap_or_else(PoisonError::into_inner);
            // A small window can be on another site, which has no window of its own.
            let page = page.clone().filter(|page| is_inside(&place.site, page));
            let page = page.or_else(|| address(&place.site).ok());
            let page = page.as_ref().map(bare).unwrap_or_default();
            let path = match url.scheme() {
                "https" => {
                    let expected = expected().clone().filter(|_| plain(&place.site) == NEXUS);
                    downloads::catch(app, &name, &page, expected.as_ref())
                }
                _ => Err(NO_MOD),
            };
            match path {
                Ok(path) => {
                    destination.clone_from(&path);
                    if let Some(id) = progress::id_of(&path) {
                        progress::show(app, &self::label(&place.site), id);
                    }
                    let label = label.to_owned();
                    coming().push(Coming { label, url, path });
                    true
                }
                Err(failure) => {
                    downloads::refuse(app, failure);
                    false
                }
            }
        }
        DownloadEvent::Finished { url, path, success } => {
            let mut all = coming();
            if let Some(at) = which(&all, label, &url, path.as_deref()) {
                let own = all.swap_remove(at);
                ended(app, vec![own], success);
            }
            true
        }
        _ => false,
    }
}
fn ended(app: &AppHandle, files: Vec<Coming>, whole: bool) {
    if files.is_empty() {
        return;
    }
    #[cfg(windows)]
    for id in files.iter().filter_map(|file| progress::id_of(&file.path)) {
        super::webview2::forget(&id);
    }
    let app = app.clone();
    // Reading a large file takes a moment.
    thread::spawn(move || {
        for file in files {
            downloads::caught(&app, &file.path, whole);
        }
    });
}

fn outside(url: &Url) {
    if ["http", "https"].contains(&url.scheme()) {
        let _ = browse(url.as_str());
    }
}

/// Everything that these windows save. It is beside the library and no part of it.
fn folder(app: &AppHandle) -> Result<PathBuf, Failure> {
    let local = app.path().app_local_data_dir();
    Ok(local.map_err(std::io::Error::other)?.join("sites"))
}
fn size(app: &AppHandle) -> (f64, f64) {
    // Without `Failure`, which would log that the first window has no size yet.
    let text = folder(app).ok().map(|folder| fs::read(folder.join(SIZE)));
    let size = text.and_then(|text| serde_json::from_slice(&text.ok()?).ok());
    size.filter(fits).unwrap_or((1200.0, 800.0))
}
/// One that is minimized has no size on Windows.
fn fits((width, height): &(f64, f64)) -> bool {
    *width >= 400.0 && *height >= 300.0
}
/// Remembers the size of a site's window when it closes.
pub fn closing(window: &Window) {
    if !window.label().starts_with("site:") || window.is_maximized().unwrap_or(true) {
        return;
    }
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    let size = size.to_logical::<f64>(scale);
    if !fits(&(size.width, size.height)) {
        return;
    }
    let text = format!("[{},{}]", size.width.round(), size.height.round());
    let _ = folder(window.app_handle()).and_then(|folder| Ok(fs::write(folder.join(SIZE), text)?));
}
/// Closes what a window opened. Atrium ends with its own window.
pub fn closed(window: &Window) {
    let label = window.label();
    // Nobody hears any more how these end.
    let lost = {
        let mut all = coming();
        let (lost, rest) = all.drain(..).partition(|one| one.label == label);
        *all = rest;
        lost
    };
    ended(window.app_handle(), lost, false);
    bar::closed(label);
    let popups = format!("popup:{label}:");
    for (other, window) in window.app_handle().webview_windows() {
        let owner = progress::owner(&other).or(bar::owner(&other));
        let own = other.starts_with(&popups) || owner == Some(label);
        if own || (label == MAIN && other != MAIN) {
            closing(&window.as_ref().window());
            let _ = window.destroy();
        }
    }
}

fn to_front(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}
/// Opens the window of a site, or brings it to the front.
fn open(app: &AppHandle, host: &str, page: Option<&str>) -> Result<(), Failure> {
    // Of two at once, the second one has to find the window of the first.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let home = address(host)?;
    let page = page.and_then(|page| Url::parse(page).ok());
    let page = page.filter(|page| is_inside(host, page) && is_open(page));
    if let Some(window) = app.get_webview_window(&label(host)) {
        to_front(&window);
        if let Some(page) = page {
            go(app, window.label(), page);
        }
        return Ok(());
    }
    downloads::prepare(app)?;
    fs::create_dir_all(folder(app)?)?;
    progress::opening(app, &label(host), plain(host));
    if cfg!(windows) {
        bar::opening(&label(host), plain(host));
    }
    let window = build(app, label(host), host, page.unwrap_or(home), None).map_err(|error| {
        progress::opened(&label(host));
        bar::closed(&label(host));
        atrium_storage::logs::error(format!("Window of a site: {error}"));
        Failure::new("SITE_WINDOW", "Could not open the window. Try again.")
    })?;
    if cfg!(windows) {
        if let Err(error) = bar::open(&window) {
            atrium_storage::logs::error(format!("Bar of a site: {error}"));
        }
    }
    Ok(())
}
/// Opens the page where a free account begins the download of a file.
fn open_file(app: &AppHandle, mod_id: u32, file_id: u32) -> Result<(), Failure> {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    downloads::prepare(app)?;
    // Without an answer, a file that the browser downloads is one like from any other site.
    let details = downloads::expect(app, mod_id, file_id);
    // The user can have stopped or gone on while Nexus Mods answered.
    if TURN.load(Ordering::SeqCst) != turn {
        return Ok(());
    }
    *expected() = details;
    let page = downloads::page_of(mod_id, Some(file_id));
    open(app, NEXUS, Some(&page))
}
/// Closes that window, unless it still downloads something else.
fn close_file(app: &AppHandle) {
    TURN.fetch_add(1, Ordering::SeqCst);
    expected().take();
    let label = label(NEXUS);
    let popups = format!("popup:{label}:");
    let is_own = |one: &Coming| one.label == label || one.label.starts_with(&popups);
    if !coming().iter().any(is_own) {
        if let Some(window) = app.get_webview_window(&label) {
            closing(&window.as_ref().window());
            let _ = window.destroy();
        }
    }
}
/// Makes a window for a site, or with `features` one that the site itself opens.
fn build(
    app: &AppHandle,
    label: String,
    site: &str,
    url: Url,
    features: Option<NewWindowFeatures>,
) -> tauri::Result<WebviewWindow> {
    let place = Arc::new(Place {
        site: site.to_owned(),
        popup: features.is_some(),
        page: Mutex::default(),
        left: Mutex::default(),
    });
    let (width, height) = size(app);
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url.clone()))
        .title(title(&url))
        .inner_size(width, height)
        .prevent_overflow()
        .additional_browser_args(ARGUMENTS)
        .general_autofill_enabled(false)
        .disable_drag_drop_handler()
        .on_permission_request(|_, _| PermissionResponse::Deny);
    // Elsewhere this would add a script to the page.
    #[cfg(windows)]
    {
        builder = builder.zoom_hotkeys_enabled(true);
    }
    if let Ok(folder) = folder(app) {
        builder = builder.data_directory(folder.join("data"));
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder.profile_identifier(STORE);
    }
    builder = match features {
        Some(features) => builder.window_features(features),
        None => builder.center(),
    };

    let (handle, name, here) = (app.clone(), label.clone(), place.clone());
    builder = builder.on_navigation(move |url| match way(&here.site, url) {
        Way::Here => true,
        Way::Safer(url) => {
            go(&handle, &name, url);
            false
        }
        Way::Browser => {
            outside(url);
            false
        }
        Way::Link => {
            here.follow(&handle, url);
            false
        }
        Way::Nowhere => false,
    });
    let (handle, name, here) = (app.clone(), label.clone(), place.clone());
    builder = builder.on_download(move |_, event| download(&handle, &name, &here, event));
    let here = place.clone();
    builder = builder.on_page_load(move |window, load| {
        let url = load.url();
        if load.event() == PageLoadEvent::Finished {
            bar::tell(window.app_handle(), window.label(), |one| {
                one.loading = false
            });
        }
        if load.event() != PageLoadEvent::Started || url.scheme() == "about" {
            return;
        }
        progress::opened(window.label());
        if !here.popup && !is_inside(&here.site, url) {
            return here.leave(window, url.clone());
        }
        let _ = window.set_title(&title(url));
        *here.page.lock().unwrap_or_else(PoisonError::into_inner) = Some(url.clone());
    });
    let (handle, name) = (app.clone(), label.clone());
    builder = builder.on_new_window(move |url, features| {
        match way(&place.site, &url) {
            // One with a size is usually there to sign in, and talks to the page that opened it.
            Way::Here if features.size().is_some() => {
                static NEXT: AtomicUsize = AtomicUsize::new(0);
                let own = NEXT.fetch_add(1, Ordering::Relaxed);
                let own = format!("popup:{name}:{own}");
                if let Ok(window) = build(&handle, own, &place.site, url, Some(features)) {
                    #[cfg(windows)]
                    close_with_page(window.clone());
                    return NewWindowResponse::Create { window };
                }
            }
            Way::Here if is_inside(&place.site, &url) || is_archive(&url) => {
                go(&handle, &name, url)
            }
            Way::Safer(url) => go(&handle, &name, url),
            Way::Here | Way::Browser => outside(&url),
            Way::Link => place.follow(&handle, &url),
            Way::Nowhere => (),
        }
        NewWindowResponse::Deny
    });
    let window = builder.build()?;
    #[cfg(windows)]
    {
        super::webview2::watch(&window);
        super::webview2::follow(&window);
    }
    Ok(window)
}
/// Opens an address in a window, but not from inside one of its events.
fn go(app: &AppHandle, label: &str, url: Url) {
    if let Some(window) = app.get_webview_window(label) {
        thread::spawn(move || window.navigate(url));
    }
}
/// A page that closes itself only takes its contents along on Windows, and nothing says so.
#[cfg(windows)]
fn close_with_page(window: WebviewWindow) {
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(2));
        while window
            .app_handle()
            .get_webview_window(window.label())
            .is_some()
        {
            if window.url().is_err() {
                let _ = window.destroy();
                return;
            }
            thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Deletes everything that the sites saved, which also signs out of them.
fn sign_out(app: &AppHandle) -> Result<(), Failure> {
    for (label, window) in app.webview_windows() {
        if label != MAIN {
            let _ = window.destroy();
        }
    }
    #[cfg(target_os = "macos")]
    {
        let blank = WebviewUrl::External(Url::parse("about:blank").map_err(std::io::Error::other)?);
        let window = WebviewWindowBuilder::new(app, "site:sign-out", blank)
            .visible(false)
            .profile_identifier(STORE)
            .build();
        let window = window.map_err(std::io::Error::other)?;
        let cleared = window.clear_all_browsing_data();
        // Nothing says when that is done.
        thread::sleep(Duration::from_secs(2));
        let _ = window.destroy();
        cleared.map_err(std::io::Error::other)?;
    }
    // The browser of the windows needs a moment to let go of the folder.
    let folder = folder(app)?;
    for _ in 0..50 {
        match fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                thread::sleep(Duration::from_millis(200))
            }
            _ => return Ok(()),
        }
    }
    Err(Failure::new(
        "SITES_IN_USE",
        "Could not sign out of all sites. Restart Atrium, then try again.",
    ))
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SiteAction {
    Status,
    Open {
        host: String,
        /// One of its pages instead of the first.
        page: Option<String>,
    },
    /// Opens the page of a file on Nexus Mods, where a free account begins its download.
    File {
        mod_id: u32,
        file_id: u32,
    },
    /// No page of a file is needed any more.
    Done,
    /// Brings Atrium to the front if one of these windows is there, since it has something to say.
    Front,
    SignOut,
}
#[derive(Serialize)]
pub struct SiteState {
    /// Whether a window can have saved something.
    used: bool,
}
#[tauri::command]
pub async fn site(app: AppHandle, action: SiteAction) -> Result<SiteState, Failure> {
    work("Opening a site", move || {
        match action {
            SiteAction::Status => (),
            SiteAction::Open { host, page } => open(&app, &host, page.as_deref())?,
            SiteAction::File { mod_id, file_id } => open_file(&app, mod_id, file_id)?,
            SiteAction::Done => close_file(&app),
            SiteAction::Front => {
                let windows = app.webview_windows();
                let other = |(label, window): (&String, &WebviewWindow)| {
                    label != MAIN && window.is_focused().unwrap_or(false)
                };
                if let Some(main) = windows.get(MAIN).filter(|_| windows.iter().any(other)) {
                    to_front(main);
                }
            }
            SiteAction::SignOut => sign_out(&app)?,
        }
        Ok(SiteState {
            used: folder(&app)?.exists(),
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn a_site_has_its_subdomains_and_nothing_that_only_looks_like_it() {
        for inside in [
            "https://mods.example/",
            "https://www.mods.example/files?x=1",
            "https://cdn.eu.mods.example/a.zip",
            "https://MODS.example/",
        ] {
            assert!(is_inside("mods.example", &url(inside)), "{inside}");
            assert!(is_inside("www.mods.example", &url(inside)), "{inside}");
        }
        for outside in [
            "https://notmods.example/",
            "https://mods.example.org/",
            "https://mods.example.org/mods.example",
            "https://other.org/?mods.example",
            "https://mods.example@other.org/",
            "https://example/",
            "http://mods.example/",
            "file:///mods.example",
            "about:blank",
        ] {
            assert!(!is_inside("mods.example", &url(outside)), "{outside}");
        }
    }

    #[test]
    fn only_a_host_is_a_site() {
        for good in ["mods.example", "www.mods.example", "a-b.co.example"] {
            assert_eq!(address(good).unwrap().as_str(), format!("https://{good}/"));
        }
        for bad in [
            "",
            "mods",
            "my_mods.example",
            "localhost",
            "box.local",
            "a.b.localhost",
            "nas.home.arpa",
            "127.0.0.1",
            "2130706433",
            "[::1]",
            "mods.example/files",
            "mods.example:8080",
            "me@mods.example",
            "Mods.example",
            "mods.example.",
            " mods.example",
            "mods.example?a",
            "mods.example#a",
            "file:///c:/a.b",
            "javascript:a.b",
            ".",
        ] {
            assert_eq!(address(bad).err().unwrap().code, "INVALID_ADDRESS", "{bad}");
        }
        assert!(is_open(&url("https://mods.example/files?x=1#a")));
        for bad in [
            "https://me@mods.example/",
            "https://:key@mods.example/",
            "https://mods.example:8443/",
        ] {
            assert!(!is_open(&url(bad)), "{bad}");
        }
    }

    #[test]
    fn a_page_only_opens_what_is_safe() {
        let way = |text| way("mods.example", &url(text));
        // Only a page of another site goes to the browser, since this could be a download.
        for here in [
            "https://mods.example/a",
            "https://other.org/a.zip",
            "about:blank",
        ] {
            assert_eq!(way(here), Way::Here, "{here}");
        }
        assert_eq!(
            way("http://mods.example/a"),
            Way::Safer(url("https://mods.example/a"))
        );
        assert_eq!(way("http://other.org/"), Way::Browser);
        for no in [
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,a",
            "blob:https://mods.example/1",
            "about:config",
            "ms-settings:privacy",
            "steam://run/489830",
            "mailto:a@mods.example",
            "tauri://localhost/",
            "ipc://localhost/workspace",
        ] {
            assert_eq!(way(no), Way::Nowhere, "{no}");
        }
        // Only the windows of Nexus Mods hand over its links.
        let link = url("nxm://skyrimspecialedition/mods/1/files/2?key=a&expires=3&user_id=4");
        assert_eq!(super::way("nexusmods.com", &link), Way::Link);
        assert_eq!(super::way("www.nexusmods.com", &link), Way::Link);
        for site in ["mods.example", "notnexusmods.com", "nexusmods.com.example"] {
            assert_eq!(super::way(site, &link), Way::Nowhere, "{site}");
        }
        assert!(is_archive(&url("https://other.org/Mod.ZIP?key=1")));
        assert!(!is_archive(&url("https://other.org/page?file=mod.zip")));
    }

    #[test]
    fn a_window_says_where_it_is() {
        assert_eq!(
            title(&url("https://www.mods.example/a?b")),
            "mods.example - Atrium"
        );
        assert_eq!(
            title(&url("https://login.other.org/")),
            "login.other.org - Atrium"
        );
        // A letter that only looks like another one shows.
        assert_eq!(
            title(&url("https://mоds.example/")),
            "xn--mds-sed.example - Atrium"
        );
        assert_eq!(label("www.mods.example"), label("mods.example"));
        assert_ne!(label("a-b.example"), label("a.b.example"));
    }

    #[test]
    fn a_download_that_ends_is_found_again() {
        let one = |label: &str, address, path: &str| Coming {
            label: label.into(),
            url: url(address),
            path: path.into(),
        };
        let all = [
            one("site:a", "https://cdn.example/get", "/d/site-1/part"),
            one("site:b", "https://cdn.example/get", "/d/site-2/part"),
            one("site:b", "https://cdn.example/other", "/d/site-3/part"),
        ];
        let get = url("https://cdn.example/get");
        assert_eq!(which(&all, "site:b", &get, None), Some(1));
        assert_eq!(which(&all, "site:c", &get, None), None);
        // Two of the same address are only apart by their folder, which Windows names.
        let path = Some(Path::new("/d/site-3/part"));
        assert_eq!(which(&all, "site:b", &get, path), Some(2));
        let page = url("https://me:key@mods.example/files/1?token=2#top");
        assert_eq!(bare(&page), "https://mods.example/files/1");
    }

    #[test]
    fn a_site_that_always_leads_away_ends() {
        let place = Place {
            site: "mods.example".into(),
            popup: false,
            page: Mutex::default(),
            left: Mutex::default(),
        };
        let start = Instant::now();
        let at = |seconds| place.is_stuck(start + Duration::from_secs(seconds));
        assert_eq!(
            [at(0), at(4), at(11), at(12), at(13)],
            [false, false, false, true, true]
        );
    }

    #[test]
    fn only_the_window_of_atrium_has_commands() {
        assert!(may_ask("main"));
        for site in [
            label("main.example"),
            "popup:site:mods_example:0".into(),
            "progress:site:mods_example".into(),
            "bar:site:mods_example".into(),
            "".into(),
        ] {
            assert!(!may_ask(&site), "{site}");
        }
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities");
        let files: Vec<_> = fs::read_dir(folder).unwrap().flatten().collect();
        assert_eq!(files.len(), 1);
        let text = fs::read(files[0].path()).unwrap();
        let own: serde_json::Value = serde_json::from_slice(&text).unwrap();
        assert_eq!(own["windows"], serde_json::json!([MAIN]));
        assert!(own.get("remote").is_none() && own.get("webviews").is_none());
        // Windows checks what these windows download.
        assert!(!ARGUMENTS.contains("SmartScreen"));
    }
}
