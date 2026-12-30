//! Sends the files about solved problems to a repository on GitHub, as one issue each.
//!
//! - The user names the repository and makes a token that can only make issues there. Neither is
//!   ever in a log or in the text of a failure.
//! - A file goes once GitHub says which issue it became. If that answer gets lost, the next try
//!   finds the ID of the file in the newest issues and sends nothing twice.
use crate::{
    http::{self, UNEXPECTED},
    Failure, Result,
};
use atrium_storage::{solved::Letter, Store};
use serde::Deserialize;
use serde_json::json;
use std::{fs, time::Duration};
use ureq::{http::Response, Body};
use url::Url;

const LABEL: &str = "finding";
/// GitHub answers in this format until March 2028.
const FORMAT: &str = "2022-11-28";
/// A hundred issues with the longest texts.
const MAX_ANSWER: u64 = 32 << 20;
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Where the issues go. It has no `Debug`, so that the token cannot end up in a log.
#[derive(Clone)]
pub struct Inbox {
    server: String,
    repository: String,
    token: String,
}
/// Why something did not work, and after what time to try again. Without one, only the user can
/// do something about it.
#[derive(Clone, Debug)]
pub struct Refused {
    pub failure: Failure,
    pub wait: Option<Duration>,
}
type Answer<T> = std::result::Result<T, Refused>;

#[derive(Deserialize)]
struct Made {
    number: u64,
}
#[derive(Deserialize)]
struct Issue {
    body: Option<String>,
}

const fn stop(code: &'static str, message: &'static str) -> Refused {
    Refused {
        failure: Failure::new(code, message),
        wait: None,
    }
}
fn later(failure: Failure) -> Refused {
    Refused {
        failure,
        wait: Some(MINUTE),
    }
}

impl Inbox {
    /// Takes `owner/name` or the address of the repository.
    pub fn new(repository: &str, token: &str) -> Result<Self> {
        let name = repository.trim().trim_end_matches('/');
        let name = name.strip_prefix("https://").unwrap_or(name);
        let name = name.strip_prefix("github.com/").unwrap_or(name);
        let name = name.strip_suffix(".git").unwrap_or(name);
        let is_name = |part: &str| {
            let known = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
            (1..=100).contains(&part.len()) && part.chars().all(known) && !part.starts_with('.')
        };
        let parts: Vec<_> = name.split('/').collect();
        if parts.len() != 2 || !parts.iter().all(|part| is_name(part)) {
            return Err(Failure::new(
                "INVALID_REPOSITORY",
                "Enter the repository as owner/name.",
            ));
        }
        let token = token.trim();
        if !(1..=1000).contains(&token.len()) || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Failure::new(
                "INVALID_TOKEN",
                "This is not a token. Copy all of it from GitHub.",
            ));
        }
        Ok(Self {
            server: "https://api.github.com".into(),
            repository: name.to_owned(),
            token: token.to_owned(),
        })
    }
    /// For the password store of the system, which keeps both in one entry.
    pub fn to_secret(&self) -> String {
        format!("{} {}", self.repository, self.token)
    }
    pub fn from_secret(secret: &str) -> Option<Self> {
        let (repository, token) = secret.split_once(' ')?;
        Self::new(repository, token).ok()
    }
    #[cfg(test)]
    pub(crate) fn at(self, server: &str) -> Self {
        let server = server.to_owned();
        Self { server, ..self }
    }
    pub fn repository(&self) -> &str {
        &self.repository
    }
    pub fn token(&self) -> &str {
        &self.token
    }

    fn call(&self, query: &str, sent: Option<&str>) -> Answer<Response<Body>> {
        let address = format!("{}/repos/{}/issues{query}", self.server, self.repository);
        let url = Url::parse(&address).map_err(|_| later(UNEXPECTED))?;
        let bearer = format!("Bearer {}", self.token);
        let headers = [
            ("authorization", bearer.as_str()),
            ("accept", "application/vnd.github+json"),
            ("x-github-api-version", FORMAT),
        ];
        // Redirects are never followed, so the token goes nowhere else.
        let answer = http::send(&url, &headers, sent.map(|json| (true, json)), None);
        let answer = answer.map_err(later)?;
        match answer.status().as_u16() {
            200 | 201 => Ok(answer),
            _ => Err(refused(answer)),
        }
    }
    /// Asks whether the token may read issues there. Nothing but an issue shows that it may make
    /// some.
    pub fn check(&self) -> Answer<()> {
        self.call("?per_page=1", None).map(drop)
    }
    /// The texts of the newest issues, closed ones too.
    fn newest(&self) -> Answer<Vec<String>> {
        let query = "?state=all&sort=created&direction=desc&per_page=100";
        let bytes = http::read(self.call(query, None)?, MAX_ANSWER).map_err(later)?;
        let issues: Vec<Issue> = serde_json::from_slice(&bytes).map_err(|_| later(UNEXPECTED))?;
        Ok(issues.into_iter().filter_map(|issue| issue.body).collect())
    }
    fn send(&self, letter: &Letter) -> Answer<u64> {
        let Letter { title, body, .. } = letter;
        let json = json!({ "title": title, "body": body, "labels": [LABEL] });
        let answer = self.call("", Some(&json.to_string()))?;
        let made = answer.status().as_u16() == 201;
        let bytes = http::read(answer, MAX_ANSWER).map_err(later)?;
        let issue = serde_json::from_slice(&bytes).ok().filter(|_| made);
        issue.map(|Made { number }| number).ok_or(later(UNEXPECTED))
    }
    /// Sends the files that wait, and deletes each one that GitHub has. `sent` hears the numbers
    /// of the new issues.
    pub fn deliver(
        &self,
        store: &Store,
        secrets: &[&str],
        mut sent: impl FnMut(u64),
    ) -> Answer<()> {
        let files = store.solved_files();
        if files.is_empty() {
            return Ok(());
        }
        // shortcut: only knows the newest hundred, look at more pages if others fill the
        // repository that fast
        let known = self.newest()?;
        let secrets = [secrets, &[&self.token]].concat();
        let mut left = None;
        for file in files {
            // The user can turn it off in between.
            if !store.solved().on {
                break;
            }
            let letter = match store.letter(&file, &secrets) {
                Ok(letter) => letter,
                // The user can do something about this one, and the others still go.
                Err(failure) => {
                    left = Some(failure);
                    continue;
                }
            };
            let id = format!("- ID: {}\n", letter.id);
            let is_there = |body: &String| body.replace("\r\n", "\n").contains(&id);
            if !known.iter().any(is_there) {
                sent(self.send(&letter)?);
            }
            fs::remove_file(&file).map_err(|error| later(error.into()))?;
        }
        match left {
            Some(failure) => Err(Refused {
                failure,
                wait: Some(HOUR),
            }),
            None => Ok(()),
        }
    }
}

