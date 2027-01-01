//! «Read once a day» (Settings): a task of the system's own scheduler that starts
//! `devhq --read-once` once a day, so that the readings stay fresh in the weeks the window is not
//! opened (`read_once`, `docs/copia-para-servidor.md`).
//!
//! DevHQ stays out of the background: nothing of it runs between one reading and the next, and it
//! creates this one task, only when the person turns it on in the window, off until then. It is
//! theirs: the system's Task Scheduler shows it under its name, and it can be stopped or removed
//! there too, which Settings then says. Agents can neither see nor change it.
//!
//! The task runs as the person, with their ordinary rights and only while they are logged on: it
//! keeps no password, and could not reach the GitHub token otherwise. It starts the executable that
//! created it, so a DevHQ moved elsewhere leaves it pointing at the old place, which is said too;
//! the uninstaller removes it (`windows/installer-hooks.nsh`). Only Windows has it: elsewhere DevHQ
//! says that it does not know the system's scheduler.

use crate::identity;
use crate::inventory::{plain, ApiError};
use serde::Serialize;

/// The task's name in the system's scheduler. The uninstaller removes it by this name
/// (`windows/installer-hooks.nsh`), and a test holds the two together.
const NAME: &str = "DevHQ read once a day";

/// The argument the task starts the executable with.
const ARGUMENT: &str = "--read-once";

/// A task as the scheduler keeps it. Times are this computer's local ones, as the scheduler gives
/// them: `2026-01-01T12:00:00`, without an offset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Task {
    /// The program it starts, and its arguments.
    pub program: String,
    pub arguments: String,
    /// False when somebody disabled it in the system's own window.
    pub enabled: bool,
    /// When it last ran and its exit code; None when it never has.
    pub last_run: Option<(String, i32)>,
    pub next_run: Option<String>,
}

/// The system's scheduler, or one in memory for tests.
pub(crate) trait Scheduler: Send + Sync {
    fn supported(&self) -> bool;
    /// The task `name`, if there is one.
    fn find(&self, name: &str) -> Result<Option<Task>, String>;
    /// Keeps the task `definition` describes (the scheduler's XML) as `name`, in place of what was
    /// there.
    fn keep(&self, name: &str, definition: &str) -> Result<(), String>;
    /// Removes the task `name`; none there is not an error.
    fn remove(&self, name: &str) -> Result<(), String>;
}

/// Whether DevHQ reads once a day without its window, as the scheduler says at this moment.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledReading {
    /// `on`, `off`, `disabled` (there, but disabled in the system's window), `elsewhere` (it starts
    /// another program, or this one some other way) or `unsupported` (no scheduler DevHQ knows).
    pub state: &'static str,
    /// The task's name in the system's scheduler.
    pub task: String,
    /// What it starts, when that is not this executable's reading.
    pub starts: Option<String>,
    /// When it last ran, in this computer's local time, and the exit code it ended with: 0 when
    /// everything was read.
    pub last_run: Option<String>,
    pub last_result: Option<i32>,
    pub next_run: Option<String>,
}

/// The reading the window turns on and off, in the scheduler given.
pub struct Schedule {
    scheduler: Box<dyn Scheduler>,
    name: String,
    /// This executable, which the task starts.
    program: String,
}

fn refused(error: String) -> ApiError {
    ApiError {
        code: "scheduler_error",
        message: format!("The system's task scheduler refused: {error}"),
    }
}

/// The task's name for this build: a development build keeps its own, never the installed DevHQ's.
fn name_for(development: bool) -> String {
    if development {
        format!("{NAME} (development data)")
    } else {
        NAME.to_owned()
    }
}

impl Schedule {
    /// The system's scheduler, for this executable.
    pub fn system() -> Self {
        Self {
            scheduler: system_scheduler(),
            name: name_for(identity::development()),
            // Empty when the system does not say where this executable is: then nothing is
            // scheduled (`set`).
            program: std::env::current_exe()
                .map(|path| plain(&path))
                .unwrap_or_default(),
        }
    }

    pub fn reading(&self) -> Result<ScheduledReading, ApiError> {
        let mut reading = ScheduledReading {
            state: "unsupported",
            task: self.name.clone(),
            starts: None,
            last_run: None,
            last_result: None,
            next_run: None,
        };
        if !self.scheduler.supported() {
            return Ok(reading);
        }
        let Some(task) = self.scheduler.find(&self.name).map_err(refused)? else {
            reading.state = "off";
            return Ok(reading);
        };
        // Windows compares paths without case.
        let ours = task.program.to_lowercase() == self.program.to_lowercase()
            && task.arguments == ARGUMENT;
        reading.state = match (ours, task.enabled) {
            (false, _) => "elsewhere",
            (true, false) => "disabled",
            (true, true) => "on",
        };
        if !ours {
            reading.starts = Some(format!("{} {}", task.program, task.arguments));
        }
        if let Some((at, result)) = task.last_run {
            reading.last_run = Some(at);
            reading.last_result = Some(result);
        }
        reading.next_run = task.next_run;
        Ok(reading)
    }

