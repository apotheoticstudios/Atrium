//! Everything here talks to a tiny server on this machine.
use crate::{
    api::{Api, Revision},
    downloads::*,
    fetch,
    links::{parse_link, Link, Pass},
    updates::check_updates,
    Failure,
};
use atrium_storage::nexus::{origin, Outcome, Source};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Barrier, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::{tempdir, TempDir};

pub(crate) struct Reply {
    pub head: String,
    pub body: Vec<u8>,
    /// Ends the connection after this many bytes of the body.
    pub cut: usize,
    /// Waits this long before each piece of the body.
    pub pause: Duration,
}
pub(crate) fn reply(status: u16, headers: &str, body: impl Into<Vec<u8>>) -> Reply {
    let body = body.into();
    Reply {
        head: format!(
            "HTTP/1.1 {status} X\r\nconnection: close\r\ncontent-length: {}\r\n{headers}\r\n",
            body.len()
        ),
        cut: body.len(),
        body,
        pause: Duration::ZERO,
    }
}
/// The part of a file that the request asks for, or all of it.
fn file(request: &str, body: &[u8], tag: &str) -> Reply {
    let tagged = format!("etag: \"{tag}\"\r\n");
    let same = field(request, "if-range").is_some_and(|sent| sent == format!("\"{tag}\""));
    match field(request, "range").filter(|_| same) {
        Some(range) => {
            let (start, end) = range[6..].split_once('-').unwrap();
            let start: usize = start.parse().unwrap();
            let (end, total) = (end.parse().unwrap_or(body.len() - 1), body.len());
            let headers = format!("{tagged}content-range: bytes {start}-{end}/{total}\r\n");
            reply(206, &headers, &body[start..=end])
        }
        None => reply(200, &format!("{tagged}accept-ranges: bytes\r\n"), body),
    }
}
pub(crate) fn field<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    request.lines().find_map(|line| {
        let (key, value) = line.split_once(": ")?;
        key.eq_ignore_ascii_case(name).then_some(value)
    })
}

pub(crate) struct Server {
    pub base: String,
    pub requests: Arc<Mutex<Vec<String>>>,
}
impl Server {
    pub fn start(answer: impl Fn(&str) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, answer) = (requests.clone(), Arc::new(answer));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (seen, answer) = (seen.clone(), answer.clone());
                thread::spawn(move || serve(stream.unwrap(), &seen, &*answer));
            }
        });
        Self { base, requests }
    }
    /// The paths that were asked for since the last call.
    pub fn paths(&self) -> Vec<String> {
        let requests = std::mem::take(&mut *self.requests.lock().unwrap());
        let path = |request: String| request.split(' ').nth(1).unwrap().to_owned();
        requests.into_iter().map(path).collect()
    }
}
fn serve(mut stream: TcpStream, seen: &Mutex<Vec<String>>, answer: &dyn Fn(&str) -> Reply) {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).unwrap_or(0) == 0 {
            return;
        }
        head.push(byte[0]);
    }
    let mut request = String::from_utf8(head).unwrap();
    let length = field(&request, "content-length").map_or(0, |length| length.parse().unwrap());
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    request.push_str(&String::from_utf8(body).unwrap());
    seen.lock().unwrap().push(request.clone());
    let reply = answer(&request);
    // The other side may hang up at any time.
    let _ = stream.write_all(reply.head.as_bytes());
    for piece in reply.body[..reply.cut].chunks(64 * 1024) {
        thread::sleep(reply.pause);
        if stream.write_all(piece).is_err() {
            return;
        }
    }
}

fn pass(link: &str) -> Option<Pass> {
    match parse_link(link) {
        Ok(Link::File { pass, .. }) => pass,
        _ => panic!("{link}"),
    }
}
fn code<T>(result: Result<T, Failure>) -> &'static str {
    result.err().map_or("fine", |failure| failure.code)
}

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn small_files_come_only_over_secure_connections() {
    let server = Server::start(|request| {
        let path = request.split(' ').nth(1).unwrap();
        match path {
            "/list" => reply(200, "", "plugins"),
            "/moved" => reply(302, "location: /list\r\n", ""),
            "/circle" => reply(301, "location: /circle\r\n", ""),
            "/plain" => reply(302, "location: http://192.0.2.1/list\r\n", ""),
            "/lost" => reply(302, "", ""),
            "/cut" => Reply {
                cut: 3,
                ..reply(200, "", "plugins")
            },
            "/slow" => Reply {
                pause: Duration::from_millis(100),
                ..reply(200, "", vec![0; 20 << 16])
            },
            "/silent" => Reply {
                pause: SECOND * 3,
                ..reply(200, "", "plugins")
            },
            "/broken" => reply(500, "", "plugins"),
            _ => reply(404, "", ""),
        }
    });
    let get = |path: &str| fetch(&format!("{}{path}", server.base), 7, SECOND * 5);
    assert_eq!(get("/list").unwrap(), b"plugins");
    assert_eq!(get("/moved").unwrap(), b"plugins");
    let short = fetch(&format!("{}/list", server.base), 6, SECOND);
    assert_eq!(code(short), "UNEXPECTED_ANSWER");
    for (path, expected) in [
        ("/circle", "UNEXPECTED_ANSWER"),
        ("/lost", "UNEXPECTED_ANSWER"),
        ("/broken", "UNEXPECTED_ANSWER"),
        ("/plain", "INSECURE_ADDRESS"),
        ("/cut", "OFFLINE"),
        ("/silent", "OFFLINE"),
        ("/none", "NOT_FOUND"),
    ] {
        assert_eq!(code(get(path)), expected, "{path}");
    }
    let started = Instant::now();
    let slow = fetch(&format!("{}/slow", server.base), 2 << 20, SECOND / 2);
    assert_eq!(code(slow), "OFFLINE");
    assert!(started.elapsed() < SECOND * 2);
    for address in ["http://192.0.2.1/list", "file:///etc/hosts", "list", ""] {
        assert_eq!(
            code(fetch(address, 7, SECOND)),
            "INSECURE_ADDRESS",
            "{address}"
        );
    }
    // Nothing listens on this port any more.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    assert_eq!(code(fetch(&format!("http://{port}"), 7, SECOND)), "OFFLINE");
}

const USER: &str =
    r#"{"user_id":5,"key":"secret","name":"Tester","is_premium":true,"email":"a@b.example"}"#;

