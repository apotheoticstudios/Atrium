//! Windows: a job object holds a program and everything that it starts, and reports each start.
use super::{lower, same, Failure, Process, Source, Start, GONE, NO_FOLDER};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io,
    mem::size_of,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{from_mut, from_ref, null, null_mut},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_ACCESS_DISABLED_BY_POLICY, ERROR_BAD_EXE_FORMAT,
            ERROR_CANCELLED, ERROR_DIRECTORY, ERROR_ELEVATION_REQUIRED,
            ERROR_EXE_MACHINE_TYPE_MISMATCH, ERROR_FILENAME_EXCED_RANGE, ERROR_FILE_NOT_FOUND,
            ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, ERROR_SYSTEM_INTEGRITY_POLICY_VIOLATION,
            ERROR_VIRUS_DELETED, ERROR_VIRUS_INFECTED, FILETIME, HANDLE, HWND,
            INVALID_HANDLE_VALUE, LPARAM, MAX_PATH, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        Storage::FileSystem::GetShortPathNameW,
        System::{
            Com::{
                CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
                JobObjectAssociateCompletionPortInformation, JobObjectBasicProcessIdList,
                JobObjectExtendedLimitInformation, QueryInformationJobObject,
                SetInformationJobObject, JOBOBJECTINFOCLASS, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
            },
            SystemServices::JOB_OBJECT_MSG_NEW_PROCESS,
            Threading::{
                CreateProcessW, GetExitCodeProcess, GetProcessId, GetProcessTimes, OpenProcess,
                QueryFullProcessImageNameW, ResumeThread, WaitForSingleObject,
                CREATE_DEFAULT_ERROR_MODE, CREATE_NEW_CONSOLE, CREATE_SUSPENDED,
                CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, STARTUPINFOW,
            },
            IO::{CreateIoCompletionPort, GetQueuedCompletionStatus},
        },
        UI::{
            Shell::{
                ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
                SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible,
                SW_SHOWNORMAL,
            },
        },
    },
};

/// No path in Windows is longer.
const LONGEST: usize = 32768;

/// The job of a run, unless Windows gave none.
#[derive(Default)]
pub struct Group(Option<Job>);

struct Job {
    job: OwnedHandle,
    port: OwnedHandle,
}

/// An open process. For as long as this exists, Windows keeps its number and its exit code.
pub struct Handle {
    process: OwnedHandle,
    windows: Windows,
}

struct Windows {
    pid: u32,
    /// All windows that were on the screen. While one does not respond, Windows hides it behind a
    /// picture of it that belongs to another process.
    seen: Vec<isize>,
}

pub fn start(start: &Start) -> Result<(Group, Process, Handle), Failure> {
    let program = long(&start.program);
    let mut line = OsString::from("\"");
    line.push(&start.program);
    line.push("\"");
    if !start.arguments.is_empty() {
        line.push(" ");
        line.push(&start.arguments);
    }
    let mut line = wide(&line);
    let environment = environment(&start.environment);
    let folder = short(&start.folder);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    // A console tool gets a console of its own, as it would from Explorer.
    let flags = CREATE_SUSPENDED
        | CREATE_UNICODE_ENVIRONMENT
        | CREATE_NEW_CONSOLE
        | CREATE_DEFAULT_ERROR_MODE;
    let mut made = PROCESS_INFORMATION::default();
    // SAFETY: all texts end in NUL, the environment in two, and everything outlives the call.
    let done = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            flags,
            environment.as_ptr().cast(),
            folder.as_ptr(),
            &startup,
            &mut made,
        )
    };
    if done == 0 {
        let err = io::Error::last_os_error();
        if number(&err) == ERROR_ELEVATION_REQUIRED {
            return elevated(start, &folder);
        }
        return Err(failure(&err));
    }
    // SAFETY: Windows has just made both handles for this function alone.
    let [process, thread] =
        [made.hProcess, made.hThread].map(|raw| unsafe { OwnedHandle::from_raw_handle(raw) });
    // The job takes the program before it can start anything.
    // SAFETY: all handles are open.
    let job = Job::new().filter(|job| unsafe {
        AssignProcessToJobObject(job.job.as_raw_handle(), process.as_raw_handle()) != 0
    });
    // With or without a job, the program has to run.
    // SAFETY: the handle is open.
    unsafe { ResumeThread(thread.as_raw_handle()) };
    let (process, handle) = met(
        made.dwProcessId,
        start.program.clone(),
        process,
        Source::Run,
    );
    Ok((Group(job), process, handle))
}

