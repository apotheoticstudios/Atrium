use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
};

const SECRET: &str = "s3cret-key==";

/// Answers each request with what `reply` writes, and keeps the requests.
pub(super) struct Server {
    pub client: Client,
    pub seen: Arc<Mutex<Vec<String>>>,
}
pub(super) fn serve(reply: impl Fn(&str, &str) -> Vec<u8> + Send + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (requests, client) = (seen.clone(), Client::new(&base, false));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream: TcpStream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut text = String::new();
            while reader.read_line(&mut text).unwrap() > 2 {}
            let length = text.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                let own = name.eq_ignore_ascii_case("content-length");
                own.then(|| value.trim().parse::<usize>().unwrap())
            });
            let mut body = vec![0; length.unwrap_or(0)];
            reader.read_exact(&mut body).unwrap();
            text += &String::from_utf8(body).unwrap();
            let answer = reply(&text, &base);
            requests.lock().unwrap().push(text);
            let _ = stream.write_all(&answer);
        }
    });
    Server { client, seen }
}
fn http(status: u16, headers: &str, body: &str) -> Vec<u8> {
    let length = body.len();
    format!("HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n{body}")
        .into_bytes()
}
pub(super) fn ok(body: &str) -> Vec<u8> {
    http(200, "", body)
}
fn query() -> Query {
    Query {
        text: String::new(),
        sort: Sort::Endorsements,
        up: false,
        seed: 0,
        offset: 0,
        since: None,
        until: None,
        categories: Vec::new(),
        languages: Vec::new(),
        tags: Vec::new(),
        without_tags: Vec::new(),
        description: String::new(),
        author: String::new(),
        uploader: String::new(),
        adult: None,
        size: (None, None),
        downloads: (None, None),
        endorsements: (None, None),
        updated: false,
        without_mods: Vec::new(),
    }
}

#[test]
fn a_key_is_checked_and_only_its_account_comes_back() {
    let body = r#"{"user_id":1,"key":"s3cret-key==","name":"Sam","email":"a@b","is_premium":true}"#;
    let server = serve(move |_, _| ok(body));
    let account = server
        .client
        .account(&Key::parse(" s3cret-key==\n").unwrap());
    let account = account.unwrap();
    assert_eq!((&*account.name, account.premium), ("Sam", true));
    let seen = server.seen.lock().unwrap();
    assert!(seen[0].starts_with("GET /v1/users/validate.json HTTP"));
    let headers = seen[0].to_lowercase();
    for header in [
        "apikey: s3cret-key==",
        "application-name: atrium",
        concat!("application-version: ", env!("CARGO_PKG_VERSION")),
        concat!("user-agent: atrium/", env!("CARGO_PKG_VERSION")),
    ] {
        assert!(headers.contains(header), "{header}");
    }
    for bad in ["", "  ", "two words", "a\nb: c", "é", &"x".repeat(513)] {
        assert_eq!(Key::parse(bad).err().unwrap().code, "NEXUS_KEY");
    }
}

#[test]
fn failures_say_what_to_do_and_never_the_key() {
    for (status, code) in [
        (302, "NEXUS"),
        (401, "NEXUS_KEY"),
        (403, "NEXUS_DENIED"),
        (404, "NEXUS_GONE"),
        (429, "NEXUS_LIMIT"),
        (500, "NEXUS"),
    ] {
        // The server repeats the key, and a redirect must not take it elsewhere.
        let server = serve(move |_, base| http(status, &format!("Location: {base}/x\r\n"), SECRET));
        let key = Key::parse(SECRET).unwrap();
        let failure = server.client.account(&key).err().unwrap();
        assert_eq!(failure.code, code);
        assert!(!format!("{failure:?}").contains("s3cret"));
        assert_eq!(server.seen.lock().unwrap().len(), 1);
        // After too many requests, Atrium does not even ask.
        let again = server.client.account(&key).err().unwrap();
        assert_eq!(again.code, code);
        let asked = server.seen.lock().unwrap().len();
        assert_eq!(asked, if status == 429 { 1 } else { 2 });
    }
    let server = serve(|_, _| ok("<html>"));
    let failure = server.client.mods(&query()).err().unwrap();
    assert_eq!(failure.code, "NEXUS");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let client = Client::new(&base, false);
    let failure = client.account(&Key::parse(SECRET).unwrap()).err().unwrap();
    assert_eq!(failure.code, "OFFLINE");
    assert!(!format!("{failure:?}").contains("s3cret"));
}

