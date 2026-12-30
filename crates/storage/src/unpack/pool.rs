//! What everything that is being unpacked may use together, however many archives that are.
use super::threads::{self, lock};
use crate::Result;
use std::{
    sync::{Condvar, Mutex},
    time::Duration,
};

/// 7-Zip makes pieces of 256 MB with Ultra.
const MEMORY: u64 = 1536 << 20;
/// How long it takes at most until somebody who waits hears that the user cancelled.
pub(super) const TICK: Duration = Duration::from_millis(50);

pub(super) static POOL: Pool = Pool::new(|| (free_memory(), threads::count()));
/// The archives that are unpacked at once. Whoever has a place here can wait for the other pool, but
/// never the other way round.
pub(super) static ARCHIVES: Pool = Pool::new(|| {
    /// The largest pieces of an archive need about this much.
    const EACH: u64 = 256 << 20;
    let fit = (POOL.most() / EACH).clamp(1, 5) as usize;
    (None, fit.min(threads::count()))
});

pub(super) struct Pool {
    used: Mutex<Used>,
    freed: Condvar,
    /// The free memory, if it is known, and how many threads there can be.
    machine: fn() -> (Option<u64>, usize),
}
#[derive(Default)]
struct Used {
    memory: u64,
    threads: usize,
    /// The turns of those who wait for a share. The lowest gets what is freed, before anybody who
    /// can do without.
    waiting: Vec<u64>,
    /// The turns of those who go on without another share. Nobody after them gets one before they do.
    wishes: Vec<u64>,
}
/// Memory and a thread to unpack something with. Goes back when this is dropped.
pub(super) struct Share<'a> {
    pool: &'a Pool,
    memory: u64,
    threads: usize,
}

/// Keeps what is freed for somebody who goes on meanwhile, but has too little.
pub(super) struct Wish {
    pool: &'static Pool,
    turn: u64,
}
impl Drop for Wish {
    fn drop(&mut self) {
        leave(&mut lock(&self.pool.used).wishes, self.turn);
        self.pool.freed.notify_all();
    }
}
fn leave(turns: &mut Vec<u64>, turn: u64) {
    let own = turns.iter().position(|other| *other == turn);
    own.map(|at| turns.swap_remove(at));
}

impl Pool {
    const fn new(machine: fn() -> (Option<u64>, usize)) -> Self {
        Self {
            used: Mutex::new(Used {
                memory: 0,
                threads: 0,
                waiting: Vec::new(),
                wishes: Vec::new(),
            }),
            freed: Condvar::new(),
            machine,
        }
    }
    /// How much memory all of them can have, if these bytes are used already. Leaves half of what
    /// is free to everything else on this computer.
    fn memory(&self, used: u64) -> u64 {
        let free = (self.machine)().0;
        free.map_or(MEMORY, |free| MEMORY.min(free.saturating_add(used) / 2))
    }
    /// How much memory there is at most, to plan with.
    pub fn most(&self) -> u64 {
        self.memory(lock(&self.used).memory)
    }

    fn give(&self, used: &mut Used, memory: u64) -> Option<Share<'_>> {
        // Alone, it always works, as it does without a limit.
        let alone = used.memory == 0 && used.threads == 0;
        let fits = || {
            used.threads < (self.machine)().1
                && used.memory.saturating_add(memory) <= self.memory(used.memory)
        };
        if !alone && !fits() {
            return None;
        }
        used.memory += memory;
        used.threads += 1;
        Some(Share {
            pool: self,
            memory,
            threads: 1,
        })
    }
    /// A share if there is one right now. Otherwise this leaves a wish for the next time.
    pub fn try_share(
        &'static self,
        memory: u64,
        turn: u64,
        wish: &mut Option<Wish>,
    ) -> Option<Share<'static>> {
        let mut used = lock(&self.used);
        let first = used.waiting.iter().all(|other| *other > turn)
            && used.wishes.iter().all(|other| *other >= turn);
        let share = first.then(|| self.give(&mut used, memory)).flatten();
        if share.is_none() && wish.is_none() {
            used.wishes.push(turn);
            *wish = Some(Wish { pool: self, turn });
        }
        drop(used);
        if share.is_some() {
            *wish = None;
        }
        share
    }
    /// Waits for a share. Nobody may have one while they wait, or all of them could wait forever.
    pub fn is_used(&self) -> bool {
        lock(&self.used).threads > 0
    }
    pub fn share(
        &self,
        memory: u64,
        turn: u64,
        mut go_on: impl FnMut() -> Result<()>,
    ) -> Result<Share<'_>> {
        let mut used = lock(&self.used);
        used.waiting.push(turn);
        let share = loop {
            if let Err(failure) = go_on() {
                break Err(failure);
            }
            let mut others = used.waiting.iter().chain(&used.wishes);
            if others.all(|other| *other >= turn) {
                if let Some(share) = self.give(&mut used, memory) {
                    break Ok(share);
                }
            }
            let woken = self.freed.wait_timeout(used, TICK);
            used = woken.unwrap_or_else(|error| error.into_inner()).0;
        };
        leave(&mut used.waiting, turn);
        drop(used);
        // The next one may fit as well.
        self.freed.notify_all();
        share
    }
}
impl Share<'_> {
    /// Gives back the thread and all memory but this.
    pub fn keep(&mut self, memory: u64) {
        let mut used = lock(&self.pool.used);
        used.memory -= self.memory - memory;
        used.threads -= self.threads;
        (self.memory, self.threads) = (memory, 0);
        drop(used);
        self.pool.freed.notify_all();
    }
}
impl Drop for Share<'_> {
    fn drop(&mut self) {
        self.keep(0);
    }
}