/// Lets Windows ask the user for administrator rights and start the program. It then has the usual
/// environment and is in no job.
fn elevated(start: &Start, folder: &[u16]) -> Result<(Group, Process, Handle), Failure> {
    let (verb, program) = (wide("runas"), wide(&start.program));
    let arguments = wide(&start.arguments);
    let window = start.window.unwrap_or_default();
    let ask = || {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // Atrium shows errors itself. The question about the rights appears all the same.
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: window as HWND,
            lpVerb: verb.as_ptr(),
            lpFile: program.as_ptr(),
            lpParameters: arguments.as_ptr(),
            lpDirectory: folder.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        // SAFETY: all texts end in NUL and outlive the call, and COM is closed as often as opened.
        unsafe {
            let com = CoInitializeEx(
                null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let done = ShellExecuteExW(&mut info);
            let err = io::Error::last_os_error();
            if com >= 0 {
                CoUninitialize();
            }
            if done == 0 {
                return Err(failure(&err));
            }
        }
        own(info.hProcess).ok_or(Failure::new(
            "Windows started this program, but Atrium cannot follow it. Wait until it has ended before you go on.",
        ))
    };
    // The question needs COM, and other code may have set up the current thread in another way.
    let process = std::thread::scope(|scope| scope.spawn(ask).join().unwrap())?;
    // SAFETY: the handle is open.
    let pid = unsafe { GetProcessId(process.as_raw_handle()) };
    let (process, handle) = met(pid, start.program.clone(), process, Source::Administrator);
    Ok((Group(None), process, handle))
}

fn met(pid: u32, path: PathBuf, process: OwnedHandle, source: Source) -> (Process, Handle) {
    let info = Process {
        pid,
        path,
        started: times(&process).0,
        ended: None,
        code: None,
        real: false,
        source,
    };
    let windows = Windows {
        pid,
        seen: Vec::new(),
    };
    (info, Handle { process, windows })
}

impl Job {
    /// It has no limit that could end a program, so all go on when Atrium closes the job.
    fn new() -> Option<Self> {
        // SAFETY: takes no pointers that have to be valid.
        let job = own(unsafe { CreateJobObjectW(null(), null()) })?;
        // SAFETY: as above.
        let port = own(unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1) })?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // A program that starts another one outside of its job fails where that is forbidden.
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        let news = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: null_mut(),
            CompletionPort: port.as_raw_handle(),
        };
        // SAFETY: each class goes with the structure that it takes.
        let ready = unsafe {
            set(&job, JobObjectExtendedLimitInformation, &limits)
                && set(&job, JobObjectAssociateCompletionPortInformation, &news)
        };
        ready.then_some(Self { job, port })
    }
}

/// # Safety
/// `class` has to be the one that takes a `T`.
unsafe fn set<T>(job: &OwnedHandle, class: JOBOBJECTINFOCLASS, info: &T) -> bool {
    let size = size_of::<T>() as u32;
    SetInformationJobObject(job.as_raw_handle(), class, from_ref(info).cast(), size) != 0
}

impl Group {
    /// Whether every process that the program starts shows up in the news.
    pub fn sees_all(&self) -> bool {
        self.0.is_some()
    }

    /// The numbers of the processes in the job, as soon as there is a new one, or after `wait`.
    pub fn news(&mut self, wait: Duration) -> Vec<u32> {
        let Some(Job { job, port }) = &self.0 else {
            std::thread::sleep(wait);
            return Vec::new();
        };
        let mut pids = Vec::new();
        let mut wait = wait.as_millis() as u32;
        loop {
            let (mut message, mut key, mut about) = (0, 0, null_mut());
            let port = port.as_raw_handle();
            // SAFETY: the port is open, and the rest outlives the call.
            let got = unsafe {
                GetQueuedCompletionStatus(port, &mut message, &mut key, &mut about, wait)
            };
            if got == 0 {
                break;
            }
            if message == JOB_OBJECT_MSG_NEW_PROCESS {
                // For this message, Windows passes the number of the process as the pointer.
                pids.push(about as usize as u32);
            }
            wait = 0;
        }
        // Messages can get lost, so the list of the job counts as well.
        let mut list = Members::default();
        // SAFETY: the job is open, and the size is that of `list`. If there are more processes than
        // fit in, Windows reports an error and still fills it.
        unsafe {
            let size = size_of::<Members>() as u32;
            let info = from_mut(&mut list).cast();
            QueryInformationJobObject(
                job.as_raw_handle(),
                JobObjectBasicProcessIdList,
                info,
                size,
                null_mut(),
            );
        }
        let listed = list.pids.iter().take(list.listed as usize);
        pids.extend(listed.map(|pid| *pid as u32));
        pids
    }

