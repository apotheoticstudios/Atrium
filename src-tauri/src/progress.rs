//! The card over the window of a site that says what its downloads do. It is a window of its own,
//! since nothing of Atrium belongs into the page of a site. Like that one, it can ask for nothing.
use super::{downloads, imports};
use atrium_online::{Download, State};
use atrium_storage::Failure;
use serde::Serialize;
use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use tauri::{
    webview::Color,
    window::{ProgressBarState, ProgressBarStatus},
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

const EVERY: Duration = Duration::from_millis(400);
/// How long the end of a download stays.
const SEEN: Duration = Duration::from_secs(6);
/// A page that shows up sooner needs no word about that, and later it does not answer any more.
const SLOW: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(30));
/// How many it shows. The style of the page has the same heights.
const ROWS: usize = 3;
const WIDTH: f64 = 340.0;
const ROW: f64 = 56.0;
const EDGE: f64 = 16.0;
/// Says how many more there are.
const MORE: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    Opening,
    Waiting,
    Paused,
    Running,
    Installing,
    Downloaded,
    Installed,
    Failed,
}
#[derive(Debug, PartialEq, Serialize)]
struct Row {
    name: String,
    phase: Phase,
    done: u64,
    total: Option<u64>,
    speed: u64,
    /// Why it failed.
    text: Option<String>,
}
impl Row {
    fn is_over(&self) -> bool {
        use Phase::{Downloaded, Failed, Installed};
        matches!(self.phase, Downloaded | Installed | Failed)
    }
}

#[derive(PartialEq)]
enum What {
    /// The first page of a window, by its host.
    Page(String),
    /// A download, by its ID.
    File(String),
}
struct Shown {
    label: String,
    what: What,
    since: Instant,
    over: Option<Instant>,
    /// Why it could not be installed.
    refused: Option<String>,
    /// The user closed the card.
    hidden: bool,
}
impl Shown {
    /// What there is to say, or nothing if this one can go. `is_offered` says whether Atrium is
    /// about to install a file.
    fn row(
        &self,
        load: Option<&(Download, u64)>,
        is_offered: bool,
        now: Instant,
    ) -> Option<Option<Row>> {
        let row = |name: &str, phase| Row {
            name: name.into(),
            phase,
            done: 0,
            total: None,
            speed: 0,
            text: None,
        };
        let age = now.duration_since(self.since);
        if let What::Page(host) = &self.what {
            let slow = (age >= SLOW.0).then(|| row(host, Phase::Opening));
            return (age < SLOW.1).then_some(slow);
        }
        let (load, speed) = load?;
        let error = load.details.error.as_ref().map(|why| why.message.clone());
        let text = self.refused.clone().or(error);
        let phase = match load.state {
            State::Cancelled => return None,
            State::Imported => Phase::Installed,
            State::Failed => Phase::Failed,
            State::Finished if text.is_some() => Phase::Failed,
            State::Finished if is_offered => Phase::Installing,
            State::Finished => Phase::Downloaded,
            State::Waiting => Phase::Waiting,
            State::Paused => Phase::Paused,
            State::Running => Phase::Running,
        };
        let name = Some(&load.details.name).filter(|name| !name.is_empty());
        Some(Some(Row {
            done: load.done,
            total: load.total,
            speed: *speed,
            text: text.filter(|_| phase == Phase::Failed),
            ..row(name.unwrap_or(&load.details.filename), phase)
        }))
    }
}

struct All {
    shown: Vec<Shown>,
    /// A thread keeps the cards up to date.
    runs: bool,
}
static ALL: Mutex<All> = Mutex::new(All {
    shown: Vec::new(),
    runs: false,
});
/// Whoever has this must not ask a window for anything, since the thread of the windows waits for
/// it too.
fn all() -> MutexGuard<'static, All> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}
fn add(app: &AppHandle, label: &str, what: What) {
    let mut all = all();
    all.shown.retain(|one| one.what != what);
    // A card that the user closed comes back for the next download.
    all.shown.push(Shown {
        label: label.into(),
        what,
        since: Instant::now(),
        over: None,
        refused: None,
        hidden: false,
    });
    if !all.runs {
        all.runs = true;
        let app = app.clone();
        thread::spawn(move || run(&app));
    }
}

/// The window begins to load its first page.
pub fn opening(app: &AppHandle, label: &str, host: &str) {
    add(app, label, What::Page(host.into()));
}
pub fn opened(label: &str) {
    let is_page = |one: &Shown| one.label == label && matches!(one.what, What::Page(_));
    all().shown.retain(|one| !is_page(one));
}
/// A window began this download.
pub fn show(app: &AppHandle, label: &str, id: String) {
    add(app, label, What::File(id));
}
/// The ID of the download that a file belongs to, if it is one.
pub fn id_of(path: &Path) -> Option<String> {
    let folder = path.parent()?.file_name()?;
    Some(folder.to_string_lossy().into_owned())
}
/// The import could not take a file.
pub fn refused(path: &Path, failure: &Failure) {
    let Some(id) = id_of(path).map(What::File) else {
        return;
    };
    for one in all().shown.iter_mut().filter(|one| one.what == id) {
        one.refused = Some(failure.message.to_string());
    }
}