#[test]
fn the_pause_after_too_many_requests_follows_the_headers() {
    // 14:50:00 on some day.
    let now = 20_000 * 86_400 + 14 * 3600 + 50 * 60;
    let at = |text| pause(None, Some(text), now);
    assert_eq!(
        pause(Some("120"), Some("2026-12-28T15:00:00+00:00"), now),
        120
    );
    assert_eq!(at("2026-12-28T15:00:00+00:00"), 600);
    assert_eq!(at("2026-12-28 15:00:00 +0000"), 600);
    assert_eq!(at("2026-12-29T00:00:00+00:00"), 9 * 3600 + 600);
    assert_eq!(at("soon"), 60);
    assert_eq!(pause(None, None, now), 60);
}

#[test]
fn a_search_asks_for_what_the_page_wants_and_sends_no_key() {
    let server = serve(|_, _| {
        ok(r#"{"data":{"mods":{"totalCount":31,"nodes":[{"modId":5,"name":null,"new":1}]}}}"#)
    });
    let mut query = query();
    query.text = " oak \"} ".into();
    query.categories = vec!["Armour".into(), "NPC".into()];
    query.without_tags = vec!["Translation".into()];
    query.size = (Some(1024), None);
    query.adult = Some(false);
    query.since = Some(99);
    query.offset = 20;
    let found = server.client.mods(&query).unwrap();
    assert_eq!((found.total_count, found.nodes[0].mod_id), (31, 5));
    let seen = server.seen.lock().unwrap();
    assert!(!seen[0].to_lowercase().contains("apikey"));
    let asked: String = seen[0].split_whitespace().collect();
    for part in [
        r#""gameId":[{"value":"1704","op":"EQUALS"}]"#,
        r#""name":[{"value":"oak\"}","op":"WILDCARD"}]"#,
        r#"{"op":"OR","categoryName":[{"value":"Armour","op":"EQUALS"},{"value":"NPC","op":"EQUALS"}]"#,
        r#""tag":[{"value":"Translation","op":"NOT_EQUALS"}]"#,
        r#""fileSize":[{"value":1024,"op":"GTE"}]"#,
        r#""adultContent":[{"value":false,"op":"EQUALS"}]"#,
        r#""createdAt":[{"value":"99","op":"GTE"}]"#,
        r#""sort":[{"endorsements":{"direction":"DESC"}}]"#,
        r#""offset":20"#,
    ] {
        assert!(asked.contains(part), "{part} in {asked}");
    }
}

#[test]
fn mods_of_the_library_are_left_out_without_asking_nexus_mods_to() {
    let server = serve(|text, _| {
        let asked: serde_json::Value =
            serde_json::from_str(&text[text.find('{').unwrap()..]).unwrap();
        let of = |name: &str| asked["variables"][name].as_u64().unwrap();
        let ids = of("offset") + 1..=(of("offset") + of("count")).min(200);
        let nodes: Vec<_> = ids.map(|id| format!(r#"{{"modId":{id}}}"#)).collect();
        let nodes = nodes.join(",");
        ok(&format!(
            r#"{{"data":{{"mods":{{"totalCount":200,"nodes":[{nodes}]}}}}}}"#
        ))
    });
    let mut query = query();
    query.without_mods = (1..=85).chain([200]).collect();
    let ids = |found: &Mods| found.nodes.iter().map(|m| m.mod_id).collect::<Vec<_>>();
    // The first page has nothing but mods of the library, so the next one comes along.
    let found = server.client.mods(&query).unwrap();
    assert_eq!(ids(&found), (86..=160).collect::<Vec<_>>());
    assert_eq!((found.total_count, found.next), (200, 160));
    query.offset = found.next;
    let found = server.client.mods(&query).unwrap();
    assert_eq!(ids(&found), (161..200).collect::<Vec<_>>());
    assert_eq!(found.next, 200);
    let seen = server.seen.lock().unwrap();
    assert!(seen.len() == 3 && !seen[0].contains("NOT_EQUALS"));
}

#[test]
fn the_counts_leave_out_adult_mods_if_the_person_does() {
    let server = serve(|_, _| ok(r#"{"data":{"mods":{"facetsData":{"tag":{"Magic":2}}}}}"#));
    assert_eq!(server.client.facets(true).unwrap().tags["Magic"], 2);
    server.client.facets(false).unwrap();
    let seen = server.seen.lock().unwrap();
    let hides = |text: &str| {
        let text: String = text.split_whitespace().collect();
        text.contains(r#""adultContent":[{"value":false,"op":"EQUALS"}]"#)
    };
    assert!(!hides(&seen[0]) && hides(&seen[1]));
}

#[test]
fn a_mod_that_is_gone_is_no_other_problem() {
    let body = r#"{"errors":[{"message":"x","extensions":{"code":"NOT_FOUND"}}],"data":null}"#;
    let server = serve(move |_, _| ok(body));
    assert_eq!(server.client.details(1).err().unwrap().code, "NEXUS_GONE");
}

#[test]
fn needs_are_only_those_for_this_game() {
    let body = r#"{"data":{"mods":{"nodes":[
        {"modId":5,"modRequirements":{"nexusRequirements":{"nodes":[
            {"modId":"7","gameId":"1704","modName":"Oak","notes":"for trees"},
            {"modId":"8","gameId":"110","modName":"Old","notes":null},
            {"modId":"0","gameId":"0","modName":"Runtime","notes":""}]}}},
        {"modId":6,"modRequirements":null}]}}}"#;
    let server = serve(move |_, _| ok(body));
    let found = server.client.needs(&[5, 6]).unwrap();
    let oak = Need {
        mod_id: None,
        nexus_mod: Some(7),
        name: "Oak".into(),
        note: "for trees".into(),
        ..Need::default()
    };
    assert_eq!(found, [(5, vec![oak]), (6, vec![])]);
}

#[test]
fn the_page_of_a_mod_tells_required_from_optional_needs() {
    let body = r#"{"data":{"mod":{"modId":1},"more":{"description":null,
        "modRequirements":{"nexusRequirements":{"nodes":[
            {"modId":"7","gameId":"1704","modName":"Oak","notes":null},
            {"modId":"8","gameId":"1704","modName":"Ash","notes":"For the patch",
             "url":"http://mods.example/ash"},
            {"modId":"9","gameId":"1704","modName":"Skin CBBE","notes":null},
            {"modId":"10","gameId":"1704","modName":"Skin BHUNP","notes":null},
            {"modId":"11","gameId":"1704","modName":"Elm","notes":"Maybe"}]}}},
        "modFiles":[]}}"#;
    let server = serve(move |_, _| ok(body));
    let needs = server.client.details(1).unwrap().needs;
    let optional: Vec<_> = needs.iter().map(|need| need.optional).collect();
    assert_eq!(optional, [false, true, false, false, false]);
    assert_eq!(
        serde_json::to_value(&needs[3]).unwrap(),
        serde_json::json!({
            "modId": "10", "gameId": "1704", "modName": "Skin BHUNP", "notes": null, "url": null,
            "optional": false, "check": false, "choice": 2, "fits": "bhunp"
        })
    );
    assert_eq!(
        (needs[2].choice, needs[2].fits),
        (Some(2), Some(Fits::Cbbe))
    );
    assert!(needs[4].check);
    assert_eq!(needs[1].url.as_deref(), Some("http://mods.example/ash"));
}

