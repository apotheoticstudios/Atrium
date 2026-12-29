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

/// The turns of everything that threads work on right now, and the lowest one.
static AT_WORK: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static FIRST: AtomicU64 = AtomicU64::new(u64::MAX);
struct AtWork(u64);
impl AtWork {
    fn new(turn: u64) -> Self {
        Self::change(|all| all.push(turn));
        Self(turn)
    }
    fn change(change: impl FnOnce(&mut Vec<u64>)) {
        let mut all = lock(&AT_WORK);
        change(&mut all);
        FIRST.store(all.iter().min().copied().unwrap_or(u64::MAX), Relaxed);
    }
}
impl Drop for AtWork {
    fn drop(&mut self) {
        Self::change(|all| {
            let own = all.iter().position(|turn| *turn == self.0);
            own.map(|at| all.swap_remove(at));
        });
    }
}
thread_local!(static BEHIND: Cell<bool> = const { Cell::new(false) });
/// The first archive often has a single thread that can unpack it. The many threads of the others
/// only get the processor when it does not need it.
fn let_first_go(turn: u64) {
    let behind = FIRST.load(Relaxed) < turn;
    if BEHIND.replace(behind) != behind {
        #[cfg(windows)]
        windows::set_priority(if behind { windows::BELOW_NORMAL } else { 0 });
    }
}
#[cfg(windows)]
mod windows {
    pub const BELOW_NORMAL: i32 = -1;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
        #[cfg(test)]
        fn GetThreadPriority(thread: *mut std::ffi::c_void) -> i32;
    }
    pub fn set_priority(priority: i32) {
        // Without it, this is only slower.
        // SAFETY: this handle always means the thread that asks, and nobody has to close it.
        unsafe { SetThreadPriority(GetCurrentThread(), priority) };
    }
    #[cfg(test)]
    pub fn priority() -> i32 {
        // SAFETY: as above.
        unsafe { GetThreadPriority(GetCurrentThread()) }
    }
}
#[cfg(test)]
#[test]
fn threads_of_a_later_archive_step_back() {
    let _first = AtWork::new(1);
    let behind = |turn| {
        let seen = Mutex::new(None);
        let look = |shared: &Shared, _: &()| {
            shared.go_on()?;
            #[cfg(windows)]
            assert_eq!(windows::priority() < 0, BEHIND.get());
            *lock(&seen) = Some(BEHIND.get());
            Ok(())
        };
        let run = || Shared::default().each(1, &[()], look, "Looking", 0, &mut |_| true);
        in_turn(turn, run).unwrap();
        unlock(seen)
    };
    assert_eq!((behind(0), behind(5)), (Some(false), Some(true)));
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
        let_first_go(self.turn);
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
        let _at_work = AtWork::new(self.turn);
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
        if self.shared.go_on().is_err() {
            return Err(ErrorKind::Other.into());
        }
        let n = self.input.read(buf)?;
        self.shared.add(n as u64);
        Ok(n)
    }
}