/// Nexus Mods with a valid key and whatever `answer` says to the rest of the path.
fn nexus(answer: impl Fn(&str, &str) -> Reply + Send + Sync + 'static) -> (Server, Arc<Api>) {
    let server = Server::start(move |request| {
        let path = request.split(' ').nth(1).unwrap();
        match path.strip_prefix("/v1/games/skyrimspecialedition/mods/") {
            Some(path) => answer(path, request),
            None if path == "/v1/users/validate.json" => match field(request, "apikey") {
                Some("secret") => reply(200, "", USER),
                _ => reply(401, "", r#"{"message":"Please provide a valid API Key"}"#),
            },
            None => answer(path, request),
        }
    });
    let api = Arc::new(Api::at(format!("{}/v1/", server.base)));
    assert_eq!(api.set_key(" secret\n").unwrap().name, "Tester");
    server.paths();
    (server, api)
}

#[test]
fn the_key_is_checked_kept_and_never_shown() {
    let (server, api) = nexus(|_, _| reply(302, "location: /elsewhere\r\n", ""));
    let account = api.account().unwrap();
    assert!(account.premium);
    assert!(!serde_json::to_string(&account).unwrap().contains("secret"));
    assert_eq!(code(api.set_key("wrong")), "KEY_REFUSED");
    for text in ["", "  ", "two words", "k\u{e9}y", &"k".repeat(2000)] {
        assert_eq!(code(api.set_key(text)), "INVALID_KEY");
    }
    assert_eq!(api.account().unwrap(), account);
    assert_eq!(api.check_key().unwrap(), account);
    let request = server.requests.lock().unwrap().pop().unwrap();
    assert_eq!(field(&request, "application-name"), Some("Atrium"));
    assert_eq!(field(&request, "application-version"), Some(crate::VERSION));
    let agent = field(&request, "user-agent").unwrap();
    assert!(
        agent.starts_with(&format!("Atrium/{} (", crate::VERSION)),
        "{agent}"
    );
    // No redirect may carry the key somewhere else.
    server.paths();
    assert_eq!(code(api.mod_page(1)), "UNEXPECTED_ANSWER");
    assert_eq!(server.paths().len(), 1);

    api.reload_key();
    assert!(api.account().is_none());
    assert_eq!(code(api.check_key()), "NO_KEY");
    assert_eq!(code(api.files(1)), "NO_KEY");
    assert_eq!(server.paths().len(), 0);
}

#[test]
fn each_refusal_has_its_own_reason() {
    let limits = "x-rl-daily-remaining: 0\r\nx-rl-daily-reset: 2199-02-02 00:00:00 +0000\r\n\
                  x-rl-hourly-remaining: 0\r\nx-rl-hourly-reset: 2019-02-01T12:00:00+00:00\r\n";
    let (server, api) = nexus(move |path, _| match path {
        "1.json" => reply(
            200,
            "",
            r#"{"mod_id":1,"name":null,"available":true,"new":[1]}"#,
        ),
        "2.json" => reply(403, "", "{}"),
        "3.json" => reply(404, "", "{}"),
        "4.json" => reply(429, limits, "{}"),
        "5.json" => reply(429, "", "<html>"),
        "6.json" => reply(200, "", "<html>"),
        "7.json" => reply(200, "", r#"{"mod_id":1,"name":"#),
        "8.json" => reply(521, "", "Bad Gateway"),
        "9.json" => reply(200, "", vec![b' '; (32 << 20) + 1]),
        "10.json" => reply(202, "", ""),
        "1/files/400/download_link.json" => reply(400, "", "{}"),
        "1/files/403/download_link.json" => reply(403, "", "{}"),
        "1/files/404/download_link.json" => reply(404, "", "{}"),
        "1/files/410/download_link.json" => reply(410, "", "{}"),
        "1/files/1/download_link.json" => reply(200, "", "[]"),
        "1/files/2/download_link.json" => reply(
            200,
            "",
            r#"[{"URI":"http://192.0.2.1/a"},{"URI":"nonsense"}]"#,
        ),
        "1/files/3/download_link.json?key=a%2Bb&expires=17" => reply(
            200,
            "",
            r#"[{"URI":"https://a.example/A B [x] | y.7z?md5=_-&expires=1"}]"#,
        ),
        "md5_search/0123456789abcdef0123456789abcdef.json" => reply(
            200,
            "",
            r#"[{"mod":{"mod_id":9},"file_details":{"file_id":8,"md5":"0123","size_in_bytes":null}}]"#,
        ),
        _ => panic!("{path}"),
    });
    assert_eq!(api.mod_page(1).unwrap().mod_id, 1);
    assert!(api.limits().is_none());
    for (id, expected) in [
        (2, "NOT_FOUND"),
        (3, "NOT_FOUND"),
        (4, "LIMIT_REACHED"),
        (5, "SERVER_DOWN"),
        (6, "UNEXPECTED_ANSWER"),
        (7, "UNEXPECTED_ANSWER"),
        (8, "SERVER_DOWN"),
        (9, "UNEXPECTED_ANSWER"),
        (10, "UNEXPECTED_ANSWER"),
    ] {
        assert_eq!(code(api.mod_page(id)), expected, "{id}");
    }
    let limits = api.limits().unwrap();
    assert_eq!(
        (limits.daily_remaining, limits.hourly_reset),
        (0, 1_549_022_400)
    );
    for (id, expected) in [
        (400, "LINK_REFUSED"),
        (403, "PREMIUM_NEEDED"),
        (404, "NOT_FOUND"),
        (410, "LINK_EXPIRED"),
        (1, "UNEXPECTED_ANSWER"),
        (2, "UNEXPECTED_ANSWER"),
    ] {
        assert_eq!(code(api.mirrors(1, id, None)), expected, "{id}");
    }
    let link = "nxm://skyrimspecialedition/mods/1/files/3?key=a%2Bb&expires=17&user_id=5";
    let mirrors = api.mirrors(1, 3, pass(link).as_ref()).unwrap();
    assert_eq!(mirrors[0].path(), "/A%20B%20[x]%20|%20y.7z");
    let found = api.find("0123456789abcdef0123456789abcdef").unwrap();
    assert_eq!((found[0].0.mod_id, found[0].1.file_id), (9, 8));
    server.paths();
    assert_eq!(code(api.find("../../users/validate")), "NOT_FOUND");
    assert!(server.paths().is_empty());
}

fn source(id: &str, mod_id: u32, file_id: Option<u32>) -> Source {
    Source {
        variant_id: id.into(),
        mod_id,
        file_id,
        filename: None,
        checked: None,
        outcome: None,
        ignored: None,
    }
}
fn newer(source: &Source) -> Option<u32> {
    match source.outcome {
        Some(Outcome::Newer { file_id, .. }) => Some(file_id),
        _ => None,
    }
}
fn check(api: &Api, sources: Vec<Source>) -> (Vec<Source>, &'static str) {
    let (mut found, failure) = check_updates(api, sources, &AtomicBool::new(false), |done, all| {
        assert!(done <= all)
    });
    found.sort_by(|a, b| a.variant_id.cmp(&b.variant_id));
    (found, failure.map_or("fine", |failure| failure.code))
}

#[test]
fn a_second_look_only_asks_for_mods_that_changed() {
    let now = crate::api::now();
    let (server, api) = nexus(move |path, _| match path {
        "1/files.json" | "2/files.json" => reply(
            200,
            "",
            r#"{"files":[
                {"file_id":10,"name":"Pines","version":"1","category_id":4,"file_name":"Pines-1-1-1600000000.zip","uploaded_timestamp":1600000000},
                {"file_id":11,"name":"Pines","version":"2","category_id":1,"file_name":"b.zip","uploaded_timestamp":1600000100}],
             "file_updates":[{"old_file_id":10,"new_file_id":11,"old_file_name":"a.zip","new_file_name":"b.zip","uploaded_timestamp":1}]}"#,
        ),
        "3/files.json" => reply(404, "", "{}"),
        "4/files.json" => reply(200, "", "{"),
        "5/files.json" | "10/files.json" => reply(401, "", "{}"),
        "updated.json?period=1w" => reply(
            200,
            "",
            format!(
                r#"[{{"mod_id":2,"latest_file_update":{now},"latest_mod_activity":{now}}},
                    {{"mod_id":1,"latest_file_update":{},"latest_mod_activity":{now}}}]"#,
                now - 5 * 86_400
            ),
        ),
        "updated.json?period=1m" => reply(200, "", "[]"),
        _ => panic!("{path}"),
    });
    let sources = vec![
        source("a", 1, Some(10)),
        source("b", 1, Some(11)),
        source("c", 2, Some(10)),
        source("d", 3, Some(1)),
    ];
    let (first, failure) = check(&api, sources);
    assert_eq!(failure, "fine");
    let mut paths = server.paths();
    paths.sort();
    let files = |id| format!("/v1/games/skyrimspecialedition/mods/{id}/files.json");
    let updated =
        |period| format!("/v1/games/skyrimspecialedition/mods/updated.json?period={period}");
    assert_eq!(paths, [files(1), files(2), files(3)]);
    let found: Vec<_> = first.iter().map(newer).collect();
    assert_eq!(found, [Some(11), None, Some(11), None]);
    assert_eq!(first[1].outcome, Some(Outcome::Current));
    assert_eq!(first[3].outcome, Some(Outcome::Unknown));

    let (again, _) = check(&api, first.clone());
    assert_eq!(server.paths(), [updated("1w"), files(2)]);
    let outcomes = |sources: &[Source]| {
        sources
            .iter()
            .map(|s| s.outcome.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(outcomes(&again), outcomes(&first));

    // Too long ago for the list of a week, then also for the one of a month.
    let mut old = first.clone();
    old[0].checked = Some(now - 20 * 86_400);
    check(&api, old.clone());
    assert_eq!(server.paths(), [updated("1m")]);
    for source in &mut old {
        source.checked = Some(now - 30 * 86_400);
    }
    check(&api, old);
    assert_eq!(server.paths().len(), 3);

    // One odd answer does not keep the others from being looked at, but some do.
    let (found, failure) = check(
        &api,
        vec![source("a", 1, Some(10)), source("b", 4, Some(1))],
    );
    assert_eq!((found.len(), failure), (1, "UNEXPECTED_ANSWER"));
    server.paths();
    let many = (0..50)
        .map(|i| source(&i.to_string(), 5 + i % 2 * 5, None))
        .collect();
    let (found, failure) = check(&api, many);
    assert_eq!((found.len(), failure), (0, "KEY_REFUSED"));

    let (found, failure) = check_updates(&api, first, &AtomicBool::new(true), |_, _| ());
    assert_eq!((found.len(), failure.is_none()), (3, true));
}

/// Downloads in a temporary folder, with the events that they send.
struct Setup {
    dir: TempDir,
    api: Arc<Api>,
    downloads: Arc<Downloads>,
    events: mpsc::Receiver<Event>,
}
impl Setup {
    fn new(api: Arc<Api>) -> Self {
        let dir = tempdir().unwrap();
        let (downloads, events) = Self::open(dir.path(), &api);
        Self {
            dir,
            api,
            downloads,
            events,
        }
    }
    fn open(folder: &Path, api: &Arc<Api>) -> (Arc<Downloads>, mpsc::Receiver<Event>) {
        let (sender, events) = mpsc::channel();
        let tell = move |event| {
            let _ = sender.send(event);
        };
        let downloads = Downloads::open(folder.to_owned(), api.clone(), tell).unwrap();
        (downloads, events)
    }
    fn restart(&mut self) {
        // Quitting ends the threads of downloads, and here they end by themselves.
        while Arc::strong_count(&self.downloads) > 1 {
            thread::sleep(Duration::from_millis(5));
        }
        (self.downloads, self.events) = Self::open(self.dir.path(), &self.api);
    }
    /// Waits for the next event that `pick` wants.
    fn wait<T>(&self, mut pick: impl FnMut(&Self, Event) -> Option<T>) -> T {
        let until = Instant::now() + SECOND * 20;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let event = self.events.recv_timeout(left).expect("nothing happened");
            if let Some(found) = pick(self, event) {
                return found;
            }
        }
    }
    fn ready(&self) -> Ready {
        self.wait(|_, event| match event {
            Event::Ready(ready) => Some(ready),
            _ => None,
        })
    }
    fn failure(&self) -> String {
        self.wait(|this, _| Some(this.only().details.error?.code))
    }
    fn failure_now(&self) -> String {
        self.only().details.error.unwrap().code
    }
    fn files(&self) -> Vec<String> {
        let all = fs::read_dir(self.dir.path()).unwrap();
        all.map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }
    fn only(&self) -> Download {
        let [only] = <[Download; 1]>::try_from(self.downloads.list()).unwrap();
        only
    }
}