    pub fn open(&self, pid: u32) -> Option<(Process, Handle)> {
        let (path, process) = look(pid).ok()?;
        let ours = self.0.as_ref().is_some_and(|Job { job, .. }| {
            let mut ours = 0;
            // SAFETY: both handles are open, and `ours` outlives the call.
            let known =
                unsafe { IsProcessInJob(process.as_raw_handle(), job.as_raw_handle(), &mut ours) };
            known != 0 && ours != 0
        });
        let source = if ours { Source::Run } else { Source::Found };
        Some(met(pid, path, process, source))
    }
}

/// JOBOBJECT_BASIC_PROCESS_ID_LIST with room for more than one process.
#[repr(C)]
struct Members {
    all: u32,
    listed: u32,
    pids: [usize; 1024],
}
impl Default for Members {
    fn default() -> Self {
        Self {
            all: 0,
            listed: 0,
            pids: [0; 1024],
        }
    }
}

impl Handle {
    /// When and how the process ended.
    pub fn ended(&mut self) -> Option<(SystemTime, Option<u32>)> {
        ended(&self.process)
    }

    /// Whether a window of the process does not respond.
    pub fn hung(&mut self) -> bool {
        let Windows { pid, seen } = &mut self.windows;
        seen.retain(|window| owner(*window as HWND) == *pid);
        // SAFETY: `note` gets the `Windows` that it expects, and they outlive the call.
        unsafe { EnumWindows(Some(note), from_mut(&mut self.windows) as LPARAM) };
        // SAFETY: takes no pointers. A window that is gone counts as one that responds.
        let hung = |window: &isize| unsafe { IsHungAppWindow(*window as HWND) } != 0;
        self.windows.seen.iter().any(hung)
    }
}

/// Remembers a window of the process that is on the screen.
///
/// # Safety
/// `windows` has to be the address of a `Windows`.
unsafe extern "system" fn note(window: HWND, windows: LPARAM) -> BOOL {
    let Windows { pid, seen } = &mut *(windows as *mut Windows);
    let known = seen.contains(&(window as isize));
    if owner(window) == *pid && IsWindowVisible(window) != 0 && !known {
        seen.push(window as isize);
    }
    1
}