/// How much memory a program can still use before Windows moves something to the drive.
#[cfg(windows)]
fn free_memory() -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct Status {
        length: u32,
        load: u32,
        /// All and free, of the memory, with the page file, and of the addresses of this program.
        physical: [u64; 2],
        paged: [u64; 2],
        addresses: [u64; 2],
        extended: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut status = Status {
        length: size_of::<Status>() as u32,
        ..Default::default()
    };
    let known = unsafe { GlobalMemoryStatusEx(&mut status) } != 0;
    known.then(|| status.physical[1].min(status.paged[1]))
}
/// Only Windows matters here.
#[cfg(not(windows))]
fn free_memory() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unpack::CANCELLED;
    use std::{sync::mpsc::channel, thread};

    #[test]
    fn shares_fit_into_the_free_memory_and_the_threads() {
        // Half of what is free counts, and what they use is not free any more.
        static POOL: Pool = Pool::new(|| (Some(200), 3));
        let share = |bytes| POOL.try_share(bytes, 0, &mut None);
        assert_eq!(POOL.most(), 100);
        let mut first = share(70).unwrap();
        assert!(share(70).is_none(), "140 of 135");
        let second = share(60).unwrap();
        drop(second);
        first.keep(10);
        let others = [10, 10, 10].map(|bytes| share(bytes).unwrap());
        assert!(share(0).is_none(), "no thread is left");
        drop((first, others));
        let used = lock(&POOL.used);
        assert_eq!((used.memory, used.threads, used.waiting.len()), (0, 0, 0));
        drop(used);
        assert!(share(u64::MAX).is_some(), "one always works");

        assert_eq!(Pool::new(|| (None, 3)).most(), MEMORY);
        assert_eq!(Pool::new(|| (Some(u64::MAX), 3)).most(), MEMORY);
        assert!(free_memory().is_none_or(|free| free > 1 << 20));
    }

    #[test]
    fn who_waits_gets_a_share_first_and_can_give_up() {
        static POOL: Pool = Pool::new(|| (Some(200), 8));
        let first = POOL.try_share(90, 1, &mut None).unwrap();
        let stopped = POOL.share(90, 1, || Err(CANCELLED));
        assert_eq!(stopped.err().unwrap().code, "CANCELLED");
        assert!(lock(&POOL.used).waiting.is_empty());
        let (send, get) = channel();
        // The later ones came first.
        let waits = [3, 2, 1].map(|turn| {
            let send = send.clone();
            let waits = thread::spawn(move || {
                let share = POOL.share(90, turn, || Ok(()));
                send.send(turn).unwrap();
                drop(share);
            });
            while !lock(&POOL.used).waiting.contains(&turn) {
                thread::yield_now();
            }
            waits
        });
        assert!(POOL.try_share(1, 1, &mut None).is_none(), "another waits");
        assert!(POOL.try_share(1, 0, &mut None).is_some(), "but not longer");
        assert!(get.try_recv().is_err());
        drop(first);
        for waits in waits {
            waits.join().unwrap();
        }
        assert_eq!(get.try_iter().collect::<Vec<_>>(), [1, 2, 3]);
        assert!(POOL.try_share(1, 9, &mut None).is_some());
    }

    #[test]
    fn who_goes_on_without_a_share_still_gets_the_next_one_first() {
        static POOL: Pool = Pool::new(|| (None, 2));
        let (mut first, mut later) = (None, None);
        let _own = POOL.try_share(1, 1, &mut first).unwrap();
        let other = POOL.try_share(1, 2, &mut later).unwrap();
        assert!(POOL.try_share(1, 1, &mut first).is_none());
        drop(other);
        assert!(POOL.try_share(1, 2, &mut later).is_none(), "it is reserved");
        let own = POOL.try_share(1, 1, &mut first).unwrap();
        assert!(first.is_none() && later.is_some());
        drop(own);
        assert!(POOL.try_share(1, 2, &mut later).is_some());
        // Somebody who ends takes the wish with them.
        assert!(POOL.try_share(u64::MAX, 1, &mut first).is_none());
        drop(first);
        assert!(POOL.try_share(1, 2, &mut later).is_some());
        assert!(lock(&POOL.used).wishes.is_empty());
    }
}