    /// Turns the reading on, anew and for this executable, or off.
    pub fn set(&self, on: bool) -> Result<ScheduledReading, ApiError> {
        if !self.scheduler.supported() {
            return Err(refused(
                "DevHQ schedules its reading only on Windows.".into(),
            ));
        }
        if !on {
            self.scheduler.remove(&self.name).map_err(refused)?;
        } else if self.program.is_empty() {
            return Err(refused("the system does not say where DevHQ is.".into()));
        } else {
            self.scheduler
                .keep(&self.name, &definition(&self.program))
                .map_err(refused)?;
        }
        self.reading()
    }
}

/// The task that starts `program`'s reading, in the scheduler's XML: every day at noon, or as soon
/// as it can after a noon the computer was off or the person logged out; on battery too, since it
/// takes moments; never two at once, nor for longer than half an hour; and with the person's
/// ordinary rights, while they are logged on.
fn definition(program: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>DevHQ reads this computer's local copies and installations, and its repositories on GitHub, once, and ends. Turn it off in DevHQ's Settings.</Description>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-01T12:00:00</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay>
        <DaysInterval>1</DaysInterval>
      </ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <Enabled>true</Enabled>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
      <Arguments>{ARGUMENT}</Arguments>
    </Exec>
  </Actions>
</Task>"#,
        escaped(program)
    )
}

/// `text` as the content of an XML element. A path can hold an `&`; the rest cannot be in one on
/// Windows, and costs nothing.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(windows)]
fn system_scheduler() -> Box<dyn Scheduler> {
    Box::new(windows_tasks::TaskScheduler)
}

#[cfg(not(windows))]
fn system_scheduler() -> Box<dyn Scheduler> {
    Box::new(Nowhere)
}

/// A system whose scheduler DevHQ does not know.
#[cfg(any(test, not(windows)))]
pub(crate) struct Nowhere;

#[cfg(any(test, not(windows)))]
impl Scheduler for Nowhere {
    fn supported(&self) -> bool {
        false
    }
    fn find(&self, _: &str) -> Result<Option<Task>, String> {
        Ok(None)
    }
    fn keep(&self, _: &str, _: &str) -> Result<(), String> {
        Err("there is none DevHQ knows".into())
    }
    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Windows' Task Scheduler, through its COM interface: its answers are codes, where `schtasks.exe`
/// answers in the system's language, and DevHQ starts no other program.
#[cfg(windows)]
mod windows_tasks {
    use super::{Scheduler, Task};
    use windows::core::{Interface, BSTR, HRESULT};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, SYSTEMTIME};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::TaskScheduler::{
        IExecAction, ITaskFolder, ITaskService, TaskScheduler as Service, TASK_CREATE_OR_UPDATE,
        TASK_LOGON_INTERACTIVE_TOKEN,
    };
    use windows::Win32::System::Variant::{VariantTimeToSystemTime, VARIANT};

    pub(super) struct TaskScheduler;

    /// `SCHED_S_TASK_HAS_NOT_RUN`: the last result of a task that never ran.
    const NEVER_RAN: i32 = 0x0004_1303;

    /// COM on this thread, for as long as it lives.
    struct Com;

    impl Com {
        fn start() -> windows::core::Result<Self> {
            // SAFETY: no reserved pointer is given; `drop` pairs it with CoUninitialize on the same
            // thread, since `Com` never leaves the function that starts it.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
            Ok(Self)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: pairs the CoInitializeEx that made this value.
            unsafe { CoUninitialize() };
        }
    }

    /// Runs `work` on the scheduler's root folder, where a person's own tasks may be without an
    /// administrator's rights. Everything COM gives must be released before it stops, or the
    /// release reaches a library that is no longer loaded and the process dies: the interfaces,
    /// which live and go, temporaries included, in a function of their own (`on_folder`), and the
    /// error, which can carry one and is only text by the time COM stops.
    fn in_folder<T>(
        work: impl FnOnce(&ITaskFolder) -> windows::core::Result<T>,
    ) -> Result<T, String> {
        let _com = Com::start().map_err(|error| error.to_string())?;
        let done: Result<T, String> = on_folder(work).map_err(|error| error.to_string());
        done
    }

