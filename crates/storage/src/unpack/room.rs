//! The space that everything that is being unpacked still needs. Several archives at once must not
//! count on the same free space.
use super::threads::lock;
use crate::{deployment::free, path_key::plain_path, Failure, Result, DISK_FULL};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Mutex,
    },
};

/// What is still to come on each drive, by its letter.
/// shortcut: a drive in a folder of another one counts as that one, until somebody has that.
type Planned = Mutex<BTreeMap<char, u64>>;
static PLANNED: Planned = Mutex::new(BTreeMap::new());

/// Space for something that is about to be written. What nobody used goes back when this is dropped.
pub(crate) struct Room {
    planned: &'static Planned,
    drive: char,
    left: AtomicU64,
}
impl Room {
    /// Fails before a long copy instead of after it, if the drive lacks the space.
    pub fn new(folder: &Path, bytes: u64) -> Result<Self> {
        let path = plain_path(&folder.to_string_lossy());
        let drive = path.chars().next().unwrap_or_default();
        Self::of(&PLANNED, drive.to_ascii_uppercase(), free(folder), bytes)
    }
    fn of(planned: &'static Planned, drive: char, free: Option<u64>, bytes: u64) -> Result<Self> {
        let mut all = lock(planned);
        let others = all.entry(drive).or_default();
        let wanted = others.saturating_add(bytes);
        let lacks = free.map_or(0, |free| wanted.saturating_sub(free));
        if lacks > 0 {
            let size = lacks.div_ceil(1 << 30);
            let place = match drive.is_ascii_alphabetic() {
                true => format!("drive {drive}"),
                false => "that drive".into(),
            };
            let message = format!(
                "This needs {size} GB more on {place}. Make some space there, then try again."
            );
            return Err(Failure {
                message: message.into(),
                ..DISK_FULL
            });
        }
        // What does not fit into the number does not go back either.
        let left = AtomicU64::new(wanted - *others);
        *others = wanted;
        Ok(Self {
            planned,
            drive,
            left,
        })
    }
    /// These bytes are written, so they are not free any more.
    pub fn used(&self, bytes: u64) {
        let less = |left: u64| Some(left.saturating_sub(bytes));
        let before = self.left.fetch_update(Relaxed, Relaxed, less);
        let gone = before.unwrap_or_default().min(bytes);
        if let Some(all) = lock(self.planned).get_mut(&self.drive) {
            *all -= gone;
        }
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        self.used(u64::MAX);
    }
}

#[cfg(test)]
#[test]
fn several_archives_do_not_count_on_the_same_space() {
    static PLANNED: Planned = Mutex::new(BTreeMap::new());
    let room = |drive, free, bytes| Room::of(&PLANNED, drive, Some(free), bytes);
    let first = room('C', 100, 60).unwrap();
    let full = room('C', 100, 50).err().unwrap();
    assert_eq!(full.code, "DISK_FULL");
    assert!(full.message.contains("1 GB more on drive C."));
    let other = room('D', 100, 50).unwrap();
    let second = room('C', 100, 40).unwrap();
    // The first one wrote a part, which is not free any more.
    first.used(50);
    assert!(room('C', 50, 1).is_err());
    drop(second);
    assert!(room('C', 50, 41).is_err());
    assert!(room('C', 50, 40).is_ok());
    first.used(50);
    drop((first, other));
    // Half of a large file is written, and so half of the drive is free.
    let large = room('C', 100, 100).unwrap();
    let mut file = super::Noted {
        input: &mut std::io::repeat(7),
        room: &large,
    };
    std::io::Read::read_exact(&mut file, &mut [0; 50]).unwrap();
    assert!(room('C', 50, 1).is_err());
    assert!(room('C', 51, 1).is_ok());
    drop(large);
    let huge = Room::of(&PLANNED, 'C', None, u64::MAX).unwrap();
    let more = Room::of(&PLANNED, 'C', None, 5).unwrap();
    drop((huge, more));
    assert!(lock(&PLANNED).values().all(|left| *left == 0));
}