#[test]
fn nothing_goes_out_without_encryption() {
    let api = Nexus::default().client.api;
    let error = api.get("http://127.0.0.1:9/").call().unwrap_err();
    assert!(matches!(error, ureq::Error::RequireHttpsOnly(_)));
}

#[test]
fn new_files_get_a_name_like_the_older_ones() {
    let name = |uri: &str, more: &str| {
        let json = format!(r#"{{"fileId":1,"uri":"{uri}"{more}}}"#);
        // The parser of `ureq`, so that the tests need no package either.
        let file: ModFile = ureq::Body::builder().data(json).read_json().unwrap();
        file.filename(5)
    };
    let new = "c0/07/9a/c0079a41-982a-4174-8f7f-24fb785dfa1d";
    let beta = r#","name":"SkyUI 5-2/x","version":"v6.12-beta3","date":1795975595,
        "detectedFileExtension":"zip""#;
    assert_eq!(name(new, beta), "SkyUI 5_2_x-5-6-12-beta3-1795975595.zip");
    let last = r#","name":"Oak","version":"Final","detectedFileExtension":"7z""#;
    assert_eq!(name(new, last), "Oak-5-0-Final-0000000000.7z");
    assert_eq!(name(new, ""), "Mod-5-0-0000000000");
    // Without an ending, the page lets the download find out what it is.
    let unknown =
        r#","name":"Oak","version":"1.6.3","date":1787767624,"detectedFileExtension":null"#;
    assert_eq!(name(new, unknown), "Oak-5-1-6-3-1787767624");
    let old = "Oak 1.2-5-1-2-1600000000.zip";
    assert_eq!(name(old, r#","name":"Other""#), old);
    assert_eq!(
        name("Oak.zip", r#","detectedFileExtension":"rar""#),
        "Oak.rar"
    );
}

#[test]
fn names_are_safe_on_windows() {
    let name = |text: &str| safe_name(text).unwrap();
    assert_eq!(name("Oak Mod-3-1-0.ZIP"), "Oak Mod-3-1-0.zip");
    assert_eq!(name(r"..\..\C:\Windows\a.zip"), "a.zip");
    assert_eq!(name("a<b>:\"|?*\u{7}.zip"), "a_b_______.zip");
    assert_eq!(name("con.zip"), "_con.zip");
    assert_eq!(name("LPT1.x.zip"), "_LPT1.x.zip");
    assert_eq!(name("Community.zip"), "Community.zip");
    assert_eq!(name(".. .zip"), "_.zip");
    assert_eq!(name(".zip"), "_.zip");
    assert_eq!(name("Oak.RAR"), "Oak.rar");
    assert_eq!(name("Oak-3-1-0.7z"), "Oak-3-1-0.7z");
    assert_eq!(name("con.exe"), "_con.exe");
    let long = name(&format!("{}-3-1-0-1600000000.zip", "é".repeat(300)));
    assert_eq!(long.chars().count(), 154);
    assert!(long.ends_with("-3-1-0-1600000000.zip"));
    for bad in ["", "zip", "Oak.bsa", "Oak.zip/", "Oak.zip.scr", "é"] {
        assert_eq!(safe_name(bad).unwrap_err().code, "NOT_ZIP", "{bad}");
    }
}

/// Asks the real Nexus Mods whether it still has the fields that Atrium needs, without a key:
/// `cargo test -p atrium -- --ignored`
#[test]
#[ignore = "needs the internet"]
fn nexus_mods_still_answers() {
    let client = Nexus::default().client;
    let mut query = query();
    query.text = "SkyUI".into();
    query.without_tags = vec!["Translation".into()];
    query.without_mods = vec![1];
    query.author = "SkyUI".into();
    query.updated = true;
    query.size = (Some(1), Some(u32::MAX));
    query.until = Some(1_798_000_000);
    query.languages = vec!["English".into()];
    let found = client.mods(&query).unwrap();
    assert!(found.nodes.iter().any(|m| m.mod_id == 12604));
    query.sort = Sort::Random;
    assert!(client.mods(&query).unwrap().total_count > 0);
    let details = client.details(12604).unwrap();
    assert!(!details.description.is_empty());
    let main = details.files.iter().find(|f| f.primary == Some(1)).unwrap();
    let name = &main.filename;
    assert!(
        name.starts_with("SkyUI-12604-") && name.ends_with(".zip"),
        "{name}"
    );
    assert!(main.group_id.is_some() && details.own.adult_content == Some(false));
    let all = client.facets(true).unwrap();
    assert!(all.categories.len() > 40);
    let sum = |facets: &Facets| facets.categories.values().sum::<u32>();
    assert!(sum(&client.facets(false).unwrap()) < sum(&all));
    assert_eq!(client.details(99_999_999).err().unwrap().code, "NEXUS_GONE");
    // As many as Atrium asks for at once, and one that is not there.
    let ids: Vec<_> = (0..NEEDS_AT_ONCE as u32 - 2).map(|n| n + 17_230).collect();
    let needs = client.needs(&[&ids[..], &[12604, 99_999_999]].concat());
    let needs: HashMap<_, _> = needs.unwrap().into_iter().collect();
    assert!(needs[&12604]
        .iter()
        .any(|need| need.nexus_mod == Some(30379)));
    assert!(!needs.contains_key(&99_999_999));
}