/// The number of the process that a window belongs to.
fn owner(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` outlives the call. It stays 0 if the window is gone.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

pub fn since(program: &Path) -> Option<SystemTime> {
    let all = named(program)
        .into_iter()
        .filter_map(|pid| match look(pid) {
            Ok((path, process)) => {
                let is_it = ended(&process).is_none() && same(program, &path);
                is_it.then(|| times(&process).0)
            }
            // Windows does not say which program this is, so it may well be the one.
            Err(err) => (number(&err) == ERROR_ACCESS_DENIED).then_some(UNIX_EPOCH),
        });
    all.min()
}

/// The numbers of all processes whose file has the same name. Asking each process on the PC for
/// its full path would take much longer.
pub fn named(program: &Path) -> Vec<u32> {
    let name = program.file_name().map(lower);
    // SAFETY: takes no pointers.
    let Some(all) = own(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is open, and `entry` says how large it is.
    let mut more = unsafe { Process32FirstW(all.as_raw_handle(), &mut entry) };
    while more != 0 {
        let end = entry.szExeFile.iter().position(|unit| *unit == 0);
        let file = OsString::from_wide(&entry.szExeFile[..end.unwrap_or(entry.szExeFile.len())]);
        if Some(lower(&file)) == name {
            pids.push(entry.th32ProcessID);
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(all.as_raw_handle(), &mut entry) };
    }
    pids
}

/// Opens a process and asks for its file.
fn look(pid: u32) -> io::Result<(PathBuf, OwnedHandle)> {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: takes no pointers.
    let process =
        own(unsafe { OpenProcess(rights, 0, pid) }).ok_or_else(io::Error::last_os_error)?;
    let mut path = vec![0; LONGEST];
    let mut length = LONGEST as u32;
    let raw = process.as_raw_handle();
    // SAFETY: `length` is the size of `path`, and then the length of the text in it.
    if unsafe {
        QueryFullProcessImageNameW(raw, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length)
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((
        OsString::from_wide(&path[..length as usize]).into(),
        process,
    ))
}

fn ended(process: &OwnedHandle) -> Option<(SystemTime, Option<u32>)> {
    let raw = process.as_raw_handle();
    // An exit code of 259 also means that the process still runs, so only waiting tells.
    // SAFETY: the handle is open.
    let waited = unsafe { WaitForSingleObject(raw, 0) };
    if waited == WAIT_TIMEOUT {
        return None;
    }
    let mut code = 0;
    // SAFETY: the handle is open, and `code` outlives the call.
    let known = waited == WAIT_OBJECT_0 && unsafe { GetExitCodeProcess(raw, &mut code) } != 0;
    Some((times(process).1, known.then_some(code)))
}

/// When a process started and ended. The second one means nothing while it runs.
fn times(process: &OwnedHandle) -> (SystemTime, SystemTime) {
    let [mut started, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    let raw = process.as_raw_handle();
    // SAFETY: the handle is open, and all four outlive the call.
    unsafe { GetProcessTimes(raw, &mut started, &mut ended, &mut kernel, &mut user) };
    (time(started), time(ended))
}

/// Windows counts in steps of 100 nanoseconds since 1601.
fn time(time: FILETIME) -> SystemTime {
    let steps = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    let steps = steps.saturating_sub(116_444_736_000_000_000);
    UNIX_EPOCH + Duration::from_nanos(steps * 100)
}

/// The environment of Atrium with some more values, as one text in the order that Windows wants.
fn environment(more: &[(String, String)]) -> Vec<u16> {
    let more = more.iter().map(|(name, value)| (name.into(), value.into()));
    // Upper and lower case make no difference in a name, so `Path` replaces `PATH`.
    let all: BTreeMap<_, _> = std::env::vars_os()
        .chain(more)
        .map(|(name, value)| (name.to_string_lossy().to_uppercase(), (name, value)))
        .collect();
    let mut text = Vec::new();
    for (mut line, value) in all.into_values() {
        line.push("=");
        line.push(value);
        text.extend(wide(&line));
    }
    text.push(0);
    text
}

/// A program with a long path only starts with the `\\?\` in front of it.
fn long(program: &Path) -> Vec<u16> {
    let usual = wide(program);
    if usual.len() <= MAX_PATH as usize {
        return usual;
    }
    program.canonicalize().map_or(usual, wide)
}

/// No program starts in a folder with a long path, so that one gets its old 8.3 names. Some drives
/// have none, and then Windows refuses the start.
fn short(folder: &Path) -> Vec<u16> {
    let usual = wide(folder);
    // Windows adds a backslash.
    if usual.len() < MAX_PATH as usize {
        return usual;
    }
    let Ok(long) = folder.canonicalize().map(wide) else {
        return usual;
    };
    let mut short = vec![0; LONGEST];
    // SAFETY: `long` ends in NUL, and the size is that of `short`.
    let length = unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), LONGEST as u32) };
    // The answer starts with `\\?\` as well, which no program can start in.
    match short.get(4..length as usize) {
        Some(path) if path.get(1) == Some(&u16::from(b':')) => wide(OsString::from_wide(path)),
        _ => usual,
    }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Takes over a handle that Windows has just made, so that it closes itself.
fn own(handle: HANDLE) -> Option<OwnedHandle> {
    let real = !handle.is_null() && handle != INVALID_HANDLE_VALUE;
    // SAFETY: the callers pass each handle only here, right after they got it.
    real.then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn number(err: &io::Error) -> u32 {
    err.raw_os_error().unwrap_or_default() as u32
}

fn failure(err: &io::Error) -> Failure {
    let failure = match number(err) {
        ERROR_CANCELLED => Failure {
            code: "DECLINED",
            ..Failure::new("This program needs administrator rights and did not get them, so it did not start. To use it, start it again and choose Yes.")
        },
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => GONE,
        ERROR_DIRECTORY => NO_FOLDER,
        ERROR_FILENAME_EXCED_RANGE => Failure::new(
            "The path or the arguments of this program are too long for Windows. Shorten them, then try again.",
        ),
        ERROR_ACCESS_DENIED | ERROR_VIRUS_INFECTED | ERROR_VIRUS_DELETED => Failure::new(
            "Windows or a virus scanner stopped this program. If you trust it, allow it there, then try again.",
        ),
        ERROR_ACCESS_DISABLED_BY_POLICY | ERROR_SYSTEM_INTEGRITY_POLICY_VIOLATION => Failure::new(
            "A security rule of this PC blocks this program. Look in Windows Security to find out why.",
        ),
        ERROR_BAD_EXE_FORMAT | ERROR_EXE_MACHINE_TYPE_MISMATCH => Failure::new(
            "This file is damaged, or it is not a program for this PC. Install it again.",
        ),
        ERROR_SHARING_VIOLATION => Failure::new(
            "Another program is using this file. Wait a moment, then try again.",
        ),
        _ => Failure::new("Windows did not start this program. Open it in Explorer to find out why."),
    };
    Failure {
        os: err.raw_os_error(),
        ..failure
    }
}