fn contents(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i * 31 % 251) as u8).collect()
}
const SIZE: usize = 600_000;

/// Mod 7 with file 8 behind the mirrors in `servers`, which `send` answers for.
fn shop(
    details: &'static str,
    servers: &'static [&'static str],
    send: impl Fn(&str, &str) -> Reply + Send + Sync + 'static,
) -> (Server, Arc<Api>) {
    nexus(move |path, request| {
        let host = field(request, "host").unwrap();
        match path.split('?').next().unwrap() {
            "7.json" => reply(
                200,
                "",
                r#"{"mod_id":7,"name":"Quiet Rivers","version":"3","author":"Someone"}"#,
            ),
            "7/files/8.json" => reply(200, "", details),
            "7/files/8/download_link.json" => {
                let link = |name: &&str| format!(r#"{{"URI":"http://{host}/{name}"}}"#);
                let links: Vec<_> = servers.iter().map(link).collect();
                reply(200, "", format!("[{}]", links.join(",")))
            }
            _ => send(path, request),
        }
    })
}
const PLAIN: &str = r#"{"file_id":8,"name":"Main file","version":"1.2","category_id":1,"file_name":"Quiet Rivers 7 1.2.zip"}"#;

#[test]
fn a_download_becomes_a_file_that_knows_where_it_came_from() {
    let (server, api) = shop(PLAIN, &["cdn"], |_, request| {
        file(request, &contents(SIZE), "a")
    });
    let mut setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    let ready = setup.ready();
    assert_eq!(fs::read(&ready.path).unwrap(), contents(SIZE));
    let details = &ready.details;
    assert_eq!(
        [
            &details.filename,
            &details.name,
            &details.version,
            &details.author
        ],
        ["Quiet Rivers 7 1.2.zip", "Quiet Rivers", "1.2", "Someone"]
    );
    let found = origin(&ready.path).unwrap();
    assert_eq!((found.mod_id, found.file_id), (7, Some(8)));
    assert_eq!(
        (setup.only().state, setup.only().done),
        (State::Finished, SIZE as u64)
    );
    // The key only goes to the API.
    let requests = server.requests.lock().unwrap().clone();
    let sent = requests
        .iter()
        .find(|r| r.starts_with("GET /cdn "))
        .unwrap();
    assert!(!sent.contains("secret"));

    // Asking again offers the same file, also after a restart.
    setup.restart();
    server.paths();
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.ready().path, ready.path);
    assert!(server.paths().is_empty());
    let other = setup.dir.path().join("Quiet Rivers 7 1.2.zip");
    setup.downloads.imported(&other);
    assert_eq!(setup.downloads.list().len(), 1);
    setup.downloads.imported(&ready.path);
    assert_eq!(setup.files(), ["log.json"]);

    // What it was stays, also after a restart, and it can come again.
    for _ in 0..2 {
        let past = setup.only();
        assert_eq!(
            (past.state, past.total),
            (State::Imported, Some(SIZE as u64))
        );
        assert!(past.details.at.is_some() && past.details.version == "1.2");
        setup.restart();
    }
    let log = fs::read_to_string(setup.dir.path().join("log.json")).unwrap();
    assert!(!log.contains("http") && !log.contains("secret"), "{log}");
    server.paths();
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.only().details.name, "Quiet Rivers");
    assert_eq!(fs::read(setup.ready().path).unwrap(), contents(SIZE));
    // The new folder counts more than the old line of the log.
    setup.restart();
    assert_eq!(setup.only().state, State::Finished);
}

