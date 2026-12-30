//! Programs of Atrium that are not a part of it, such as `atrium-settings`. Atrium only looks for
//! them beside its own file.
use crate::{Failure, Result};
use std::{
    env::consts::EXE_SUFFIX,
    io::{Read, Seek},
    path::{Path, PathBuf, MAIN_SEPARATOR},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// How much of a refusal is shown.
const SAID: u64 = 2000;
/// How long a program that can end by itself has for that.
const GRACE: Duration = Duration::from_secs(10);

pub(crate) struct Helper {
    pub file: &'static str,
    /// As a failure calls it at the start of a sentence.
    pub called: &'static str,
    /// The code of its failures.
    pub code: &'static str,
}

impl Helper {
    /// Where the program is, if it is there.
    pub fn find(&self) -> Option<PathBuf> {
        let program = format!("{}{EXE_SUFFIX}", self.file);
        let program = std::env::current_exe().ok()?.with_file_name(program);
        program.is_file().then_some(program)
    }

    pub fn failed(&self, why: String) -> Failure {
        Failure {
            code: self.code,
            message: why.into(),
        }
    }

    pub fn parse<T: serde::de::DeserializeOwned>(&self, answer: &[u8]) -> Result<T> {
        let odd = |error| self.failed(format!("Its answer is odd: {error}"));
        serde_json::from_slice(answer).map_err(odd)
    }

    /// What a program says that answers soon and needs no input.
    pub fn ask(
        &self,
        command: &mut Command,
        fine: &[i32],
        data: &Path,
        patience: Duration,
    ) -> Result<Vec<u8>> {
        let start = Instant::now();
        let late = || format!("{} did not finish, so Atrium stopped it.", self.called);
        self.run(command.stdin(Stdio::null()), fine, data, || {
            match start.elapsed() > patience {
                true => Err(self.failed(late())),
                false => Ok(()),
            }
        })
    }

    /// What the program says, if it ends with one of the codes in `fine`. If it refuses, the
    /// failure has its reason. `wait` is asked all the time and stops the program with a failure.
    /// One that gets a pipe as its input ends by itself when that is closed.
    pub fn run(
        &self,
        command: &mut Command,
        fine: &[i32],
        data: &Path,
        mut wait: impl FnMut() -> Result<()>,
    ) -> Result<Vec<u8>> {
        // A pipe could fill up while nobody reads it.
        let (mut out, mut said) = (tempfile::tempfile()?, tempfile::tempfile()?);
        command.stdout(out.try_clone()?).stderr(said.try_clone()?);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
        }
        let child = command.spawn();
        let child = child.map_err(|error| self.failed(format!("{}: {error}", self.called)));
        let mut child = Running(child?);
        let status = loop {
            if let Some(status) = child.0.try_wait()? {
                break status;
            }
            wait()?;
            std::thread::sleep(Duration::from_millis(5));
        };
        let mut text = Vec::new();
        if status.code().is_some_and(|code| fine.contains(&code)) {
            out.rewind()?;
            out.read_to_end(&mut text)?;
            return Ok(text);
        }
        said.rewind()?;
        said.take(SAID).read_to_end(&mut text)?;
        let text = inside(data, String::from_utf8_lossy(&text).trim());
        Err(self.failed(match text.is_empty() {
            true => format!("{} stopped: {status}", self.called),
            false => text,
        }))
    }
}

/// Stopped when nobody waits for it any more.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let start = Instant::now();
        let mut ends = self.0.stdin.take().is_some();
        while ends && start.elapsed() < GRACE {
            ends = matches!(self.0.try_wait(), Ok(None));
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Names the files in Data without the folders above it.
pub(crate) fn inside(data: &Path, text: &str) -> String {
    let data = data.to_string_lossy();
    let data = data.trim_end_matches(MAIN_SEPARATOR);
    text.replace(&format!("{data}{MAIN_SEPARATOR}"), "")
}

/// One of the examples, which a whole `cargo test` builds too. How deep the tests are below the
/// folder with the examples depends on the version of Cargo.
#[cfg(test)]
pub(crate) fn stand_in(name: &str) -> Option<PathBuf> {
    let name = format!("examples/{name}{EXE_SUFFIX}");
    let tests = std::env::current_exe().unwrap();
    let mut places = tests.ancestors().map(|folder| folder.join(&name));
    let program = places.find(|program| program.is_file());
    assert!(program.is_some(), "Run `cargo build --examples` first");
    program
}
