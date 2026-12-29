//! macOS and Linux, for development and tests only. Nothing here tells what a program starts in
//! turn, so the real program is only found by its path, and without its exit code.
use super::{Failure, Process, Source, Start};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Group {
    /// The numbers of processes of the real program that ran before.
    before: Vec<u32>,
}

pub enum Handle {
    Own(Child),
    /// macOS opens an app itself and does not tell how it ended.
    App(Child),
    Found(u32, PathBuf),
}

pub fn start(start: &Start) -> Result<(Group, Process, Handle), Failure> {
    let before = start.real.as_deref().map(named).unwrap_or_default();
    let app = start.program.extension().is_some_and(|end| end == "app");
    let mut command = if app {
        let mut open = Command::new("/usr/bin/open");
        open.arg("-W").arg(&start.program).arg("--args");
        open
    } else {
        Command::new(&start.program)
    };
    let child = command
        .args(split(&start.arguments))
        .envs(start.environment.iter().map(|(name, value)| (name, value)))
        .current_dir(&start.folder)
        .spawn()
        .map_err(|err| Failure {
            os: err.raw_os_error(),
            ..Failure::new(
                "The system did not start this program. Check that it is made for this computer.",
            )
        })?;
    let process = process(child.id(), start.program.clone(), Source::Run);
    let handle = if app { Handle::App } else { Handle::Own };
    Ok((Group { before }, process, handle(child)))
}

fn process(pid: u32, path: PathBuf, source: Source) -> Process {
    Process {
        pid,
        path,
        started: SystemTime::now(),
        ended: None,
        code: None,
        real: false,
        source,
    }
}

impl Group {
    pub fn sees_all(&self) -> bool {
        false
    }
    pub fn news(&mut self, wait: Duration) -> Vec<u32> {
        std::thread::sleep(wait);
        Vec::new()
    }
    pub fn open(&self, pid: u32) -> Option<(Process, Handle)> {
        let (_, path) = list(Some(pid)).pop()?;
        let handle = Handle::Found(pid, path.clone());
        (!self.before.contains(&pid)).then(|| (process(pid, path, Source::Found), handle))
    }
}

impl Handle {
    /// When and how the process ended.
    pub fn ended(&mut self) -> Option<(SystemTime, Option<u32>)> {
        let code = match self {
            Self::Own(child) => child.try_wait().ok()??.code(),
            Self::App(child) => {
                child.try_wait().ok()??;
                None
            }
            Self::Found(pid, path) => {
                if list(Some(*pid)).pop().is_some_and(|(_, now)| now == *path) {
                    return None;
                }
                None
            }
        };
        Some((SystemTime::now(), code.map(|code| code as u32)))
    }
    pub fn hung(&mut self) -> bool {
        false
    }
}

pub fn since(program: &Path) -> Option<SystemTime> {
    let ages = named(program).into_iter().map(|pid| {
        let mut command = Command::new("/bin/ps");
        let output = command
            .args(["-o", "etime=", "-p", &pid.to_string()])
            .output();
        // Such as "2-03:04:05", or only "04:05".
        let text = String::from_utf8_lossy(&output.ok()?.stdout)
            .trim()
            .to_owned();
        let parts = text.split([':', '-']).rev().zip([1, 60, 3600, 86400]);
        let seconds = parts.map(|(part, unit)| Some(part.parse::<u64>().ok()? * unit));
        SystemTime::now().checked_sub(Duration::from_secs(seconds.sum::<Option<u64>>()?))
    });
    ages.map(|started| started.unwrap_or(UNIX_EPOCH)).min()
}

/// The numbers of all processes of a program. Those of an app run from inside its folder.
pub fn named(program: &Path) -> Vec<u32> {
    let Ok(program) = program.canonicalize() else {
        return Vec::new();
    };
    // macOS spells accents in more than one way, so only resolved paths compare.
    let inside = |path: &Path| {
        path.canonicalize()
            .is_ok_and(|path| path.starts_with(&program))
    };
    let all = list(None).into_iter();
    all.filter(|(_, path)| inside(path))
        .map(|(pid, _)| pid)
        .collect()
}

/// The number and file of one process, or of all.
fn list(pid: Option<u32>) -> Vec<(u32, PathBuf)> {
    if cfg!(target_os = "linux") {
        let all = fs::read_dir("/proc").into_iter().flatten().flatten();
        let all = all.filter_map(|entry| {
            let number = entry.file_name().to_str()?.parse().ok()?;
            Some((number, entry.path().join("exe").read_link().ok()?))
        });
        return all
            .filter(|(number, _)| pid.is_none_or(|pid| pid == *number))
            .collect();
    }
    let mut command = Command::new("/bin/ps");
    // In any other language, ps writes accents as something else.
    command.env("LC_ALL", "en_US.UTF-8");
    command.args(["-ww", "-o", "pid=,comm="]);
    match pid {
        Some(pid) => command.args(["-p", &pid.to_string()]),
        None => command.arg("-ax"),
    };
    let text = command
        .output()
        .map(|output| output.stdout)
        .unwrap_or_default();
    let line = |line: &str| {
        let (pid, path) = line.trim_start().split_once(' ')?;
        Some((pid.parse().ok()?, path.trim_start().into()))
    };
    String::from_utf8_lossy(&text)
        .lines()
        .filter_map(line)
        .collect()
}

/// Windows gives each program the whole text. Here it has to be split first: at each space outside
/// quotation marks.
fn split(text: &str) -> Vec<String> {
    let (mut all, mut word, mut quoted) = (Vec::new(), None::<String>, false);
    for letter in text.chars() {
        match letter {
            ' ' if !quoted => all.extend(word.take()),
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            _ => word.get_or_insert_default().push(letter),
        }
    }
    all.extend(word);
    all
}
