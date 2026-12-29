//! The checksums of an archive. A download computes them while it arrives, so that the import does
//! not have to read all of it for that.
use crate::unpack::{hex, Known};
use md5::Md5;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::Metadata,
    time::{Duration, SystemTime},
};

/// The size of a file and when it was changed.
pub(crate) type Seen = (u64, SystemTime);
/// Nothing if the file is so new that another change could get the same time. The clock for files
/// on Windows makes steps of 16 ms.
pub(crate) fn seen(info: &Metadata) -> Option<Seen> {
    let changed = info.modified().ok()?;
    let age = changed.elapsed().ok()?;
    (age > Duration::from_millis(100)).then_some((info.len(), changed))
}

/// Only counts for a file that still has the same size and time.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Sums {
    pub(crate) sha256: String,
    pub md5: String,
    pub(crate) seen: Seen,
}
impl Sums {
    pub(crate) fn known(&self) -> Known<'_> {
        (&self.sha256, self.seen)
    }
    pub(crate) fn fit(&self, info: &Metadata) -> bool {
        info.modified()
            .is_ok_and(|changed| self.seen == (info.len(), changed))
    }
}

/// Counts along while something else reads or writes the file.
#[derive(Default)]
pub struct Sum {
    sha256: Sha256,
    md5: Md5,
    bytes: u64,
}
impl Sum {
    /// Takes the bytes at this place in the file. Skips them if it does not have all before them.
    pub fn add(&mut self, at: u64, bytes: &[u8]) {
        if at == 0 {
            *self = Self::default();
        }
        if at == self.bytes {
            self.sha256.update(bytes);
            self.md5.update(bytes);
            self.bytes += bytes.len() as u64;
        }
    }
    /// Nothing if it did not get the whole file.
    pub fn finish(self, file: &Metadata) -> Option<Sums> {
        (self.bytes == file.len()).then_some(Sums {
            sha256: hex(self.sha256),
            md5: hex(self.md5),
            seen: (self.bytes, file.modified().ok()?),
        })
    }
}
