//! One file over several connections, as Vortex does it. A server often gives each of them only so
//! much, however fast the line is. The pieces come out in their order, so nobody else has to know.
use crate::{
    downloads::{content_range, stopped, TICK},
    http::{self, OFFLINE, UNEXPECTED},
    Failure, Result,
};
use std::{
    collections::VecDeque,
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
    },
    thread,
};
use ureq::{http::Response, Body, BodyReader};
use url::Url;

const CONNECTIONS: usize = 4;
const PIECE: u64 = if cfg!(test) { 200_000 } else { 4 << 20 };
/// How many pieces are in memory at most.
const AHEAD: usize = 6;
/// Less than this is not worth it.
pub(crate) const LEAST: u64 = PIECE * CONNECTIONS as u64;

/// What is missing of a file.
pub(crate) struct Rest {
    pub server: Url,
    /// The server only sends a piece if it still has the same file.
    pub validator: String,
    pub from: u64,
    pub total: u64,
}
#[derive(Default)]
struct State {
    /// The first one is read now. Each has what arrived of it.
    pieces: VecDeque<Vec<u8>>,
    /// How many came before those.
    past: u64,
    /// How much was read of the first one.
    read: usize,
    /// The first piece that did not arrive, and why.
    failed: Option<(u64, Failure)>,
    over: bool,
}
pub(crate) struct Shared {
    rest: Rest,
    state: Mutex<State>,
    changed: Condvar,
}
pub(crate) struct Pieces(Arc<Shared>);
/// What a download comes from.
pub(crate) enum Source {
    One(BodyReader<'static>),
    Several(Pieces),
}
impl Source {
    /// `answer` begins with what is missing. With a `rest`, it only brings the first piece of it.
    pub fn new(answer: Response<Body>, rest: Option<Rest>) -> Self {
        match rest {
            Some(rest) => Self::Several(Pieces::new(rest, answer)),
            None => Self::One(answer.into_body().into_reader()),
        }
    }
    /// As for any reader, nothing is the end.
    pub fn read(&mut self, buffer: &mut [u8], stop: &AtomicBool) -> Result<usize> {
        match self {
            Self::One(body) => body.read(buffer).map_err(|_| OFFLINE),
            Self::Several(pieces) => pieces.read(buffer, stop),
        }
    }
    /// How much is here that nobody has read yet.
    pub fn ahead(&self) -> u64 {
        match self {
            Self::One(_) => 0,
            Self::Several(pieces) => pieces.ahead(),
        }
    }
}

impl Rest {
    /// Where a piece begins and ends.
    fn place(&self, number: u64) -> (u64, u64) {
        let start = (self.from + number * PIECE).min(self.total);
        (start, (start + PIECE).min(self.total))
    }
    fn ask(&self, start: u64, end: u64) -> Result<Response<Body>> {
        let range = format!("bytes={start}-{}", end - 1);
        let headers = [("range", &*range), ("if-range", &*self.validator)];
        let answer = http::follow(&self.server, &headers, None)?;
        let sent = answer.headers().get("content-range");
        let sent = sent.and_then(|sent| content_range(sent.to_str().ok()?));
        match answer.status().as_u16() {
            206 if sent == Some((start, self.total)) => Ok(answer),
            // Whatever it is, one connection alone finds out.
            _ => Err(UNEXPECTED),
        }
    }
}
impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        let state = self.changed.wait(state);
        state.unwrap_or_else(PoisonError::into_inner)
    }
    /// The number of the next piece that nobody has, once there is room for it.
    fn next(&self) -> Option<u64> {
        let mut state = self.state();
        loop {
            let number = state.past + state.pieces.len() as u64;
            let (start, end) = self.rest.place(number);
            if state.over || state.failed.is_some() || start == end {
                return None;
            }
            if state.pieces.len() < AHEAD {
                let piece = Vec::with_capacity((end - start) as usize);
                state.pieces.push_back(piece);
                return Some(number);
            }
            state = self.wait(state);
        }
    }
    fn work(&self, mut first: Option<(u64, Response<Body>)>) {
        while let Some((number, answer)) = match first.take() {
            Some((number, answer)) => Some((number, Some(answer))),
            None => self.next().map(|number| (number, None)),
        } {
            let mut result = self.fetch(number, answer);
            if result.as_ref().is_err_and(|f| f.code == OFFLINE.code) {
                // It can be this connection alone.
                result = self.fetch(number, None);
            }
            if let Err(failure) = result {
                let mut state = self.state();
                if !matches!(state.failed, Some((first, _)) if first < number) {
                    state.failed = Some((number, failure));
                }
                self.changed.notify_all();
                return;
            }
        }
    }
    /// Fetches what is missing of a piece. An `answer` goes on behind it.
    fn fetch(&self, number: u64, answer: Option<Response<Body>>) -> Result<()> {
        let at = |state: &State| (number - state.past) as usize;
        let (start, end) = self.rest.place(number);
        let mut start = {
            let state = self.state();
            if state.over {
                return Ok(());
            }
            start + state.pieces[at(&state)].len() as u64
        };
        let ends = answer.is_none();
        let answer = match answer {
            Some(answer) => answer,
            None => self.rest.ask(start, end)?,
        };
        let mut body = answer.into_body().into_reader();
        let mut buffer = vec![0; 64 * 1024];
        while start < end {
            let most = (end - start).min(buffer.len() as u64) as usize;
            let n = match body.read(&mut buffer[..most]) {
                Ok(0) | Err(_) => return Err(OFFLINE),
                Ok(n) => n,
            };
            let mut state = self.state();
            if state.over {
                return Ok(());
            }
            let at = at(&state);
            state.pieces[at].extend_from_slice(&buffer[..n]);
            start += n as u64;
            self.changed.notify_all();
        }
        if ends {
            // Only then can the next piece have this connection.
            let _ = body.read(&mut buffer);
        }
        Ok(())
    }
}
impl Pieces {
    fn new(rest: Rest, answer: Response<Body>) -> Self {
        let shared = Arc::new(Shared {
            rest,
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        // Before anybody else can take the first piece.
        let mut first = shared.next().map(|number| (number, answer));
        let pieces = Self(shared.clone());
        for _ in 0..CONNECTIONS {
            let (shared, first) = (shared.clone(), first.take());
            thread::spawn(move || shared.work(first));
        }
        pieces
    }
    fn read(&self, buffer: &mut [u8], stop: &AtomicBool) -> Result<usize> {
        let mut state = self.0.state();
        loop {
            // A server that sends nothing must not hold up a pause.
            if stop.load(Ordering::Relaxed) {
                return Err(stopped());
            }
            let (start, end) = self.0.rest.place(state.past);
            let read = state.read;
            let here = state.pieces.front().map_or(&[][..], |piece| &piece[read..]);
            if !here.is_empty() {
                let n = here.len().min(buffer.len());
                buffer[..n].copy_from_slice(&here[..n]);
                state.read += n;
                if state.read as u64 == end - start {
                    state.pieces.pop_front();
                    (state.past, state.read) = (state.past + 1, 0);
                    self.0.changed.notify_all();
                }
                return Ok(n);
            }
            if start == end {
                return Ok(0);
            }
            match &state.failed {
                Some((number, failure)) if *number == state.past => return Err(failure.clone()),
                _ => (),
            }
            let waited = self.0.changed.wait_timeout(state, TICK);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
    fn ahead(&self) -> u64 {
        let state = self.0.state();
        let here: usize = state.pieces.iter().map(Vec::len).sum();
        (here - state.read) as u64
    }
}
impl Drop for Pieces {
    fn drop(&mut self) {
        self.0.state().over = true;
        self.0.changed.notify_all();
    }
}