fn name(label: &str) -> String {
    format!("progress:{label}")
}
/// The window that a card belongs to.
pub fn owner(card: &str) -> Option<&str> {
    card.strip_prefix("progress:")
}

fn run(app: &AppHandle) {
    // The windows that had something to show the last time.
    let mut before: Vec<String> = Vec::new();
    loop {
        let loads = downloads::far(app);
        let mut cards: Vec<(String, bool, Vec<Row>)> = Vec::new();
        {
            let mut all = all();
            let now = Instant::now();
            all.shown.retain_mut(|one| {
                let (load, is_offered) = match &one.what {
                    What::Page(_) => (None, false),
                    What::File(id) => (
                        loads.iter().find(|(load, _)| load.id == *id),
                        imports::is_offered(app, id),
                    ),
                };
                let Some(row) = one.row(load, is_offered, now) else {
                    return false;
                };
                let Some(row) = row else { return true };
                one.over = row.is_over().then(|| one.over.unwrap_or(now));
                if one.over.is_some_and(|then| now.duration_since(then) > SEEN) {
                    return false;
                }
                match cards.iter_mut().find(|(label, ..)| *label == one.label) {
                    Some((_, hidden, rows)) => {
                        *hidden &= one.hidden;
                        rows.push(row);
                    }
                    None => cards.push((one.label.clone(), one.hidden, vec![row])),
                }
                true
            });
        }
        let mut gone = Vec::new();
        for (label, hidden, rows) in &cards {
            match app.get_webview_window(label) {
                Some(window) => {
                    if let Err(error) = draw(&window, *hidden, rows) {
                        atrium_storage::logs::error(format!("Progress of a site: {error}"));
                    }
                }
                None => gone.push(label),
            }
        }
        for label in &before {
            if cards.iter().any(|(own, ..)| own == label) {
                continue;
            }
            if let Some(card) = app.get_webview_window(&name(label)) {
                let _ = card.destroy();
            }
            if let Some(window) = app.get_webview_window(label) {
                let _ = window.set_progress_bar(bar(&[]));
            }
        }
        {
            let mut all = all();
            all.shown.retain(|one| !gone.contains(&&one.label));
            // Otherwise a card is still there, which goes the next time.
            if all.shown.is_empty() && cards.is_empty() {
                all.runs = false;
                return;
            }
        }
        before = cards.into_iter().map(|(label, ..)| label).collect();
        thread::sleep(EVERY);
    }
}

/// What the taskbar shows on the button of the window.
fn bar(rows: &[Row]) -> ProgressBarState {
    let active: Vec<_> = rows.iter().filter(|row| !row.is_over()).collect();
    let sum = |pick: fn(&Row) -> Option<u64>| active.iter().map(|row| pick(row)).sum();
    let known: Option<u64> = sum(|row| row.total.filter(|_| row.phase == Phase::Running));
    let done: Option<u64> = sum(|row| Some(row.done));
    let part = known.filter(|total| *total > 0).zip(done);
    let (status, progress) = match part {
        _ if active.is_empty() => (ProgressBarStatus::None, None),
        Some((total, done)) => (
            ProgressBarStatus::Normal,
            Some((done as f64 / total as f64 * 100.0).min(100.0) as u64),
        ),
        None => (ProgressBarStatus::Indeterminate, None),
    };
    ProgressBarState {
        status: Some(status),
        progress,
    }
}