#[test]
fn a_download_asks_for_everything_at_once() {
    // Nobody gets an answer before all three are asked for.
    let together = Barrier::new(3);
    let (server, api) = nexus(move |path, request| {
        let host = field(request, "host").unwrap();
        if path != "/cdn" {
            together.wait();
        }
        match path {
            "7.json" => reply(200, "", r#"{"mod_id":7,"name":"Quiet Rivers"}"#),
            "7/files/8.json" => reply(200, "", PLAIN),
            "7/files/8/download_link.json" => {
                reply(200, "", format!(r#"[{{"URI":"http://{host}/cdn"}}]"#))
            }
            _ => reply(200, "", "small"),
        }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(fs::read(setup.ready().path).unwrap(), b"small");
    assert_eq!(server.paths().len(), 4);
}

#[test]
fn a_cut_connection_goes_on_where_it_stopped() {
    let (server, api) = shop(PLAIN, &["cdn"], |_, request| {
        let whole = file(request, &contents(SIZE), "a");
        let cut = whole.cut.min(200_000);
        Reply { cut, ..whole }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(fs::read(setup.ready().path).unwrap(), contents(SIZE));
    let requests = server.requests.lock().unwrap();
    let ranges: Vec<_> = requests.iter().filter_map(|r| field(r, "range")).collect();
    assert_eq!(ranges, ["bytes=200000-", "bytes=400000-"]);
}

#[test]
fn servers_without_ranges_or_with_another_file_start_over() {
    // The file changes after its first part, and once more in a way that breaks the rules.
    let calls = Mutex::new(0);
    let (_server, api) = shop(PLAIN, &["cdn"], move |_, request| {
        let mut calls = calls.lock().unwrap();
        *calls += 1;
        let new = [&b"new"[..], &contents(SIZE)].concat();
        match *calls {
            1 => Reply {
                cut: 300_000,
                ..file(request, &contents(SIZE), "a")
            },
            2 => {
                assert_eq!(field(request, "if-range"), Some("\"a\""));
                Reply {
                    cut: 300_001,
                    ..file(request, &new, "b")
                }
            }
            3 => reply(206, "content-range: bytes 5-9/10\r\n", "wrong"),
            4 => reply(416, "", ""),
            5 => {
                assert_eq!(field(request, "range"), None);
                reply(200, "last-modified: Mon, 03 Aug 2026 09:41:00 GMT\r\n", new)
            }
            _ => panic!("{request}"),
        }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    let whole = fs::read(setup.ready().path).unwrap();
    assert_eq!((whole.len(), &whole[..4]), (SIZE + 3, &b"new\0"[..]));
}

#[test]
fn a_paused_download_goes_on_after_a_restart() {
    let slow = Arc::new(AtomicBool::new(true));
    let is_slow = slow.clone();
    let (server, api) = shop(PLAIN, &["cdn"], move |_, request| {
        let pause = if is_slow.load(Ordering::Relaxed) {
            150
        } else {
            0
        };
        Reply {
            pause: Duration::from_millis(pause),
            ..file(request, &contents(SIZE), "a")
        }
    });
    let mut setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    setup.wait(|_, event| matches!(event, Event::Progress { done: 1.., .. }).then_some(()));
    setup.downloads.pause("7-8").unwrap();
    assert_eq!(setup.only().state, State::Paused);
    // Nothing half done is there to be imported.
    assert_eq!(code(setup.downloads.ready("7-8")), "MISSING_DOWNLOAD");
    setup.wait(|this, _| (this.only().done > 0).then_some(()));
    let folder = setup.dir.path().join("7-8");
    assert!(!folder.join("Quiet Rivers 7 1.2.zip").exists());
    let saved = fs::read_to_string(folder.join("details.json")).unwrap();
    assert!(
        !saved.contains("http") && !saved.contains("secret"),
        "{saved}"
    );
    setup.restart();
    let before = setup.only();
    assert!(before.state == State::Paused && before.done > 0 && before.done < SIZE as u64);
    assert_eq!(before.total, Some(SIZE as u64));
    slow.store(false, Ordering::Relaxed);
    server.requests.lock().unwrap().clear();
    setup.downloads.resume("7-8").unwrap();
    assert_eq!(fs::read(setup.ready().path).unwrap(), contents(SIZE));
    let requests = server.requests.lock().unwrap();
    let range = field(requests.last().unwrap(), "range").unwrap();
    assert_eq!(range, format!("bytes={}-", before.done));
}

/// Enough for several connections.
const LARGE: usize = 3_050_000;
fn large() -> &'static [u8] {
    static LARGE_FILE: OnceLock<Vec<u8>> = OnceLock::new();
    LARGE_FILE.get_or_init(|| contents(LARGE))
}
/// Without printing all of it.
fn same(path: &Path, expected: &[u8]) {
    let found = fs::read(path).unwrap();
    let other = found.iter().zip(expected).position(|(a, b)| a != b);
    assert_eq!((found.len(), other), (expected.len(), None));
}
fn ranges(server: &Server) -> Vec<String> {
    let requests = server.requests.lock().unwrap();
    let ranges = requests.iter().filter_map(|r| field(r, "range"));
    ranges.map(str::to_owned).collect()
}

#[test]
fn a_large_file_comes_over_several_connections() {
    let (server, api) = shop(PLAIN, &["cdn"], |_, request| Reply {
        pause: Duration::from_millis(20),
        ..file(request, large(), "a")
    });
    let setup = Setup::new(api);
    let started = Instant::now();
    setup.downloads.add(7, 8, None).unwrap();
    let mut last = 0;
    let ready = setup.wait(|_, event| match event {
        Event::Ready(ready) => Some(ready),
        Event::Progress { done, total, .. } => {
            assert!(last <= done && done <= total);
            last = done;
            None
        }
        _ => None,
    });
    let took = started.elapsed();
    same(&ready.path, large());
    let md5 = md5(&ready.path, &AtomicBool::new(false)).unwrap();
    assert_eq!(setup.downloads.sums(&ready.path).unwrap().md5, md5);
    // The first piece comes with the first answer, which has no range.
    let mut asked = ranges(&server);
    asked.sort_by_key(|range| {
        range[6..]
            .split_once('-')
            .unwrap()
            .0
            .parse::<u32>()
            .unwrap()
    });
    assert_eq!(asked.len(), 15);
    assert_eq!(asked[0], "bytes=200000-399999");
    assert_eq!(asked[14], "bytes=3000000-3049999");
    let alone = Duration::from_millis(20) * (LARGE / (64 * 1024)) as u32;
    println!("{took:?} instead of {alone:?}");

    // Nexus Mods limits free accounts, which come here with a link of the website.
    setup.downloads.imported(&ready.path);
    server.paths();
    let link = "nxm://skyrimspecialedition/mods/7/files/8?key=k&expires=4102444800&user_id=1";
    setup.downloads.add(7, 8, pass(link)).unwrap();
    same(&setup.ready().path, large());
    assert_eq!(ranges(&server), [""; 0]);
}

#[test]
fn several_connections_can_fail_and_change_their_mind() {
    // Each of them breaks off once in a while.
    let (server, api) = shop(PLAIN, &["cdn"], |_, request| {
        let whole = file(request, large(), "a");
        let cut = whole.cut.min(130_000);
        Reply { cut, ..whole }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    same(&setup.ready().path, large());
    assert!(ranges(&server).contains(&"bytes=330000-399999".into()));

    // This server only allows one.
    let (server, api) = shop(PLAIN, &["cdn"], |_, request| {
        match field(request, "range").is_some_and(|range| !range.ends_with('-')) {
            true => reply(503, "", ""),
            false => file(request, large(), "a"),
        }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    same(&setup.ready().path, large());
    assert!(ranges(&server).last().unwrap().ends_with('-'));

    // The connection is away for a while, and afterwards there are several again.
    let calls = Mutex::new(0);
    let (server, api) = shop(PLAIN, &["cdn"], move |_, request| {
        let mut calls = calls.lock().unwrap();
        *calls += 1;
        let whole = file(request, large(), "a");
        match *calls {
            1 => Reply {
                cut: 100_000,
                ..whole
            },
            2..=12 => Reply {
                head: String::new(),
                cut: 0,
                ..whole
            },
            _ => whole,
        }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    same(&setup.ready().path, large());
    assert!(!ranges(&server).last().unwrap().ends_with('-'));

    // The same once the address is too old, which only one connection can tell.
    let old = AtomicBool::new(true);
    let (server, api) = shop(PLAIN, &["cdn"], move |_, request| {
        let whole = file(request, large(), "a");
        let Some(range) = field(request, "range") else {
            let cut = 100_000;
            return Reply { cut, ..whole };
        };
        if !old.load(Ordering::Relaxed) {
            return whole;
        }
        old.store(!range.ends_with('-'), Ordering::Relaxed);
        reply(403, "", "")
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    same(&setup.ready().path, large());
    assert!(!ranges(&server).last().unwrap().ends_with('-'));

    // The file changes while its pieces arrive.
    let new = || [&b"new"[..], large()].concat();
    let calls = Mutex::new(0);
    let (_server, api) = shop(PLAIN, &["cdn"], move |_, request| {
        let mut calls = calls.lock().unwrap();
        *calls += 1;
        match *calls {
            1..=6 => file(request, large(), "a"),
            _ => file(request, &new(), "b"),
        }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    same(&setup.ready().path, &new());
}

#[test]
fn a_server_that_sends_nothing_holds_up_no_cancel() {
    let (_server, api) = shop(PLAIN, &["cdn"], |_, request| Reply {
        pause: Duration::from_secs(field(request, "range").map_or(0, |_| 25)),
        ..file(request, large(), "a")
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    setup.wait(|_, event| matches!(event, Event::Progress { done: 1.., .. }).then_some(()));
    // By then it waits for the second piece.
    thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    setup.downloads.remove("7-8").unwrap();
    while setup.downloads.add(7, 8, None).is_err() {
        assert!(started.elapsed() < Duration::from_secs(15));
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn several_connections_go_on_after_a_restart() {
    let (server, api) = shop(PLAIN, &["cdn"], |_, request| Reply {
        pause: Duration::from_millis(20),
        ..file(request, large(), "a")
    });
    let mut setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    setup.wait(|_, event| {
        matches!(
            event,
            Event::Progress {
                done: 700_000..,
                ..
            }
        )
        .then_some(())
    });
    setup.downloads.pause("7-8").unwrap();
    setup.restart();
    let before = setup.only();
    assert!(before.state == State::Paused && before.done > 0 && before.done < LARGE as u64);
    // What is there is the beginning of the file, without gaps.
    let part = fs::read(setup.dir.path().join("7-8").join("part")).unwrap();
    assert!(large().starts_with(&part) && part.len() as u64 == before.done);
    server.requests.lock().unwrap().clear();
    setup.downloads.resume("7-8").unwrap();
    same(&setup.ready().path, large());
    assert!(ranges(&server).contains(&format!("bytes={}-", before.done)));
}

const PAGE: &str = "https://mods.example/files/1";

#[test]
fn a_file_from_the_window_of_a_site_is_checked_and_kept() {
    let (_server, api) = shop(PLAIN, &[], |path, _| panic!("{path}"));
    let mut setup = Setup::new(api);
    let zip = b"PK\x03\x04 and more";
    for name in [
        "setup.exe",
        "page.html",
        "mod.zip.exe",
        "zip",
        ".zip",
        "mod.7z.001",
        "",
    ] {
        assert_eq!(
            code(setup.downloads.catch(name, PAGE, None)),
            "NO_MOD",
            "{name}"
        );
    }
    // No file on Windows can have this name.
    setup.downloads.catch("CON.zip", PAGE, None).unwrap();
    let odd = setup.only();
    let odd_path = setup.dir.path().join(&odd.id).join("part");
    assert_eq!(
        (odd.id.as_str(), odd.details.filename.as_str()),
        ("site-1", "download.zip")
    );

    let path = setup.downloads.catch("Oak (1).ZIP", PAGE, None).unwrap();
    assert_eq!(path, setup.dir.path().join("site-2").join("part"));
    // The size is that of the file on the disk, and nobody can pause it.
    fs::write(&path, zip).unwrap();
    let find = |setup: &Setup, id: &str| {
        let mut all = setup.downloads.list().into_iter();
        all.find(|load| load.id == id).unwrap()
    };
    setup.downloads.pause("site-2").unwrap();
    setup.downloads.pause_all(true);
    let started = Instant::now();
    while find(&setup, "site-2").done != 13 {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(20));
    }
    let own = find(&setup, "site-2");
    assert_eq!(
        (own.state, own.outside, own.total),
        (State::Running, true, None)
    );
    // Only a restart would find it stopped.
    assert!(own.details.error.is_none());
    // Windows says how large it will be. What it has is never less than before.
    assert!(setup.downloads.received("site-2", 5, Some(13)));
    let own = find(&setup, "site-2");
    assert_eq!((own.done, own.total), (13, Some(13)));
    assert_eq!(setup.downloads.speed().running.len(), 2);
    // It counts once that second is over.
    while setup.downloads.speed().seconds.iter().sum::<u64>() != 13 {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(20));
    }

    setup.downloads.caught(&path, true);
    let ready = setup.ready();
    assert!(!setup.downloads.received("site-2", 99, Some(99)));
    assert_eq!(fs::read(&ready.path).unwrap(), zip);
    assert!(ready.path.ends_with("site-2/Oak (1).ZIP") && !path.exists());
    assert_eq!(setup.downloads.site(&ready.path).unwrap().page, PAGE);
    // Why it could not be installed stays with it, and so does the file.
    let why = Failure::new("NO_SKYRIM_FILES", "Nothing for Skyrim.");
    setup.downloads.refused(&ready.path, &why);

    // This one ends as something else, and one stops with Atrium.
    fs::write(&odd_path, "<html>").unwrap();
    setup.downloads.caught(&odd_path, true);
    assert_eq!(find(&setup, "site-1").details.error.unwrap().code, "NO_MOD");
    setup.downloads.catch("Ash.7z", PAGE, None).unwrap();
    while setup.events.try_recv().is_ok() {}
    thread::sleep(Duration::from_millis(50));
    setup.restart();
    let state = |id| {
        let load = find(&setup, id);
        (load.state, load.outside, load.details.error.unwrap().code)
    };
    assert_eq!(state("site-1"), (State::Failed, false, "NO_MOD".into()));
    assert_eq!(
        state("site-2"),
        (State::Finished, false, "NO_SKYRIM_FILES".into())
    );
    assert_eq!(state("site-3"), (State::Failed, false, "STOPPED".into()));
    // Only its page can start it again.
    setup.downloads.resume("site-3").unwrap();
    assert_eq!(state("site-3").0, State::Failed);
    setup
        .downloads
        .imported(&setup.dir.path().join("site-2/Oak (1).ZIP"));
    assert_eq!(find(&setup, "site-2").state, State::Imported);
    assert!(!setup.files().contains(&"site-2".into()));
    setup.downloads.catch("Elm.rar", PAGE, None).unwrap();
    assert_eq!(find(&setup, "site-4").details.filename, "Elm.rar");
}

#[test]
fn a_window_that_closes_ends_its_downloads() {
    let (_server, api) = shop(PLAIN, &[], |path, _| panic!("{path}"));
    let setup = Setup::new(api);
    let path = setup.downloads.catch("Oak.zip", PAGE, None).unwrap();
    // A browser can have a name of its own for the part.
    let part = path.with_extension("crdownload");
    fs::write(&part, "PK").unwrap();
    setup.downloads.caught(&path, false);
    assert_eq!(setup.failure_now(), "STOPPED");
    assert!(!part.exists());
    setup.downloads.remove("site-1").unwrap();
    // One that the user cancels goes once the window is done with it.
    let path = setup.downloads.catch("Oak.zip", PAGE, None).unwrap();
    let id = setup.only().id;
    setup.downloads.remove(&id).unwrap();
    fs::write(&path, "PK").unwrap();
    assert_eq!(setup.only().state, State::Cancelled);
    setup.downloads.caught(&path, true);
    assert_eq!(setup.only().state, State::Cancelled);
    assert!(!setup.files().contains(&id));
}

#[test]
fn a_browser_download_of_the_right_file_keeps_its_numbers() {
    let (_server, api) = shop(PLAIN, &[], |path, _| panic!("{path}"));
    let setup = Setup::new(api);
    let expected = setup.downloads.expect(7, 8).unwrap();
    let catch = |name| setup.downloads.catch(name, PAGE, Some(&expected)).unwrap();
    let path = catch("Quiet Rivers 7 1.2 (2).zip");
    assert!(path.ends_with("7-8/part"));
    let again = setup
        .downloads
        .catch("Quiet Rivers 7 1.2.zip", PAGE, Some(&expected));
    assert_eq!(code(again), "STILL_STOPPING");
    fs::write(&path, "PK").unwrap();
    setup.downloads.caught(&path, true);
    let ready = setup.ready();
    assert_eq!((ready.details.mod_id, ready.details.file_id), (7, 8));
    assert_eq!(ready.details.name, "Quiet Rivers");
    assert_eq!(origin(&ready.path).unwrap().file_id, Some(8));
    assert!(setup.downloads.site(&ready.path).is_none());
    assert!(catch("Something else.zip").ends_with("site-1/part"));
}

#[test]
fn a_cancelled_download_leaves_only_its_entry() {
    let (_server, api) = shop(PLAIN, &["cdn"], |_, request| Reply {
        pause: Duration::from_millis(400),
        ..file(request, &contents(SIZE), "a")
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    setup.wait(|_, event| matches!(event, Event::Progress { done: 1.., .. }).then_some(()));
    setup.downloads.remove("7-8").unwrap();
    assert_eq!(setup.only().state, State::Cancelled);
    assert_eq!(code(setup.downloads.add(7, 8, None)), "STILL_STOPPING");
    setup.wait(|this, _| (this.files() == ["log.json"]).then_some(()));
    assert!(setup.only().details.at.is_some());
    // The second time takes it off the list.
    setup.downloads.remove("7-8").unwrap();
    assert!(setup.downloads.list().is_empty());
    assert_eq!(code(setup.downloads.pause("7-8")), "MISSING_DOWNLOAD");
    let log = fs::read_to_string(setup.dir.path().join("log.json")).unwrap();
    assert_eq!(log, "[]");
}

#[test]
fn a_failure_keeps_its_reason_after_a_restart() {
    let (_server, api) = shop(PLAIN, &["cdn"], |_, _| reply(500, "", ""));
    let mut setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "UNEXPECTED_ANSWER");
    setup.restart();
    assert_eq!(setup.only().state, State::Failed);
    assert_eq!(setup.failure_now(), "UNEXPECTED_ANSWER");
    setup.downloads.resume("7-8").unwrap();
    assert!(setup.only().details.error.is_none());
    let file = fs::read_to_string(setup.dir.path().join("7-8/details.json")).unwrap();
    assert!(file.contains(r#""error":null"#), "{file}");
    assert_eq!(setup.failure(), "UNEXPECTED_ANSWER");
}

#[test]
fn the_log_has_a_limit_and_names_no_other_folder() {
    let (_server, api) = nexus(|_, _| reply(500, "", ""));
    let mut setup = Setup::new(api);
    let outside = setup.dir.path().join("a/b");
    fs::create_dir_all(&outside).unwrap();
    let past = |file: u32| json!({"state": "imported", "details": {"modId": 1, "fileId": file, "at": file}});
    let mut all: Vec<_> = (1..=500).map(past).collect();
    let hostile = json!({"slug": "x/../a/b/..", "revision": 1});
    all.push(json!({"state": "imported", "details": {"collection": hostile}}));
    all.push(json!({"state": "finished", "details": {"modId": 2, "fileId": 1}}));
    let log = setup.dir.path().join("log.json");
    fs::write(&log, serde_json::to_vec(&all).unwrap()).unwrap();
    setup.restart();
    assert_eq!(setup.downloads.list().len(), 500);

    // One more, and the oldest goes.
    let folder = setup.dir.path().join("7-8");
    fs::create_dir(&folder).unwrap();
    let details = r#"{"modId":7,"fileId":8,"filename":"a.zip"}"#;
    fs::write(folder.join("details.json"), details).unwrap();
    setup.restart();
    setup.downloads.remove("7-8").unwrap();
    let ids: Vec<_> = setup.downloads.list().into_iter().map(|d| d.id).collect();
    assert_eq!((ids.len(), ids.contains(&"1-1".into())), (500, false));
    assert!(ids.contains(&"1-2".into()) && ids.contains(&"7-8".into()));

    fs::write(&log, "[{").unwrap();
    setup.restart();
    assert!(setup.downloads.list().is_empty());
    assert!(outside.is_dir());
}

#[test]
fn all_pause_and_go_on_together_and_the_speed_counts_them() {
    let (_server, api) = nexus(move |path, request| {
        let host = field(request, "host").unwrap();
        if path.ends_with("download_link.json") {
            return reply(200, "", format!(r#"[{{"URI":"http://{host}/cdn"}}]"#));
        }
        if path != "/cdn" {
            return reply(200, "", r#"{"name":"x","file_name":"x.zip"}"#);
        }
        Reply {
            pause: Duration::from_millis(200),
            ..file(request, &contents(SIZE), "a")
        }
    });
    let setup = Setup::new(api);
    // The third one waits.
    setup.downloads.set_at_once(2).unwrap();
    for id in 1..=3 {
        setup.downloads.add(7, id, None).unwrap();
    }
    setup.wait(|_, event| matches!(event, Event::Progress { done: 1.., .. }).then_some(()));
    assert_eq!(setup.downloads.speed().running.len(), 2);
    let states = |setup: &Setup| -> Vec<_> {
        let list = setup.downloads.list();
        list.iter().map(|d| d.state).collect()
    };
    setup.downloads.pause_all(true);
    assert_eq!(states(&setup), [State::Paused; 3]);
    assert!(setup.downloads.speed().running.is_empty());
    setup.downloads.pause_all(false);
    for _ in 1..=3 {
        setup.ready();
    }
    thread::sleep(Duration::from_millis(1100));
    let speed = setup.downloads.speed();
    assert_eq!(speed.seconds.len(), 300);
    // Each byte arrived once, also over the pause.
    assert_eq!(speed.seconds.iter().sum::<u64>(), 3 * SIZE as u64);
}

#[test]
fn clearing_leaves_what_is_not_over() {
    let (_server, api) = shop(PLAIN, &["cdn"], |_, request| {
        file(request, &contents(SIZE), "a")
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    setup.ready();
    let waits = setup.dir.path().join("1-2");
    fs::create_dir(&waits).unwrap();
    let details = r#"{"modId":1,"fileId":2,"filename":"a.zip"}"#;
    fs::write(waits.join("details.json"), details).unwrap();
    let (downloads, _events) = Setup::open(setup.dir.path(), &setup.api);
    assert_eq!(downloads.list().len(), 2);
    downloads.clear().unwrap();
    // Neither has been imported.
    assert_eq!(downloads.list().len(), 2);
    downloads.remove("1-2").unwrap();
    assert!(!waits.exists());
    downloads.clear().unwrap();
    let left: Vec<_> = downloads.list().into_iter().map(|one| one.id).collect();
    assert_eq!(left, ["7-8"]);
}

#[test]
fn a_dead_server_gives_way_to_the_next_one() {
    let (server, api) = shop(PLAIN, &["dead", "alive"], |path, request| match path {
        "/dead" => reply(503, "", ""),
        _ => file(request, &contents(SIZE), "a"),
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    setup.ready();
    assert_eq!(server.paths()[3..], ["/dead", "/alive"]);
}

#[cfg(windows)]
#[test]
fn a_virus_scanner_does_not_stop_a_download() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempdir().unwrap();
    crate::downloads::put(dir.path(), "a.json", &1).unwrap();
    let mut alone = fs::File::options();
    let held = alone.read(true).share_mode(0);
    let held = held.open(dir.path().join("a.json")).unwrap();
    let scan = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    crate::downloads::put(dir.path(), "a.json", &2).unwrap();
    scan.join().unwrap();
    assert_eq!(fs::read(dir.path().join("a.json")).unwrap(), b"2");
}

#[test]
fn a_download_waits_for_the_connection_to_come_back() {
    // Five times each, first the API is down and then nothing gets through in the middle of the file.
    let calls = Mutex::new([0, 0]);
    let (server, api) = nexus(move |path, request| {
        let host = field(request, "host").unwrap();
        let whole = match path {
            "7.json" => reply(200, "", r#"{"mod_id":7,"name":"Quiet Rivers"}"#),
            "7/files/8.json" => reply(200, "", PLAIN),
            "7/files/8/download_link.json" => {
                reply(200, "", format!(r#"[{{"URI":"http://{host}/cdn"}}]"#))
            }
            _ => file(request, &contents(SIZE), "a"),
        };
        let at = usize::from(path == "/cdn");
        let mut calls = calls.lock().unwrap();
        calls[at] += 1;
        let cut = match (at, calls[at]) {
            (0, 1..=5) => return reply(503, "", ""),
            (1, 2..=6) => 0,
            (1, 1) => 200_000,
            _ => whole.cut,
        };
        Reply { cut, ..whole }
    });
    let mut setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    // Meanwhile it says why nothing arrives, and still counts as running.
    assert_eq!(setup.failure(), "SERVER_DOWN");
    assert_eq!(setup.only().state, State::Running);
    let ready = setup.ready();
    assert_eq!(fs::read(&ready.path).unwrap(), contents(SIZE));
    assert!(setup.only().details.error.is_none());
    assert_eq!(
        server.paths().iter().filter(|path| *path == "/cdn").count(),
        7
    );

    // It does not wait for ever, and a pause ends it at once.
    let (_server, api) = nexus(|_, _| Reply {
        cut: 0,
        ..reply(200, "", "{}")
    });
    setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "OFFLINE");
    setup.downloads.pause("7-8").unwrap();
    assert!(setup.only().details.error.is_none());
    setup.restart();
    assert_eq!(setup.only().state, State::Paused);
    setup.downloads.resume("7-8").unwrap();
    setup.wait(|setup, _| (setup.only().state == State::Failed).then_some(()));
    assert_eq!(setup.failure_now(), "OFFLINE");
}

#[test]
fn an_address_that_ran_out_is_asked_for_again() {
    let calls = Mutex::new(0);
    let (server, api) = shop(PLAIN, &["cdn"], move |_, request| {
        let mut calls = calls.lock().unwrap();
        *calls += 1;
        let whole = file(request, &contents(SIZE), "a");
        match *calls {
            1 => Reply {
                cut: 100_000,
                ..whole
            },
            2 => reply(403, "", ""),
            _ => whole,
        }
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(fs::read(setup.ready().path).unwrap(), contents(SIZE));
    let asked = |path: &String| path.ends_with("download_link.json");
    assert_eq!(server.paths().iter().filter(|path| asked(path)).count(), 2);

    let (_server, api) = shop(PLAIN, &["cdn"], |_, _| reply(404, "", ""));
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "LINK_EXPIRED");
}

#[test]
fn wrong_contents_never_reach_the_import() {
    const LISTED: &str = r#"{"file_id":8,"name":"Patch","category_id":3,"file_name":"a.zip","size_in_bytes":600000,"md5":"00000000000000000000000000000000"}"#;
    let (_server, api) = shop(LISTED, &["cdn"], |_, request| {
        file(request, &contents(SIZE), "a")
    });
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "DAMAGED_DOWNLOAD");
    let download = setup.only();
    assert_eq!((download.state, download.done), (State::Failed, 0));
    // Other files of a page keep their own name, and take the version from the page if needed.
    assert_eq!(
        [&download.details.name, &download.details.version],
        ["Patch", "3"]
    );
    assert!(!setup.dir.path().join("7-8/a.zip").exists());

    let (_server, api) = shop(LISTED, &["cdn"], |_, _| reply(200, "", "short"));
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "DAMAGED_DOWNLOAD");

    let (server, api) = shop(PLAIN, &["cdn"], |_, _| reply(500, "", ""));
    let setup = Setup::new(api);
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "UNEXPECTED_ANSWER");
    assert_eq!(server.paths().len(), 3 + 3);
}

#[test]
fn the_checksum_covers_all_parts_of_a_download() {
    const LISTED: &str = r#"{"file_id":8,"category_id":1,"file_name":"a.zip","size_in_bytes":600000,"md5":"a167e8209ef84d5be571a3ea756464ea"}"#;
    // Where the connection ends, and whether the server sends something wrong after that.
    for (cut, wrong) in [(SIZE, false), (200_000, false), (200_000, true)] {
        let (_server, api) = shop(LISTED, &["cdn"], move |_, request| {
            let mut whole = contents(SIZE);
            whole[300_000] ^= u8::from(wrong);
            let sent = file(request, &whole, "a");
            let cut = sent.cut.min(cut);
            Reply { cut, ..sent }
        });
        let setup = Setup::new(api);
        setup.downloads.add(7, 8, None).unwrap();
        if wrong {
            assert_eq!(setup.failure(), "DAMAGED_DOWNLOAD");
            continue;
        }
        let path = setup.ready().path;
        assert_eq!(fs::read(&path).unwrap(), contents(SIZE));
        // The import gets them too, also after a restart.
        let sums = setup.downloads.sums(&path).unwrap();
        assert_eq!(sums.md5, "a167e8209ef84d5be571a3ea756464ea");
        let mut setup = setup;
        setup.restart();
        assert_eq!(setup.downloads.sums(&path), Some(sums));
        assert_eq!(setup.downloads.sums(&path.with_file_name("part")), None);
    }
    // The first part is from an earlier start, and a power cut can damage it.
    for (length, wrong) in [(1000, false), (1000, true), (SIZE, false), (SIZE, true)] {
        let (_server, api) = shop(LISTED, &["cdn"], |_, request| {
            file(request, &contents(SIZE), "a")
        });
        let mut setup = Setup::new(api);
        let folder = setup.dir.path().join("7-8");
        fs::create_dir(&folder).unwrap();
        let mut part = contents(length);
        part[500] ^= u8::from(wrong);
        fs::write(folder.join("part"), part).unwrap();
        let details = r#"{"modId":7,"fileId":8,"filename":"a.zip","name":"a","version":"1","author":"","listed":{"bytes":600000,"md5":"a167e8209ef84d5be571a3ea756464ea"},"partial":{"total":600000,"validator":"\"a\""}}"#;
        fs::write(folder.join("details.json"), details).unwrap();
        setup.restart();
        setup.downloads.resume("7-8").unwrap();
        // Then it comes once more.
        assert_eq!(fs::read(setup.ready().path).unwrap(), contents(SIZE));
    }
}

#[test]
fn hostile_names_stay_inside_their_folder() {
    for (given, used) in [
        (r"..\\..\\evil.zip", "7-8.zip"),
        ("/etc/evil.7z", "7-8.7z"),
        ("CON.zip", "7-8.zip"),
        ("details.json", "7-8.json"),
        ("PART", "7-8.bin"),
        ("", "7-8.bin"),
        ("a.zip::$DATA", "7-8.bin"),
        ("fine.zip", "fine.zip"),
    ] {
        let details = format!(r#"{{"file_id":8,"category_id":1,"file_name":"{given}"}}"#);
        let (_server, api) = shop(details.leak(), &["cdn"], |_, request| {
            file(request, b"zip", "a")
        });
        let setup = Setup::new(api);
        setup.downloads.add(7, 8, None).unwrap();
        let path = setup.ready().path;
        assert_eq!(path, setup.dir.path().join("7-8").join(used), "{given}");
    }
}

#[test]
fn a_new_link_from_the_website_revives_a_download() {
    let (_server, api) = nexus(|path, request| match path {
        "7.json" => reply(200, "", "{}"),
        "7/files/8.json" => reply(200, "", PLAIN),
        "7/files/8/download_link.json" => reply(403, "", "{}"),
        "7/files/8/download_link.json?key=old&expires=1" => reply(410, "", "{}"),
        "7/files/8/download_link.json?key=new&expires=2" => {
            let host = field(request, "host").unwrap();
            reply(200, "", format!(r#"[{{"URI":"http://{host}/cdn"}}]"#))
        }
        "/cdn" => file(request, b"zip", "a"),
        _ => panic!("{path}"),
    });
    let setup = Setup::new(api);
    let pass = |query: &str| {
        pass(&format!(
            "nxm://skyrimspecialedition/mods/7/files/8?{query}"
        ))
    };
    setup.downloads.add(7, 8, None).unwrap();
    assert_eq!(setup.failure(), "PREMIUM_NEEDED");
    setup
        .downloads
        .add(7, 8, pass("key=old&expires=1"))
        .unwrap();
    setup.wait(|this, _| (this.only().details.error?.code == "LINK_EXPIRED").then_some(()));
    setup
        .downloads
        .add(7, 8, pass("key=new&expires=2"))
        .unwrap();
    assert_eq!(fs::read(setup.ready().path).unwrap(), b"zip");
}

/// What Nexus Mods says about revision 3 of the collection "aB1", which is the newest one.
const REVISION: &str = r#"{"data":{"collectionRevision":{"revisionNumber":3,"downloadLink":"/v1/any/link?a=b","collection":{"slug":"aB1","name":" Quiet Woods "}}}}"#;

/// The JSON that a request sent.
fn sent(request: &str) -> Value {
    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[test]
fn a_link_to_a_collection_becomes_its_archive() {
    let (server, api) = nexus(|path, request| {
        let host = field(request, "host").unwrap();
        match path {
            "/v2/graphql" => reply(200, "", REVISION),
            "/v1/any/link?a=b" => reply(
                200,
                "",
                format!(r#"{{"download_links":[{{"name":"CDN","URI":"http://{host}/cdn"}}]}}"#),
            ),
            "/cdn" => file(request, &contents(SIZE), "a"),
            _ => panic!("{path}"),
        }
    });
    let mut setup = Setup::new(api);
    let open = |setup: &Setup, link: &str| match parse_link(link) {
        Ok(Link::Collection { slug, revision }) => setup.downloads.add_collection(&slug, revision),
        _ => panic!("{link}"),
    };
    let link = "nxm://skyrimspecialedition/collections/Ab1/revisions/3";
    open(&setup, link).unwrap();
    let ready = setup.ready();
    assert_eq!(fs::read(&ready.path).unwrap(), contents(SIZE));
    let of = ready.details.collection.as_ref().unwrap();
    assert_eq!((of.slug.as_str(), of.revision), ("aB1", 3));
    let Details { name, version, .. } = &ready.details;
    assert_eq!([name, version], ["Quiet Woods", "3"]);
    let folder = ready.path.parent().unwrap();
    assert_eq!(folder, setup.dir.path().join("collection-ab1-3"));
    let mut names: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["collection-ab1-3.7z", "details.json"]);

    // The key goes to the API only, and the query is one that Vortex sends as well.
    let requests = std::mem::take(&mut *server.requests.lock().unwrap());
    assert!(requests[0].starts_with("POST /v2/graphql "));
    assert_eq!(
        field(&requests[0], "content-type"),
        Some("application/json")
    );
    let body = sent(&requests[0]);
    let variables = json!({"slug": "Ab1", "viewAdultContent": true, "revision": 3});
    assert_eq!(body["variables"], variables);
    let query = body["query"].as_str().unwrap();
    assert!(query.contains("$revision: Int!) {"), "{query}");
    let with_key = |request: &&String| request.contains("secret");
    assert_eq!(requests.iter().filter(with_key).count(), 3);
    assert!(!requests.last().unwrap().contains("secret"));

    // Another link to the same revision offers the same file, also after a restart.
    setup.restart();
    open(&setup, link).unwrap();
    assert_eq!(setup.ready().path, ready.path);
    assert!(server.paths().is_empty());
    let page = "https://www.nexusmods.com/games/skyrimspecialedition/collections/ab1";
    open(&setup, page).unwrap();
    assert_eq!(setup.ready().path, ready.path);
    let requests = std::mem::take(&mut *server.requests.lock().unwrap());
    let body = sent(&requests[0]);
    let variables = json!({"slug": "ab1", "viewAdultContent": true});
    assert_eq!((requests.len(), &body["variables"]), (1, &variables));
    assert!(!body["query"].as_str().unwrap().contains("$revision"));
    setup.downloads.imported(&ready.path);
    assert_eq!(setup.files(), ["log.json"]);
}

#[test]
fn refused_collections_have_their_own_reasons_and_the_key_stays_here() {
    let elsewhere = Server::start(|_| reply(200, "", "{}"));
    let host = elsewhere.base.strip_prefix("http:").unwrap().to_owned();
    let limits = "x-rl-daily-remaining: 9\r\nx-rl-daily-reset: 2199-02-02 00:00:00 +0000\r\n\
                  x-rl-hourly-remaining: 9\r\nx-rl-hourly-reset: 2019-02-01T12:00:00+00:00\r\n";
    let (server, api) = nexus(move |path, request| {
        let link = |link: &str| {
            let slug = sent(request)["variables"]["slug"].clone();
            let found = json!({
                "revisionNumber": 3, "downloadLink": link, "collection": {"slug": slug, "name": null},
            });
            let found = json!({"data": {"collectionRevision": found}, "errors": null});
            reply(201, limits, found.to_string())
        };
        let refusal = |code: Value| {
            let error = json!({"message": "No", "path": ["x"], "extensions": {"code": code}});
            reply(
                200,
                "",
                json!({"data": null, "errors": [error]}).to_string(),
            )
        };
        if path != "/v2/graphql" {
            return match path {
                "/v1/404" => reply(404, "", "{}"),
                "/v1/403" => reply(403, "", "{}"),
                "/v1/one" => reply(
                    200,
                    "",
                    r#"{"download_link":{"URI":"https://a.example/x.7z"}}"#,
                ),
                "/v1/plain" => reply(
                    200,
                    "",
                    r#"{"download_links":[{"URI":"http://192.0.2.1/a"}]}"#,
                ),
                "/v1/none" => reply(200, "", "{}"),
                _ => panic!("{path}"),
            };
        }
        match sent(request)["variables"]["slug"].as_str().unwrap() {
            "unknown" => refusal(json!("NOT_FOUND")),
            "discarded" => refusal(json!("COLLECTION_REVISION_DISCARDED")),
            "moderated" => refusal(json!("COLLECTION_UNDER_MODERATION")),
            "changed" => refusal(json!("undefinedField")),
            "odd" => refusal(json!(["x"])),
            "nothing" => reply(200, "", r#"{"data":{"collectionRevision":null}}"#),
            "other" => reply(200, "", REVISION),
            "key" => reply(401, "", "{}"),
            "often" => reply(429, "", "{}"),
            "down" => reply(521, "", "<html>"),
            "elsewhere" => link(&format!("{host}/v1/link")),
            slug => link(&format!("/v1/{slug}")),
        }
    });
    let mirrors = |slug: &str, revision| {
        let slug = slug.to_owned();
        api.collection_mirrors(&Revision { slug, revision })
    };
    for (slug, expected) in [
        ("unknown", "NOT_FOUND"),
        ("discarded", "NOT_FOUND"),
        ("moderated", "NOT_FOUND"),
        ("nothing", "NOT_FOUND"),
        ("404", "NOT_FOUND"),
        ("403", "NOT_FOUND"),
        ("changed", "UNEXPECTED_ANSWER"),
        ("odd", "UNEXPECTED_ANSWER"),
        ("other", "UNEXPECTED_ANSWER"),
        ("down", "SERVER_DOWN"),
        ("elsewhere", "UNEXPECTED_ANSWER"),
        ("plain", "UNEXPECTED_ANSWER"),
        ("none", "UNEXPECTED_ANSWER"),
        ("key", "KEY_REFUSED"),
        ("often", "SERVER_DOWN"),
        ("one", "fine"),
    ] {
        let result = mirrors(slug, 3);
        if let Some(gone) = result.as_ref().err().filter(|e| e.code == "NOT_FOUND") {
            assert!(gone.message.contains("collection"), "{slug}");
        }
        assert_eq!(code(result), expected, "{slug}");
    }
    assert_eq!(code(mirrors("one", 4)), "UNEXPECTED_ANSWER");
    assert!(elsewhere.paths().is_empty());
    assert_eq!(api.limits().unwrap().daily_remaining, 9);

    let setup = Setup::new(api.clone());
    setup
        .downloads
        .add_collection("discarded", Some(3))
        .unwrap();
    assert_eq!(setup.failure(), "NOT_FOUND");
    assert_eq!(setup.only().state, State::Failed);
    api.reload_key();
    server.paths();
    let newest = setup.downloads.add_collection("one", None);
    assert_eq!(code(newest), "NO_KEY");
    assert!(server.paths().is_empty());
}

#[test]
fn only_as_many_downloads_run_at_once_as_the_user_wants() {
    // Which run now, how many ran at once, and how many should. One that waits for too long here
    // asks again, and still is the same.
    let running = Arc::new(Mutex::new((BTreeSet::new(), 0, 5)));
    let counter = running.clone();
    let (_server, api) = nexus(move |path, request| {
        let host = field(request, "host").unwrap();
        if let Some(file) = path.strip_suffix("/download_link.json") {
            return reply(
                200,
                "",
                format!(r#"[{{"URI":"http://{host}/cdn/{file}"}}]"#),
            );
        }
        if !path.starts_with("/cdn/") {
            return reply(200, "", r#"{"name":"x","file_name":"x.zip"}"#);
        }
        let mut now = counter.lock().unwrap();
        now.0.insert(path.to_owned());
        now.1 = now.1.max(now.0.len());
        drop(now);
        // The first one waits for company, and then a moment for one more than allowed.
        for _ in 0..500 {
            let now = counter.lock().unwrap();
            if now.1 >= now.2 {
                break;
            }
            drop(now);
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(50));
        counter.lock().unwrap().0.remove(path);
        file(request, b"zip", "a")
    });
    let mut setup = Setup::new(api);
    let all = |setup: &Setup, first: u32| {
        for id in first..first + 7 {
            setup.downloads.add(7, id, None).unwrap();
        }
        for _ in 0..7 {
            setup.ready();
        }
    };
    all(&setup, 1);
    assert_eq!(running.lock().unwrap().1, 5);

    for wrong in [0, 11] {
        assert_eq!(code(setup.downloads.set_at_once(wrong)), "INVALID_LIMIT");
    }
    setup.downloads.set_at_once(2).unwrap();
    setup.restart();
    assert_eq!(setup.downloads.at_once(), 2);
    *running.lock().unwrap() = (BTreeSet::new(), 0, 2);
    all(&setup, 11);
    assert_eq!(running.lock().unwrap().1, 2);
}

#[test]
fn damaged_details_from_an_earlier_start_are_ignored() {
    let (_server, api) = nexus(|_, _| reply(500, "", ""));
    let mut setup = Setup::new(api);
    let folder = setup.dir.path().join("7-8");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(setup.dir.path().join("something else")).unwrap();
    fs::write(folder.join("part"), "abc").unwrap();
    let details =
        r#"{"modId":7,"fileId":8,"filename":"a.zip","partial":{"total":9,"validator":null}}"#;
    let mut restore = |bytes: &[u8]| {
        fs::write(folder.join("details.json"), bytes).unwrap();
        setup.restart();
        setup.downloads.list().pop()
    };
    let found = restore(details.as_bytes()).unwrap();
    assert_eq!(
        (found.state, found.done, found.total),
        (State::Paused, 3, Some(9))
    );
    for bad in [
        r#"{"modId":7,"fileId":8,"filename":"a.zip","collection":{"slug":"a","revision":1}}"#,
        r#"{"modId":7,"fileId":9,"filename":"a.zip"}"#,
        r#"{"modId":7,"fileId":8,"filename":"../a.zip"}"#,
        r#"{"modId":7,"fileId":8,"filename":"part"}"#,
        "[]",
    ] {
        assert!(restore(bad.as_bytes()).is_none(), "{bad}");
    }
    for at in 0..details.len() {
        assert!(restore(&details.as_bytes()[..at]).is_none());
        let mut bytes = details.as_bytes().to_vec();
        bytes[at] ^= 0x15;
        restore(&bytes);
    }
}

#[test]
fn endorses_follows_and_reads_changelogs() {
    let (server, api) = nexus(|path, _| {
        match path {
        "7/endorse.json" => reply(200, "", "{\"status\":\"Endorsed\"}"),
        "8/endorse.json" => reply(403, "", "{}"),
        "7/changelogs.json" => reply(200, "", "{\"1.1\":[\"Fixed a tree\"]}"),
        "8/changelogs.json" => reply(200, "", "[]"),
        "/v1/user/tracked_mods.json" => reply(
            200,
            "",
            "[{\"mod_id\":7,\"domain_name\":\"skyrimspecialedition\"},{\"mod_id\":9,\"domain_name\":\"other\"}]",
        ),
        _ => reply(201, "", "{\"message\":\"ok\"}"),
    }
    });
    api.endorse(7, "1.0", true).unwrap();
    assert_eq!(
        api.endorse(8, "1.0", true).unwrap_err().code,
        "ENDORSEMENT_REFUSED"
    );
    assert_eq!(api.tracked().unwrap(), [7]);
    api.track(7, false).unwrap();
    let last = server.requests.lock().unwrap().last().cloned().unwrap();
    assert!(last.starts_with("DELETE /v1/user/tracked_mods.json?domain_name=skyrimspecialedition "));
    assert!(last.ends_with("{\"mod_id\":7}"));
    assert_eq!(api.changelog(7).unwrap()["1.1"], ["Fixed a tree"]);
    assert!(api.changelog(8).unwrap().is_empty());
}
