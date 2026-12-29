//! Unpacks with several threads at once. The one that asked for it only says how far they are, and
//! ends them when the user cancels.
use super::{report, Report, CANCELLED};
use crate::{Failure, Result};
use std::{
    cell::Cell,
    io::{self, ErrorKind, Read},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        mpsc::{channel, RecvTimeoutError},
        Mutex, MutexGuard, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

/// How long the user waits at most until a thread hears that they cancelled.
const TICK: Duration = Duration::from_millis(50);

/// How many threads unpack. More than these mostly wait for the drive and for each other.
pub(crate) fn count() -> usize {
    thread::available_parallelism().map_or(1, |cores| cores.get().min(8))
}

/// How many threads change one folder. A drive makes such changes one after another anyway.
pub(crate) const FOLDER: usize = 4;

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn unlock<T>(value: Mutex<T>) -> T {
    value.into_inner().unwrap_or_else(PoisonError::into_inner)
}

thread_local!(static TURN: Cell<u64> = const { Cell::new(0) });
/// What this work unpacks has to wait for everything with a lower number, which anything else has.
pub(super) fn in_turn<T>(turn: u64, work: impl FnOnce() -> T) -> T {
    let before = TURN.replace(turn);
    let done = work();
    TURN.set(before);
    done
}

/// What the threads know about each other.
pub(crate) struct Shared {
    /// See `in_turn`.
    pub turn: u64,
    done: AtomicU64,
    ended: AtomicBool,
    /// Why they end early. The first reason counts, since the others follow from it.
    failure: Mutex<Option<Failure>>,
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            turn: TURN.get(),
            done: AtomicU64::default(),
            ended: AtomicBool::default(),
            failure: Mutex::default(),
        }
    }
}
impl Shared {
    pub fn add(&self, done: u64) {
        self.done.fetch_add(done, Relaxed);
    }
    pub fn has_ended(&self) -> bool {
        self.ended.load(Relaxed)
    }
    /// For work that takes long without reading through `watch`.
    pub fn go_on(&self) -> Result<()> {
        match self.has_ended() {
            true => Err(CANCELLED),
            false => Ok(()),
        }
    }
    pub fn fail(&self, failure: Failure) {
        lock(&self.failure).get_or_insert(failure);
        self.ended.store(true, Relaxed);
    }
    /// Counts what is read through it, and fails once the threads have to end.
    pub fn watch<R: Read>(&self, input: R) -> Watched<'_, R> {
        Watched {
            input,
            shared: self,
        }
    }

    /// Does the same with each of these, on this many threads.
    pub fn each<T: Sync>(
        self,
        most: usize,
        items: &[T],
        work: impl Fn(&Self, &T) -> Result<()> + Sync,
        stage: &'static str,
        total: u64,
        f: &mut Report<'_>,
    ) -> Result<()> {
        let next = &AtomicUsize::new(0);
        let work = &work;
        let threads = (0..most.min(items.len())).map(|_| -> Work<'_> {
            Box::new(move |shared| {
                while let Some(item) = items.get(next.fetch_add(1, Relaxed)) {
                    shared.go_on()?;
                    work(shared, item)?;
                }
                Ok(())
            })
        });
        self.run(threads, stage, total, f)
    }

    /// Does all of this at once, each part on a thread of its own.
    pub fn run<'a>(
        self,
        work: impl IntoIterator<Item = Box<dyn FnOnce(&Self) -> Result<()> + Send + 'a>>,
        stage: &'static str,
        total: u64,
        f: &mut Report<'_>,
    ) -> Result<()> {
        report(f, stage, 0, total)?;
        let shared = &self;
        thread::scope(|scope| {
            let (alive, over) = channel::<()>();
            for part in work {
                let alive = alive.clone();
                scope.spawn(move || {
                    // Goes away when the thread ends, even if that is a panic.
                    let _alive = alive;
                    if let Err(failure) = part(shared) {
                        shared.fail(failure);
                    }
                });
            }
            drop(alive);
            while let Err(RecvTimeoutError::Timeout) = over.recv_timeout(TICK) {
                if !shared.has_ended() {
                    let told = report(f, stage, shared.done.load(Relaxed), total);
                    told.unwrap_or_else(|failure| shared.fail(failure));
                }
            }
        });
        match lock(&self.failure).take() {
            Some(failure) => Err(failure),
            None => report(f, stage, self.done.load(Relaxed), total),
        }
    }
}
/// Asks the same about each of these, on several threads. The answers are in the order of `items`.
pub(crate) fn look<T: Sync, A: Send + Sync>(
    items: &[T],
    work: impl Fn(&T) -> Result<A> + Sync,
    stage: &'static str,
    f: &mut Report<'_>,
) -> Result<Vec<A>> {
    let answers: Vec<_> = items.iter().map(|_| OnceLock::new()).collect();
    let all: Vec<_> = items.iter().zip(&answers).collect();
    let work = |shared: &Shared, (item, answer): &(&T, &OnceLock<A>)| {
        let _ = answer.set(work(item)?);
        shared.add(1);
        Ok(())
    };
    Shared::default().each(count(), &all, work, stage, items.len() as u64, f)?;
    Ok(answers
        .into_iter()
        .filter_map(OnceLock::into_inner)
        .collect())
}

/// A part of the work for `Shared::run`.
pub(crate) type Work<'a> = Box<dyn FnOnce(&Shared) -> Result<()> + Send + 'a>;

pub(crate) struct Watched<'a, R> {
    input: R,
    shared: &'a Shared,
}
impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.shared.has_ended() {
            return Err(ErrorKind::Other.into());
        }
        let n = self.input.read(buf)?;
        self.shared.add(n as u64);
        Ok(n)
    }
}