/// Draws the card of a window. It is there from the start or not at all, since Windows gives the
/// focus to one that shows up later.
fn draw(window: &WebviewWindow, hidden: bool, rows: &[Row]) -> tauri::Result<()> {
    window.set_progress_bar(bar(rows))?;
    let card = window
        .app_handle()
        .get_webview_window(&name(window.label()));
    if hidden {
        return card.map_or(Ok(()), |card| card.destroy());
    }
    let more = if rows.len() > ROWS { MORE } else { 0.0 };
    let height = rows.len().min(ROWS) as f64 * ROW + more + 2.0;
    let is_minimized = window.is_minimized()?;
    let Some(card) = card else {
        return match is_minimized {
            true => Ok(()),
            false => build(window, height),
        };
    };
    // The newest are at the top.
    let some: Vec<_> = rows.iter().rev().take(ROWS).collect();
    let text = serde_json::to_string(&some)?;
    card.eval(format!("window.progress?.({text}, {})", rows.len()))?;
    if is_minimized {
        return Ok(());
    }
    place(window, &card, height)
}
fn build(window: &WebviewWindow, height: f64) -> tauri::Result<()> {
    let label = window.label().to_owned();
    let (at, size) = corner(window, height)?;
    let page = WebviewUrl::App("progress.html".into());
    WebviewWindowBuilder::new(window.app_handle(), name(&label), page)
        .parent(window)?
        .title("Atrium")
        .position(at.x, at.y)
        .inner_size(size.width, size.height)
        .decorations(false)
        .resizable(false)
        .shadow(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .accept_first_mouse(true)
        .background_color(Color(0x29, 0x2a, 0x2a, 0xff))
        .disable_drag_drop_handler()
        // Its page has one link, which closes it, since it cannot ask for that in another way.
        .on_navigation(move |url| {
            if url.path() == "/hide" {
                let mut all = all();
                let own = all.shown.iter_mut().filter(|one| one.label == label);
                own.for_each(|one| one.hidden = true);
            }
            url.path() == "/progress.html"
        })
        .build()
        .map(drop)
}
/// The lower right corner of a window, for a card with this height.
fn corner(
    window: &WebviewWindow,
    height: f64,
) -> tauri::Result<(LogicalPosition<f64>, LogicalSize<f64>)> {
    let scale = window.scale_factor()?;
    let at = window.inner_position()?.to_logical::<f64>(scale);
    let size = window.inner_size()?.to_logical::<f64>(scale);
    let width = WIDTH.min(size.width - 2.0 * EDGE).max(ROW);
    Ok((
        LogicalPosition::new(
            at.x + size.width - width - EDGE,
            at.y + size.height - height - EDGE,
        ),
        LogicalSize::new(width, height),
    ))
}
fn place(window: &WebviewWindow, card: &WebviewWindow, height: f64) -> tauri::Result<()> {
    let (at, size) = corner(window, height)?;
    card.set_size(size)?;
    // Windows places in real pixels, and two screens can differ in that.
    card.set_position(at.to_physical::<i32>(window.scale_factor()?))
}
/// The window of a site has another place or size.
pub fn moved(app: &AppHandle, label: &str) {
    let card = app.get_webview_window(&name(label));
    if let Some((window, card)) = app.get_webview_window(label).zip(card) {
        if !window.is_minimized().unwrap_or(true) {
            let height = card.inner_size().ok().zip(card.scale_factor().ok());
            let height = height.map(|(size, scale)| size.to_logical::<f64>(scale).height);
            let _ = height.map(|height| place(&window, &card, height));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atrium_online::Details;

    fn shown(what: What) -> Shown {
        Shown {
            label: "site:a".into(),
            what,
            since: Instant::now(),
            over: None,
            refused: None,
            hidden: false,
        }
    }
    fn load(state: State, total: Option<u64>) -> (Download, u64) {
        let mut details = Details::default();
        details.filename = "Oak.zip".into();
        let load = Download {
            id: "site-1".into(),
            state,
            done: 10,
            total,
            outside: true,
            details,
        };
        (load, 5)
    }

    #[test]
    fn a_card_follows_a_download_until_it_is_installed() {
        let mut own = shown(What::File("site-1".into()));
        let row = |own: &Shown, state, offered| {
            let row = own.row(Some(&load(state, Some(20))), offered, Instant::now());
            row.map(Option::unwrap)
        };
        let phase = |own: &Shown, state, offered| row(own, state, offered).unwrap().phase;
        let running = row(&own, State::Running, false).unwrap();
        assert_eq!(
            (running.name.as_str(), running.done, running.speed),
            ("Oak.zip", 10, 5)
        );
        assert_eq!(phase(&own, State::Finished, true), Phase::Installing);
        // Without anybody who installs it, that is all.
        assert_eq!(phase(&own, State::Finished, false), Phase::Downloaded);
        assert_eq!(phase(&own, State::Imported, false), Phase::Installed);
        assert!(row(&own, State::Cancelled, false).is_none());
        assert!(own.row(None, false, Instant::now()).is_none());
        own.refused = Some("No.".into());
        let failed = row(&own, State::Finished, true).unwrap();
        assert_eq!(
            (failed.phase, failed.text.as_deref()),
            (Phase::Failed, Some("No."))
        );
    }

    #[test]
    fn only_a_slow_page_says_that_it_opens() {
        let own = shown(What::Page("mods.example".into()));
        let after = |seconds| own.row(None, false, own.since + Duration::from_secs(seconds));
        assert_eq!(after(0), Some(None));
        assert_eq!(after(2).unwrap().unwrap().phase, Phase::Opening);
        assert_eq!(after(31), None);
    }

    #[test]
    fn the_taskbar_only_shows_a_part_that_is_known() {
        let own = shown(What::File("site-1".into()));
        let rows = |loads: &[(State, Option<u64>)]| -> Vec<Row> {
            let row = |(state, total): &(State, Option<u64>)| {
                own.row(Some(&load(*state, *total)), true, Instant::now())
            };
            loads
                .iter()
                .map(|load| row(load).unwrap().unwrap())
                .collect()
        };
        let part = |loads: &[(State, Option<u64>)]| {
            let bar = bar(&rows(loads));
            (format!("{:?}", bar.status.unwrap()), bar.progress)
        };
        let run = State::Running;
        assert_eq!(part(&[(run, Some(40))]), ("Normal".into(), Some(25)));
        assert_eq!(
            part(&[(run, Some(40)), (State::Imported, Some(10))]),
            ("Normal".into(), Some(25))
        );
        assert_eq!(
            part(&[(run, Some(40)), (run, None)]),
            ("Indeterminate".into(), None)
        );
        assert_eq!(part(&[(State::Finished, None)]).0, "Indeterminate");
        assert_eq!(part(&[(State::Imported, None)]).0, "None");
    }
}