/// What an answer means that is no success.
fn refused(answer: Response<Body>) -> Refused {
    let status = answer.status().as_u16();
    let header = |name: &str| {
        let value = answer.headers().get(name)?.to_str().ok()?;
        value.trim().parse::<i64>().ok()
    };
    let seconds = |seconds: i64| Duration::from_secs(seconds.clamp(60, 24 * 60 * 60) as u64);
    let used_up = header("x-ratelimit-remaining") == Some(0);
    let reset = header("x-ratelimit-reset").filter(|_| used_up);
    let reset = reset.map(|reset| reset - crate::api::now());
    let wait = header("retry-after").or(reset).map(seconds);
    if matches!(status, 403 | 429) {
        // Some limits only show in the text.
        let says = http::read(answer, 1 << 20).unwrap_or_default();
        let says = String::from_utf8_lossy(&says).to_lowercase();
        if status == 429 || wait.is_some() || says.contains("rate limit") {
            return Refused {
                failure: Failure::new(
                    "GITHUB_LIMIT",
                    "GitHub wants Atrium to wait for a while. It tries again by itself.",
                ),
                wait: Some(wait.unwrap_or(MINUTE)),
            };
        }
    }
    match status {
        401 => stop(
            "BAD_TOKEN",
            "GitHub does not accept this token. It may have expired, so make a new one.",
        ),
        403 => stop(
            "NOT_ALLOWED",
            "This token may not make issues there. Give it the permission to read and write issues of this repository.",
        ),
        404 => stop(
            "NO_REPOSITORY",
            "GitHub does not find this repository, or the token does not include it.",
        ),
        410 => stop("NO_ISSUES", "This repository has its issues turned off."),
        301 | 302 | 307 | 308 => stop(
            "MOVED",
            "This repository has another name now. Connect it again with that one.",
        ),
        400 | 422 => stop("REFUSED", "GitHub did not take a file. Open the folder and look at it."),
        _ => Refused {
            failure: UNEXPECTED,
            wait: Some(wait.unwrap_or(MINUTE)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{field, reply, Reply, Server};
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
    };
    use tempfile::{tempdir, TempDir};

    const TOKEN: &str = "github_pat_made_up";

    struct Lab {
        dir: TempDir,
        store: Store,
    }
    impl Lab {
        fn new(ids: &[&str]) -> Self {
            let dir = tempdir().unwrap();
            let store = Store::open(&dir.path().join("local.db")).unwrap();
            let lab = Self { dir, store };
            lab.store.open_solved().unwrap();
            lab.store.collect_solved(true).unwrap();
            for id in ids {
                lab.write(id, "Oak");
            }
            lab
        }
        fn write(&self, id: &str, text: &str) -> PathBuf {
            let file = self.dir.path().join(format!("solved/2026-12-30 {id}.md"));
            fs::write(
                &file,
                format!("# Solved: {text}\n\n- ID: {id}\n- Kind: crash\n"),
            )
            .unwrap();
            file
        }
        fn deliver(&self, server: &Server) -> (Answer<()>, Vec<u64>) {
            let inbox = Inbox::new("oak/ash", TOKEN).unwrap().at(&server.base);
            let mut numbers = Vec::new();
            let done = inbox.deliver(&self.store, &["Jane"], |number| numbers.push(number));
            (done, numbers)
        }
        fn numbers(&self, server: &Server) -> Vec<u64> {
            let (done, numbers) = self.deliver(server);
            done.unwrap();
            numbers
        }
        fn left(&self) -> usize {
            self.store.solved_files().len()
        }
    }
    fn is_post(request: &str) -> bool {
        request.starts_with("POST ")
    }
    /// A repository that keeps what it gets. `answer` can say something else than what is true.
    fn github(answer: impl Fn(&str) -> Option<Reply> + Send + Sync + 'static) -> Server {
        let issues = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
        Server::start(move |request| {
            let mut issues = issues.lock().unwrap();
            if is_post(request) {
                let body = request.split_once("\r\n\r\n").unwrap().1;
                let special = answer(request);
                if special.as_ref().is_none_or(|reply| reply.cut == 0) {
                    issues.push(serde_json::from_str(body).unwrap());
                }
                let number = json!({ "number": issues.len() });
                return special.unwrap_or_else(|| reply(201, "", number.to_string()));
            }
            answer(request).unwrap_or_else(|| reply(200, "", json!(*issues).to_string()))
        })
    }

    #[test]
    fn a_file_becomes_an_issue_and_goes() {
        let lab = Lab::new(&["0a", "0b"]);
        lab.write("0b", "Jane");
        let server = github(|_| None);
        assert_eq!(lab.numbers(&server), [1, 2]);
        assert_eq!(lab.left(), 0);
        let requests = std::mem::take(&mut *server.requests.lock().unwrap());
        assert_eq!(requests.len(), 3);
        for request in &requests {
            assert_eq!(
                field(request, "authorization"),
                Some("Bearer github_pat_made_up")
            );
            assert!(request.contains(" /repos/oak/ash/issues"), "{request}");
        }
        let sent = requests[1].split_once("\r\n\r\n").unwrap().1;
        let sent: serde_json::Value = serde_json::from_str(sent).unwrap();
        let body = "# Solved: Oak\n\n- ID: 0a\n- Kind: crash\n";
        let expected = json!({ "title": "Solved: Oak", "body": body, "labels": ["finding"] });
        assert_eq!(sent, expected);
        // The name of the user is a secret here.
        assert!(!requests[2].contains("Jane"), "{}", requests[2]);
        // It is off, and then nothing waits.
        lab.write("0c", "Ash");
        lab.store.collect_solved(false).unwrap();
        assert!(lab.numbers(&server).is_empty());
        assert_eq!(lab.left(), 1);
        assert!(!server.paths().iter().any(|path| path.ends_with("/issues")));
        fs::remove_file(&lab.store.solved_files()[0]).unwrap();
        assert!(lab.numbers(&server).is_empty());
        assert!(server.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn a_lost_answer_makes_no_second_issue() {
        let lab = Lab::new(&["0a"]);
        let lost = Arc::new(Mutex::new(true));
        let server = github(move |request| {
            let lose = is_post(request) && std::mem::take(&mut *lost.lock().unwrap());
            lose.then(|| Reply {
                cut: 0,
                ..reply(201, "", "{\"number\":1}")
            })
        });
        let (done, numbers) = lab.deliver(&server);
        let failure = done.unwrap_err();
        assert_eq!(
            (failure.failure.code, failure.wait),
            ("OFFLINE", Some(MINUTE))
        );
        assert_eq!((numbers.len(), lab.left()), (0, 1));
        // It is there already, and only the others are sent.
        lab.write("0b", "Ash");
        assert_eq!(lab.numbers(&server), [2]);
        assert_eq!(lab.left(), 0);
    }

    #[test]
    fn files_stay_until_github_has_them() {
        let lab = Lab::new(&["0a"]);
        let soon = crate::api::now() + 600;
        let reset = format!("x-ratelimit-remaining: 0\r\nx-ratelimit-reset: {soon}\r\n");
        let cases = [
            (401, "", "", "BAD_TOKEN", None),
            (403, "", "", "NOT_ALLOWED", None),
            (404, "", "", "NO_REPOSITORY", None),
            (410, "", "", "NO_ISSUES", None),
            (422, "", "", "REFUSED", None),
            (307, "location: /elsewhere\r\n", "", "MOVED", None),
            (
                403,
                "",
                "You have exceeded a secondary rate limit",
                "GITHUB_LIMIT",
                Some(60),
            ),
            (403, "retry-after: 90\r\n", "", "GITHUB_LIMIT", Some(90)),
            (429, "retry-after: 5\r\n", "", "GITHUB_LIMIT", Some(60)),
            (429, "", "", "GITHUB_LIMIT", Some(60)),
            (403, reset.as_str(), "", "GITHUB_LIMIT", Some(600)),
            (500, "", "", "UNEXPECTED_ANSWER", Some(60)),
            (
                503,
                "retry-after: 120\r\n",
                "",
                "UNEXPECTED_ANSWER",
                Some(120),
            ),
        ];
        for (status, headers, body, code, wait) in cases {
            for post in [true, false] {
                let (headers, body) = (headers.to_owned(), body.to_owned());
                let server = Server::start(move |request| match is_post(request) == post {
                    true => reply(status, &headers, body.clone()),
                    false => reply(200, "", "[]"),
                });
                let failure = lab.deliver(&server).0.unwrap_err();
                assert_eq!(failure.failure.code, code, "{status}");
                let seconds = failure.wait.map(|wait| wait.as_secs());
                let near = |a: u64, b: u64| a.abs_diff(b) <= 5;
                let same = seconds.zip(wait).is_some_and(|(a, b)| near(a, b));
                assert!(same || seconds == wait, "{status}: {seconds:?}");
                assert!(!failure.failure.message.contains(TOKEN));
                assert_eq!(lab.left(), 1);
                assert!(!server.paths().iter().any(|path| path == "/elsewhere"));
            }
        }
        // Nobody answers there.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", port.local_addr().unwrap());
        drop(port);
        let inbox = Inbox::new("oak/ash", TOKEN).unwrap().at(&base);
        let failure = inbox.deliver(&lab.store, &[], |_| ()).unwrap_err();
        assert_eq!(
            (failure.failure.code, failure.wait),
            ("OFFLINE", Some(MINUTE))
        );
        assert_eq!(lab.left(), 1);
        // A success that is none keeps the file as well.
        let server = Server::start(|request| match is_post(request) {
            true => reply(200, "", "{\"number\":1}"),
            false => reply(200, "", "[]"),
        });
        assert!(lab.deliver(&server).0.is_err());
        assert_eq!(lab.left(), 1);
    }

    #[test]
    fn a_file_with_something_private_stays_and_the_others_go() {
        let lab = Lab::new(&["0a", "0b"]);
        let own = lab.write("0a", "D:\\Mods\\Oak");
        let server = github(|_| None);
        let (done, numbers) = lab.deliver(&server);
        let failure = done.unwrap_err();
        assert_eq!(
            (failure.failure.code, failure.wait),
            ("PRIVATE", Some(HOUR))
        );
        assert_eq!(numbers, [1]);
        // A Mac has two names for its temporary folder.
        let left = lab.store.solved_files();
        assert_eq!((left.len(), left[0].file_name()), (1, own.file_name()));
    }

    #[test]
    fn an_inbox_is_a_repository_and_a_token() {
        for name in [
            "oak/ash.js",
            " https://github.com/oak/ash.js/ ",
            "github.com/oak/ash.js.git",
        ] {
            let inbox = Inbox::new(name, " made-up\n").unwrap();
            assert_eq!(inbox.repository(), "oak/ash.js", "{name}");
            let again = Inbox::from_secret(&inbox.to_secret()).unwrap();
            assert_eq!(
                (again.repository(), again.token()),
                ("oak/ash.js", "made-up")
            );
            assert_eq!(again.server, "https://api.github.com");
        }
        for name in [
            "",
            "oak",
            "oak/",
            "/ash",
            "a/b/c",
            "oak/..",
            "oak/a?b",
            "https://example.com/oak/ash",
        ] {
            let failure = Inbox::new(name, "x").err().unwrap();
            assert_eq!(failure.code, "INVALID_REPOSITORY", "{name}");
        }
        for token in ["", "two words", "line\nbreak", "ö"] {
            let failure = Inbox::new("oak/ash", token).err().unwrap();
            assert_eq!(failure.code, "INVALID_TOKEN", "{token}");
        }
        let server = Server::start(|_| reply(401, "", ""));
        let inbox = Inbox::new("oak/ash", TOKEN).unwrap().at(&server.base);
        assert_eq!(inbox.check().unwrap_err().failure.code, "BAD_TOKEN");
        assert_eq!(server.paths(), ["/repos/oak/ash/issues?per_page=1"]);
    }
}
