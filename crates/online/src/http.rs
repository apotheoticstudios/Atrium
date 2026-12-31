use crate::{Failure, Result, VERSION};
use std::{
    env::consts::{ARCH, OS},
    io::Read,
    sync::OnceLock,
    time::{Duration, Instant},
};
use ureq::{http::Response, Agent, Body};
use url::Url;

pub(crate) const OFFLINE: Failure = Failure::new(
    "OFFLINE",
    "The connection failed. Check the internet connection and the clock of this PC, then try again.",
);
pub(crate) const UNEXPECTED: Failure = Failure::new(
    "UNEXPECTED_ANSWER",
    "The server gave an unexpected answer. It may be down for a while, so try again later.",
);
/// It passes by itself, unlike an odd answer about one file.
pub(crate) const DOWN: Failure = Failure::new(
    "SERVER_DOWN",
    "The server is down or overloaded right now. Try again in a while.",
);
const INSECURE: Failure = Failure::new(
    "INSECURE_ADDRESS",
    "Atrium only downloads from secure https addresses. Check the address.",
);
const MAX_REDIRECTS: usize = 5;

// shortcut: only knows public certificates, use those of the system once a virus scanner or a
// company network that adds its own gets in the way
fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        Agent::config_builder()
            .user_agent(format!("Atrium/{VERSION} ({OS}; {ARCH})"))
            .http_status_as_error(false)
            // Each step is checked by `follow`, and the key must never go to another server.
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(if cfg!(test) { 1 } else { 30 })))
            .timeout_per_write(Some(Duration::from_secs(30)))
            .build()
            .new_agent()
    })
}

/// Only the test servers on this machine may do without encryption.
pub(crate) fn is_secure(url: &Url) -> bool {
    url.scheme() == "https" || (cfg!(test) && url.host_str() == Some("127.0.0.1"))
}

/// What an answer that nobody expects says about the server. 520 and up are of Cloudflare, when
/// it does not reach the server behind it.
pub(crate) fn odd(status: u16) -> Failure {
    match status {
        429 | 502..=504 | 520..=530 => DOWN,
        _ => UNEXPECTED,
    }
}

/// Sends one request, and answers with whatever comes back, redirects included. `sent` is a JSON
/// text and whether to POST it. Otherwise it is a DELETE.
// Errors can hold the whole address with the key of a download link, so none is ever logged.
pub(crate) fn send(
    url: &Url,
    headers: &[(&str, &str)],
    sent: Option<(bool, &str)>,
    until: Option<Instant>,
) -> Result<Response<Body>> {
    if !is_secure(url) {
        return Err(INSECURE);
    }
    let left = until.map(|until| until.saturating_duration_since(Instant::now()));
    let answer = match sent {
        None => {
            let request = headers
                .iter()
                .fold(agent().get(url.as_str()), |r, (name, value)| {
                    r.header(*name, *value)
                });
            request.config().timeout_global(left).build().call()
        }
        Some((post, json)) => {
            let request = match post {
                true => agent().post(url.as_str()),
                false => agent().delete(url.as_str()).force_send_body(),
            };
            let request = headers
                .iter()
                .fold(request, |r, (name, value)| r.header(*name, *value));
            let request = request.header("content-type", "application/json");
            request.config().timeout_global(left).build().send(json)
        }
    };
    answer.map_err(|error| match error {
        ureq::Error::Http(_) | ureq::Error::BadUri(_) => UNEXPECTED,
        ureq::Error::Protocol(_) | ureq::Error::LargeResponseHeader(..) => UNEXPECTED,
        _ => OFFLINE,
    })
}

/// Sends a request and follows a few redirects, as long as each one is secure.
pub(crate) fn follow(
    url: &Url,
    headers: &[(&str, &str)],
    until: Option<Instant>,
) -> Result<Response<Body>> {
    let mut url = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        let answer = send(&url, headers, None, until)?;
        if !matches!(answer.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Ok(answer);
        }
        let next = answer.headers().get("location");
        let next = next.and_then(|next| next.to_str().ok());
        url = next
            .and_then(|next| url.join(next).ok())
            .ok_or(UNEXPECTED)?;
    }
    Err(UNEXPECTED)
}

pub(crate) fn read(answer: Response<Body>, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    answer
        .into_body()
        .into_reader()
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| OFFLINE)?;
    if bytes.len() as u64 > limit {
        return Err(UNEXPECTED);
    }
    Ok(bytes)
}

/// Fetches a small file. Fails if it is larger than `limit` bytes or takes longer than `timeout`
/// in total. Works only with https, also after a redirect.
pub fn fetch(url: &str, limit: u64, timeout: Duration) -> Result<Vec<u8>> {
    let url = Url::parse(url).map_err(|_| INSECURE)?;
    let answer = follow(&url, &[], Some(Instant::now() + timeout))?;
    match answer.status().as_u16() {
        200 => read(answer, limit),
        404 | 410 => Err(Failure::new(
            "NOT_FOUND",
            "The server no longer has this file. Look for a newer version of Atrium.",
        )),
        status => Err(odd(status)),
    }
}