    /// `in_folder`, on a thread where COM runs; `T` is never an interface.
    fn on_folder<T>(
        work: impl FnOnce(&ITaskFolder) -> windows::core::Result<T>,
    ) -> windows::core::Result<T> {
        // SAFETY: COM runs on this thread until after this function returns; empty variants ask for
        // the local scheduler as the person who runs DevHQ.
        let folder = unsafe {
            let service: ITaskService = CoCreateInstance(&Service, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            service.GetFolder(&BSTR::from("\\"))?
        };
        work(&folder)
    }

    fn missing(error: &windows::core::Error) -> bool {
        error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0)
    }

    /// A scheduler's date, in local time; None for the zero it gives when there is none.
    fn local(date: f64) -> Option<String> {
        let mut time = SYSTEMTIME::default();
        // SAFETY: `time` is there for the call to fill.
        if date == 0.0 || unsafe { VariantTimeToSystemTime(date, &mut time) } == 0 {
            return None;
        }
        Some(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
        ))
    }

    impl Scheduler for TaskScheduler {
        fn supported(&self) -> bool {
            true
        }

        fn find(&self, name: &str) -> Result<Option<Task>, String> {
            in_folder(|folder| {
                // SAFETY: interfaces of a connected scheduler, on the thread that runs COM; each
                // out pointer is a local that outlives its call.
                unsafe {
                    let task = match folder.GetTask(&BSTR::from(name)) {
                        Ok(task) => task,
                        Err(error) if missing(&error) => return Ok(None),
                        Err(error) => return Err(error),
                    };
                    let action = task.Definition()?.Actions()?.get_Item(1)?;
                    let (mut program, mut arguments) = (BSTR::new(), BSTR::new());
                    // Anything but a program to start leaves both empty: not DevHQ's task.
                    if let Ok(action) = action.cast::<IExecAction>() {
                        action.Path(&mut program)?;
                        action.Arguments(&mut arguments)?;
                    }
                    // Of a task that has not run it says so with a code of its own, which is a
                    // success, and a date in 1999.
                    let result = task.LastTaskResult().unwrap_or(NEVER_RAN);
                    let last_run = (result != NEVER_RAN)
                        .then(|| task.LastRunTime().ok().and_then(local))
                        .flatten();
                    Ok(Some(Task {
                        program: program.to_string(),
                        arguments: arguments.to_string(),
                        enabled: task.Enabled()?.as_bool(),
                        last_run: last_run.map(|at| (at, result)),
                        next_run: task.NextRunTime().ok().and_then(local),
                    }))
                }
            })
        }

        fn keep(&self, name: &str, definition: &str) -> Result<(), String> {
            in_folder(|folder| {
                let none = VARIANT::default();
                // SAFETY: as in `find`; no user and no password: the task is the person's who runs
                // DevHQ, and runs only while they are logged on.
                unsafe {
                    folder.RegisterTask(
                        &BSTR::from(name),
                        &BSTR::from(definition),
                        TASK_CREATE_OR_UPDATE.0,
                        &none,
                        &none,
                        TASK_LOGON_INTERACTIVE_TOKEN,
                        &none,
                    )?;
                }
                Ok(())
            })
        }

        fn remove(&self, name: &str) -> Result<(), String> {
            // SAFETY: as in `find`.
            in_folder(
                |folder| match unsafe { folder.DeleteTask(&BSTR::from(name), 0) } {
                    Err(error) if !missing(&error) => Err(error),
                    _ => Ok(()),
                },
            )
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// A scheduler in memory, for the IPC contract and these tests: never the system's, where the
    /// person's task may be.
    #[derive(Default)]
    pub(crate) struct Memory(Mutex<BTreeMap<String, Task>>);

    fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
        let from = text.find(start).unwrap() + start.len();
        &text[from..from + text[from..].find(end).unwrap()]
    }

    impl Scheduler for Memory {
        fn supported(&self) -> bool {
            true
        }
        fn find(&self, name: &str) -> Result<Option<Task>, String> {
            Ok(self.0.lock().unwrap().get(name).cloned())
        }
        fn keep(&self, name: &str, definition: &str) -> Result<(), String> {
            let task = Task {
                program: between(definition, "<Command>", "</Command>").replace("&amp;", "&"),
                arguments: between(definition, "<Arguments>", "</Arguments>").into(),
                enabled: true,
                last_run: None,
                next_run: Some("2026-01-02T12:00:00".into()),
            };
            self.0.lock().unwrap().insert(name.into(), task);
            Ok(())
        }
        fn remove(&self, name: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(name);
            Ok(())
        }
    }

    const PROGRAM: &str = r"C:\Users\ana\AppData\Local\Apps & tools\DevHQ\devhq.exe";

    fn schedule(scheduler: impl Scheduler + 'static) -> Schedule {
        Schedule {
            scheduler: Box::new(scheduler),
            name: NAME.into(),
            program: PROGRAM.into(),
        }
    }

    pub(crate) fn in_memory() -> Schedule {
        schedule(Memory::default())
    }

    #[test]
    fn is_off_until_turned_on_and_off_again_once_turned_off() {
        let schedule = in_memory();
        assert_eq!(schedule.reading().unwrap().state, "off");
        let on = schedule.set(true).unwrap();
        assert_eq!((on.state, on.starts, on.last_run), ("on", None, None));
        assert!(on.next_run.is_some());
        // Again, as after a reinstallation: one task, this executable's.
        assert_eq!(schedule.set(true).unwrap().state, "on");
        assert_eq!(schedule.set(false).unwrap().state, "off");
        assert_eq!(schedule.set(false).unwrap().state, "off");
    }

    /// Nothing that will not run this executable's reading is said to be on.
    #[test]
    fn says_when_the_task_is_disabled_or_starts_something_else() {
        let kept = |task: Task| {
            let memory = Memory::default();
            memory.0.lock().unwrap().insert(NAME.into(), task);
            schedule(memory)
        };
        let ours = Task {
            program: PROGRAM.to_uppercase(),
            arguments: ARGUMENT.into(),
            enabled: true,
            last_run: Some(("2026-01-01T12:00:03".into(), 1)),
            next_run: None,
        };
        let on = kept(ours.clone()).reading().unwrap();
        assert_eq!(on.state, "on", "Windows paths have no case");
        assert_eq!(on.last_run.as_deref(), Some("2026-01-01T12:00:03"));
        assert_eq!(on.last_result, Some(1), "a failure is told");
        let disabled = kept(Task {
            enabled: false,
            ..ours.clone()
        });
        assert_eq!(disabled.reading().unwrap().state, "disabled");
        for other in [
            Task {
                program: r"D:\old\devhq.exe".into(),
                ..ours.clone()
            },
            Task {
                arguments: "--mcp".into(),
                ..ours
            },
        ] {
            let schedule = kept(other.clone());
            let elsewhere = schedule.reading().unwrap();
            assert_eq!(elsewhere.state, "elsewhere");
            assert_eq!(
                elsewhere.starts,
                Some(format!("{} {}", other.program, other.arguments))
            );
            // Turned on again, it is this executable's.
            assert_eq!(schedule.set(true).unwrap().state, "on");
        }
    }

    #[test]
    fn without_a_scheduler_it_says_so_and_refuses() {
        let schedule = schedule(Nowhere);
        assert_eq!(schedule.reading().unwrap().state, "unsupported");
        assert_eq!(schedule.set(true).unwrap_err().code, "scheduler_error");
    }

    #[test]
    fn a_path_cannot_add_anything_to_the_task() {
        let text = definition("C:\\a & b</Command><Arguments>--other\\devhq.exe");
        assert_eq!(text.matches("<Exec>").count(), 1);
        assert_eq!(text.matches("<Arguments>").count(), 1);
        assert!(text.contains("a &amp; b&lt;/Command&gt;"));
    }

    #[test]
    fn the_uninstaller_removes_the_installed_task_by_its_name() {
        assert_eq!(name_for(false), NAME);
        assert_ne!(name_for(true), NAME);
        let hooks = include_str!("../windows/installer-hooks.nsh");
        assert!(hooks.contains(&format!("/TN \"{NAME}\"")), "{hooks}");
    }

    /// The system's own scheduler keeps the task as it was described, and removes it. Under a name
    /// of its own, never the person's, removed whatever happens; it is disabled at no time, but
    /// its next run is a noon away and its program does not exist.
    #[cfg(windows)]
    #[test]
    fn the_system_scheduler_keeps_and_removes_a_task() {
        struct Named(Schedule);
        impl Drop for Named {
            fn drop(&mut self) {
                let _ = self.0.scheduler.remove(&self.0.name);
            }
        }
        let named = Named(Schedule {
            scheduler: system_scheduler(),
            name: format!("devhq-test-{}", uuid::Uuid::new_v4()),
            program: r"C:\devhq-no-such-folder\año & ñandú\devhq.exe".into(),
        });
        let schedule = &named.0;
        assert_eq!(schedule.reading().unwrap().state, "off");
        let on = schedule.set(true).unwrap();
        assert_eq!((on.state, on.last_run), ("on", None));
        assert!(
            on.next_run
                .as_deref()
                .unwrap_or_default()
                .ends_with("T12:00:00"),
            "{:?}",
            on.next_run
        );
        assert_eq!(schedule.set(true).unwrap().state, "on");
        assert_eq!(schedule.set(false).unwrap().state, "off");
        assert_eq!(schedule.set(false).unwrap().state, "off");
    }
}
