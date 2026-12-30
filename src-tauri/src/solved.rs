//! Sends the files about solved problems to the repository on GitHub that the user connected.
//! The token and the name of the repository are only in memory and in the password store of the
//! system. Neither goes into a message, a file or the log.
use super::{beside, browse, downloads, logs};
use atrium_online::{Inbox, Refused};
use atrium_storage::{log::Source, Failure};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use tauri::AppHandle;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
/// GitHub fills in its form for a new token with these. The user picks the repository there.
const NEW_TOKEN: &str =
    "https://github.com/settings/personal-access-tokens/new?name=Atrium&issues=write";
const STORE: Failure = Failure::new(
    "KEY_STORE",
    "Could not use the password store of this computer.",
);

struct Post {
    /// None until the password store was asked.
    inbox: Option<Option<Inbox>>,
    /// Why the last try did not work, and how many did not in a row.
    refused: Option<Refused>,
    tries: u32,
    next: Option<Instant>,
}
static POST: Mutex<Post> = Mutex::new(Post {
    inbox: None,
    refused: None,
    tries: 0,
    next: None,
});
/// Held while files are sent, so that none goes twice or to a repository that was just changed.
static SENDING: Mutex<()> = Mutex::new(());

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}
fn entry() -> Result<keyring::Entry, Failure> {
    keyring::Entry::new("studio.apotheotic.atrium", "GitHub").map_err(|_| STORE)
}
fn inbox() -> Result<Option<Inbox>, Failure> {
    let mut post = lock(&POST);
    if let Some(inbox) = &post.inbox {
        return Ok(inbox.clone());
    }
    let inbox = match entry()?.get_password() {
        Ok(secret) => Inbox::from_secret(&secret),
        Err(keyring::Error::NoEntry) => None,
        Err(_) => return Err(STORE),
    };
    post.inbox = Some(inbox.clone());
    Ok(inbox)
}
fn use_inbox(inbox: Option<Inbox>) {
    *lock(&POST) = Post {
        inbox: Some(inbox),
        refused: None,
        tries: 0,
        next: None,
    };
}
/// Texts that no report may have.
pub fn secrets() -> Vec<String> {
    let inbox = lock(&POST).inbox.clone().flatten();
    let texts = inbox.map(|inbox| [inbox.token().to_owned(), inbox.repository().to_owned()]);
    texts.into_iter().flatten().collect()
}

/// Sends what waits, if the user wants that and connected a repository.
fn send(app: &AppHandle) {
    let _sending = lock(&SENDING);
    let later = |failure| Refused {
        failure,
        wait: Some(HOUR),
    };
    let deliver = || {
        let store = beside(app).map_err(later)?;
        let solved = store.solved();
        if !solved.on || solved.files == 0 {
            return Ok(());
        }
        let Some(inbox) = inbox().map_err(later)? else {
            return Ok(());
        };
        let secrets = downloads::secrets(app);
        let secrets: Vec<_> = secrets.iter().map(String::as_str).collect();
        inbox.deliver(&store, &secrets, |number| {
            let text = format!("Sent a solved problem to GitHub as issue {number}.");
            logs::done(app, Source::Atrium, None, &text);
        })
    };
    let result = deliver();
    let mut post = lock(&POST);
    let before = post.refused.take().map(|refused| refused.failure.code);
    let Err(refused) = result else {
        (post.tries, post.next) = (0, None);
        return;
    };
    // The longer it does not work, the less often Atrium asks.
    let least = MINUTE * 2u32.pow(post.tries.min(6));
    post.next = refused.wait.map(|wait| Instant::now() + wait.max(least));
    post.tries += 1;
    let failure = refused.failure.clone();
    post.refused = Some(refused);
    drop(post);
    if before != Some(failure.code) {
        let _ = logs::check::<()>(app, Source::Atrium, None, Err(failure));
    }
}
/// Looks once a minute whether something waits. What only the user can solve waits for them.
pub fn look_after(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(MINUTE);
        let is_due = {
            let post = lock(&POST);
            match (&post.refused, post.next) {
                (None, _) => true,
                (Some(_), next) => next.is_some_and(|next| next <= Instant::now()),
            }
        };
        if is_due {
            send(&app);
        }
    });
}

/// Has no `Debug`, because of the token.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum InboxAction {
    Status,
    Connect {
        repository: String,
        token: String,
    },
    Disconnect,
    /// Sends what waits now.
    Send,
    /// Opens the page of GitHub that makes a token.
    NewToken,
}
#[derive(Serialize)]
pub struct InboxState {
    repository: Option<String>,
    /// Why the files still wait.
    problem: Option<String>,
}

#[tauri::command]
pub async fn inbox_action(app: AppHandle, action: InboxAction) -> Result<InboxState, Failure> {
    logs::run(app, Source::Atrium, None, move |app| {
        match action {
            InboxAction::Status => (),
            InboxAction::Connect { repository, token } => {
                let inbox = Inbox::new(&repository, &token)?;
                inbox.check().map_err(|refused| refused.failure)?;
                let _sending = lock(&SENDING);
                let entry = entry()?;
                entry.set_password(&inbox.to_secret()).map_err(|_| STORE)?;
                use_inbox(Some(inbox));
                logs::done(app, Source::Atrium, None, "Connected to GitHub.");
            }
            InboxAction::Disconnect => {
                let _sending = lock(&SENDING);
                match entry()?.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => (),
                    Err(_) => return Err(STORE),
                }
                use_inbox(None);
                logs::done(app, Source::Atrium, None, "Disconnected from GitHub.");
            }
            InboxAction::Send => send(app),
            InboxAction::NewToken => {
                browse(NEW_TOKEN).map_err(|_| Failure::new("OPEN", "Could not open this link."))?
            }
        }
        let inbox = inbox()?;
        let refused = &lock(&POST).refused;
        Ok(InboxState {
            repository: inbox.map(|inbox| inbox.repository().to_owned()),
            problem: refused
                .as_ref()
                .map(|refused| refused.failure.message.to_string()),
        })
    })
    .await
}
