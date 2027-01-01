mod access;
mod attention;
mod backup;
#[cfg(test)]
mod build_version;
mod change_log;
mod credentials;
pub mod export;
pub mod gate;
mod github;
mod http_check;
mod identity;
pub mod installations;
mod inventory;
#[cfg(test)]
mod ipc_contract;
pub mod local_copies;
mod location;
mod monitor;
mod pending;
pub mod read_once;
mod records;
mod references;
mod schedule;
mod this_computer;
mod upgrade;
mod window_lock;
mod workstation;

use installations::readings::{InstallationReadingPage, InstallationsRead};
use local_copies::readings::{self, ReadOutcome, ReadingPage, Which};
use local_copies::Reader;
use monitor::{Monitor, MonitorStatus};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use tauri::ipc::Channel;
use tauri::{Manager, RunEvent};
use workstation::{Computer, ThisWorkstation};

/// The inventory's path, where DevHQ kept it before its data left AppData, and what the window found
/// there when it started (`inventory::start`), or once the person upgraded it (`upgrade_inventory`).
struct InventoryPath {
    path: PathBuf,
    previous: Option<PathBuf>,
    ready: Arc<RwLock<Result<(), inventory::ApiError>>>,
}

impl InventoryPath {
    /// The path to open, when the window serves the inventory: one in this build's schema;
    /// otherwise why it serves nothing from the file, which it does not open again until DevHQ
    /// starts again or the person upgrades it.
    fn current(&self) -> Result<&Path, inventory::ApiError> {
        self.ready().map(|()| self.path.as_path())
    }

    fn ready(&self) -> Result<(), inventory::ApiError> {
        self.ready
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Looking at an inventory the window does not serve, and upgrading it, one at a time: both look at
/// its files with `inventory::examine`, which on Unix must never run while this process holds a
/// connection to them, so neither runs beside the other, nor once the window serves the inventory.
#[derive(Default)]
struct Upgrades {
    one: Arc<Mutex<()>>,
}

#[tauri::command]
fn list_inventory(
    path: tauri::State<'_, InventoryPath>,
) -> Result<inventory::Inventory, inventory::ApiError> {
    inventory::list(path.current()?)
}

/// Where the inventory file is, so that it can be backed up. It reads nothing from it.
#[tauri::command]
fn data_location(path: tauri::State<'_, InventoryPath>) -> inventory::DataLocation {
    inventory::DataLocation::with_previous(&path.path, path.previous.as_deref())
}

/// Copies the inventory into its backups folder while DevHQ stays open, one backup at a time and
/// off the main thread: the copy reads the whole file.
#[tauri::command]
async fn backup_inventory(
    path: tauri::State<'_, InventoryPath>,
    backups: tauri::State<'_, backup::Backups>,
) -> Result<backup::Backup, inventory::ApiError> {
    backups.back_up(path.current()?.to_owned()).await
}

/// The files in the backups folder, as found there. Async: a folder can be slow to read.
#[tauri::command]
async fn list_backups(
    path: tauri::State<'_, InventoryPath>,
) -> Result<backup::BackupFolder, inventory::ApiError> {
    backup::list(&path.path)
}

/// Whether agents may use the agent gate, and the executable that registers it.
#[tauri::command]
fn agent_access(
    path: tauri::State<'_, InventoryPath>,
) -> Result<access::AgentAccess, inventory::ApiError> {
    access::agent_access(path.current()?)
}

#[tauri::command]
fn set_agent_access(
    path: tauri::State<'_, InventoryPath>,
    mode: String,
) -> Result<access::AgentAccess, inventory::ApiError> {
    access::set_agent_access(path.current()?, &mode)
}

/// Whether DevHQ keeps a GitHub token, and in which store; never the token. It opens nothing of the
/// inventory, so it answers whatever the window found there.
#[tauri::command]
fn github_token(
    credentials: tauri::State<'_, credentials::Credentials>,
) -> Result<credentials::GithubToken, inventory::ApiError> {
    credentials.github()
}

/// Keeps the token the person gave in place of any kept before. The token never comes back.
#[tauri::command]
fn save_github_token(
    credentials: tauri::State<'_, credentials::Credentials>,
    token: String,
) -> Result<credentials::GithubToken, inventory::ApiError> {
    credentials.save_github(&token)
}

/// Reads on GitHub the repositories `reference_ids` names, or every one of the systems but archived
/// applications, with the kept token, and keeps a reading of each. Async: the requests run off the
/// main thread and the window stays usable.
#[tauri::command]
async fn read_github(
    path: tauri::State<'_, InventoryPath>,
    credentials: tauri::State<'_, credentials::Credentials>,
    reference_ids: Option<Vec<String>>,
) -> Result<github::readings::GithubRead, inventory::ApiError> {
    let path = path.current()?.to_owned();
    // What was asked is checked before the token is looked for.
    let targets = github::readings::targets(&path, reference_ids.as_deref())?;
    let Some(token) = credentials.github_secret()? else {
        return Err(inventory::ApiError {
            code: "no_token",
            message: "No GitHub token is kept: save one in Settings to read GitHub.".into(),
        });
    };
    let client = github::Https::new(&token).map_err(inventory::ApiError::read)?;
    drop(token);
    github::readings::read_github(&path, &client, targets, &records::Actor::Person).await
}

#[tauri::command]
fn remove_github_token(
    credentials: tauri::State<'_, credentials::Credentials>,
) -> Result<credentials::GithubToken, inventory::ApiError> {
    credentials.remove_github()
}

/// Whether the system's scheduler starts DevHQ's reading once a day (`schedule`). It opens nothing of
/// the inventory. Async, and on a thread of its own: the scheduler is another process to wait for.
#[tauri::command]
async fn scheduled_reading(
    schedule: tauri::State<'_, Arc<schedule::Schedule>>,
) -> Result<schedule::ScheduledReading, inventory::ApiError> {
    let schedule = Arc::clone(&schedule);
    on_its_own_thread(move || schedule.reading()).await
}

/// Turns that reading on, or off. Only the window can.
#[tauri::command]
async fn set_scheduled_reading(
    schedule: tauri::State<'_, Arc<schedule::Schedule>>,
    on: bool,
) -> Result<schedule::ScheduledReading, inventory::ApiError> {
    let schedule = Arc::clone(&schedule);
    on_its_own_thread(move || schedule.set(on)).await
}

async fn on_its_own_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, inventory::ApiError> + Send + 'static,
) -> Result<T, inventory::ApiError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| {
            inventory::ApiError::read(format!("DevHQ could not wait for the system: {error}"))
        })?
}

#[tauri::command]
fn save_resource(
    path: tauri::State<'_, InventoryPath>,
    input: inventory::ResourceInput,
) -> Result<inventory::Resource, inventory::ApiError> {
    inventory::save_resource(path.current()?, input)
}

#[tauri::command]
fn save_application(
    path: tauri::State<'_, InventoryPath>,
    input: inventory::ApplicationInput,
) -> Result<inventory::Application, inventory::ApiError> {
    inventory::save_application(path.current()?, input)
}

/// Deleting a subject takes its HTTP check with it, so supervision forgets it at once.
#[tauri::command]
async fn delete_application(
    path: tauri::State<'_, InventoryPath>,
    monitor: tauri::State<'_, Monitor>,
    id: String,
) -> Result<(), inventory::ApiError> {
    inventory::delete_application(path.current()?, &id)?;
    monitor.refresh();
    Ok(())
}

#[tauri::command]
async fn delete_resource(
    path: tauri::State<'_, InventoryPath>,
    monitor: tauri::State<'_, Monitor>,
    id: String,
) -> Result<(), inventory::ApiError> {
    inventory::delete_resource(path.current()?, &id)?;
    monitor.refresh();
    Ok(())
}

#[tauri::command]
fn record_observation(
    path: tauri::State<'_, InventoryPath>,
    input: records::ObservationInput,
) -> Result<records::Observation, inventory::ApiError> {
    records::record_observation(path.current()?, input)
}

/// Automated observations older than the snapshot carries, a page at a time.
#[tauri::command]
fn older_observations(
    path: tauri::State<'_, InventoryPath>,
    subject: records::Subject,
    before: String,
) -> Result<records::ObservationPage, inventory::ApiError> {
    records::older_observations(path.current()?, &subject, &before)
}

/// Automated events older than a timeline's snapshot carries, for several systems at once.
#[tauri::command]
fn older_events(
    path: tauri::State<'_, InventoryPath>,
    subjects: Vec<records::Subject>,
    before: String,
) -> Result<records::EventPage, inventory::ApiError> {
    records::older_events(path.current()?, &subjects, &before)
}

#[tauri::command]
fn open_incident(
    path: tauri::State<'_, InventoryPath>,
    input: records::IncidentInput,
) -> Result<records::Incident, inventory::ApiError> {
    records::open_incident(path.current()?, input)
}

#[tauri::command]
fn update_incident_status(
    path: tauri::State<'_, InventoryPath>,
    input: records::IncidentStatusInput,
) -> Result<records::Incident, inventory::ApiError> {
    records::update_incident_status(path.current()?, input)
}

#[tauri::command]
fn record_event(
    path: tauri::State<'_, InventoryPath>,
    input: records::EventInput,
) -> Result<records::Event, inventory::ApiError> {
    records::record_event(path.current()?, input)
}

// Commands that change a check tell supervision right away, so pausing, resuming and removing
// take effect before they return. They are async to keep that work off the main thread.

#[tauri::command]
async fn save_http_check(
    path: tauri::State<'_, InventoryPath>,
    monitor: tauri::State<'_, Monitor>,
    input: http_check::HttpCheckInput,
) -> Result<http_check::HttpCheck, inventory::ApiError> {
    let check = http_check::save_http_check(path.current()?, input)?;
    monitor.refresh();
    Ok(check)
}

#[tauri::command]
async fn set_http_check_paused(
    path: tauri::State<'_, InventoryPath>,
    monitor: tauri::State<'_, Monitor>,
    subject: records::Subject,
    paused: bool,
) -> Result<http_check::HttpCheck, inventory::ApiError> {
    let check = http_check::set_http_check_paused(path.current()?, &subject, paused)?;
    monitor.refresh();
    Ok(check)
}

/// Also cancels the check's run in flight; nothing more is recorded for it.
#[tauri::command]
async fn remove_http_check(
    path: tauri::State<'_, InventoryPath>,
    monitor: tauri::State<'_, Monitor>,
    subject: records::Subject,
) -> Result<(), inventory::ApiError> {
    http_check::remove_http_check(path.current()?, subject)?;
    monitor.refresh();
    Ok(())
}

/// Runs the check now, or waits for the run already in flight, so asking never duplicates
/// evidence. Async, so the request runs off the main thread and the window stays responsive.
#[tauri::command]
async fn run_http_check(
    path: tauri::State<'_, InventoryPath>,
    monitor: tauri::State<'_, Monitor>,
    subject: records::Subject,
) -> Result<records::Observation, inventory::ApiError> {
    // Supervision opens the inventory itself: never one the window does not serve.
    path.current()?;
    monitor.run_now(subject).await
}

/// Streams supervision status to the window: now, and after every change. The watcher is a
/// task on the async runtime, so the command must run there too: Tauri runs a synchronous
/// command on the thread that received the request (the main thread), which has no runtime,
/// and spawning the task from there panicked.
#[tauri::command]
async fn watch_http_monitor(
    monitor: tauri::State<'_, Monitor>,
    channel: Channel<MonitorStatus>,
) -> Result<(), inventory::ApiError> {
    monitor.watch(move |status| channel.send(status).is_ok());
    Ok(())
}

/// Which workstation this computer is, from its local association (never from the inventory).
#[tauri::command]
fn this_workstation(
    path: tauri::State<'_, InventoryPath>,
    computer: tauri::State<'_, Computer>,
) -> Result<ThisWorkstation, inventory::ApiError> {
    Ok(computer.resolve(&inventory::list(path.current()?)?.resources))
}

/// Chooses which workstation this computer is, or forgets it with null. Only the window can.
#[tauri::command]
fn set_this_workstation(
    path: tauri::State<'_, InventoryPath>,
    computer: tauri::State<'_, Computer>,
    resource_id: Option<String>,
) -> Result<ThisWorkstation, inventory::ApiError> {
    computer.choose(
        &inventory::list(path.current()?)?.resources,
        resource_id.as_deref(),
    )
}

/// Reads local copies of this workstation, the ones named or (null) all but those of archived
/// applications, each in a confined reader of its own. Async, and waiting on a thread of its own:
/// one copy can take up to its deadline.
#[tauri::command]
async fn read_copies(
    path: tauri::State<'_, InventoryPath>,
    computer: tauri::State<'_, Computer>,
    reader: tauri::State<'_, Reader>,
    reference_ids: Option<Vec<String>>,
) -> Result<ReadOutcome, inventory::ApiError> {
    let which = reference_ids.map_or(Which::ThisWorkstation, Which::References);
    let (path, computer, reader) = (
        path.current()?.to_owned(),
        computer.inner().clone(),
        reader.inner().clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        readings::read_copies(&path, &computer, &reader, &which, &records::Actor::Person)
    })
    .await
    .map_err(|error| {
        inventory::ApiError::read(format!("DevHQ could not wait for its readers: {error}"))
    })?
}

/// A system's readings older than one shown (or its newest), a page at a time.
#[tauri::command]
fn older_readings(
    path: tauri::State<'_, InventoryPath>,
    subject: records::Subject,
    before: Option<String>,
) -> Result<ReadingPage, inventory::ApiError> {
    readings::older_readings(path.current()?, &subject, before.as_deref())
}

/// Reads installations of this workstation, the ones named or (null) all but those of archived
/// applications, each in a confined reader of its own, as `read_copies` reads local copies. Async,
/// and waiting on a thread of its own: one file can take up to its deadline.
#[tauri::command]
async fn read_installations(
    path: tauri::State<'_, InventoryPath>,
    computer: tauri::State<'_, Computer>,
    reader: tauri::State<'_, installations::Reader>,
    reference_ids: Option<Vec<String>>,
) -> Result<InstallationsRead, inventory::ApiError> {
    let which = reference_ids.map_or(Which::ThisWorkstation, Which::References);
    let (path, computer, reader) = (
        path.current()?.to_owned(),
        computer.inner().clone(),
        reader.inner().clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        installations::readings::read_installations(
            &path,
            &computer,
            &reader,
            &which,
            &records::Actor::Person,
        )
    })
    .await
    .map_err(|error| {
        inventory::ApiError::read(format!("DevHQ could not wait for its readers: {error}"))
    })?
}

/// A system's readings of its installations older than one shown (or its newest), a page at a
/// time.
#[tauri::command]
fn older_installation_readings(
    path: tauri::State<'_, InventoryPath>,
    subject: records::Subject,
    before: Option<String>,
) -> Result<InstallationReadingPage, inventory::ApiError> {
    installations::readings::older_readings(path.current()?, &subject, before.as_deref())
}

/// What the inventory the window does not serve is, read without changing any of its files, and
/// whether DevHQ offers to upgrade it. Async, and on a thread of its own: it reads the whole file.
#[tauri::command]
async fn inspect_upgrade(
    path: tauri::State<'_, InventoryPath>,
    upgrades: tauri::State<'_, Upgrades>,
) -> Result<upgrade::Inspection, inventory::ApiError> {
    let (inventory, ready, one) = (
        path.path.clone(),
        Arc::clone(&path.ready),
        Arc::clone(&upgrades.one),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let _one = one.lock().unwrap_or_else(PoisonError::into_inner);
        // Served, it may have connections open, and is never looked at this way again.
        match ready.read().unwrap_or_else(PoisonError::into_inner).clone() {
            Ok(()) => Ok(upgrade::serving(&inventory)),
            Err(refused) if refused.code == "schema_outdated" => Ok(upgrade::inspect(&inventory)),
            Err(refused) => Err(refused),
        }
    })
    .await
    .map_err(|error| inventory::ApiError::database(format!("The inspection stopped: {error}")))?
}

/// Backs up and upgrades the inventory the window refused as outdated, if it is still exactly what
/// the person was shown (`from` and `fingerprint`, from `inspect_upgrade`), sending each step to
/// `progress`. Once committed, the window serves it as if it had started on it: `inventory::start`
/// switches it to write-ahead logging, and supervision starts. Async, and on a thread of its own.
#[tauri::command]
async fn upgrade_inventory(
    path: tauri::State<'_, InventoryPath>,
    upgrades: tauri::State<'_, Upgrades>,
    monitor: tauri::State<'_, Monitor>,
    from: i64,
    fingerprint: String,
    progress: Channel<upgrade::Step>,
) -> Result<upgrade::Upgraded, inventory::ApiError> {
    let (inventory, ready, one) = (
        path.path.clone(),
        Arc::clone(&path.ready),
        Arc::clone(&upgrades.one),
    );
    let upgraded = tauri::async_runtime::spawn_blocking(move || {
        let _one = one.lock().unwrap_or_else(PoisonError::into_inner);
        let refused = match ready.read().unwrap_or_else(PoisonError::into_inner).clone() {
            // Already served: nothing to upgrade, and supervision is running.
            Ok(()) => return Ok(None),
            Err(refused) => refused,
        };
        if refused.code != "schema_outdated" {
            return Err(refused);
        }
        let upgraded = upgrade::upgrade(&inventory, from, &fingerprint, &mut |step| {
            // A window that went away does not stop the upgrade.
            let _ = progress.send(step);
        })?;
        // Every connection of the upgrade is closed: the window starts on the file as when DevHQ
        // starts, and serves it only if that finds it current.
        let started = inventory::start(&inventory);
        *ready.write().unwrap_or_else(PoisonError::into_inner) = started.clone();
        started
            .map(|()| Some(upgraded.clone()))
            .map_err(|refused| inventory::ApiError {
                code: refused.code,
                message: match &upgraded.backup {
                    Some(backup) => format!(
                        "The upgrade from schema version {} committed, with its backup at {}, but then the window could not open the inventory: {}",
                        upgraded.from, backup.path, refused.message
                    ),
                    None => refused.message,
                },
            })
    })
    .await
    .map_err(|error| inventory::ApiError::database(format!("The upgrade stopped: {error}")))??;
    match upgraded {
        Some(upgraded) => {
            supervise(&monitor);
            Ok(upgraded)
        }
        None => Ok(upgrade::Upgraded::already()),
    }
}

/// Starts supervision, and noticing what other processes change, over an inventory the window
/// serves, for as long as this process lives: no service, no system task.
fn supervise(monitor: &Monitor) {
    tauri::async_runtime::spawn(monitor.clone().run());
    tauri::async_runtime::spawn(monitor.clone().notice_changes());
}

/// Every command the window can call. The app and the IPC contract tests register this list.
fn commands<R: tauri::Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        list_inventory,
        data_location,
        backup_inventory,
        list_backups,
        agent_access,
        set_agent_access,
        github_token,
        save_github_token,
        remove_github_token,
        scheduled_reading,
        set_scheduled_reading,
        read_github,
        save_resource,
        save_application,
        delete_application,
        delete_resource,
        record_observation,
        older_observations,
        older_events,
        open_incident,
        update_incident_status,
        record_event,
        save_http_check,
        set_http_check_paused,
        remove_http_check,
        run_http_check,
        watch_http_monitor,
        this_workstation,
        set_this_workstation,
        read_copies,
        older_readings,
        read_installations,
        older_installation_readings,
        inspect_upgrade,
        upgrade_inventory
    ]
}

/// The state the commands find, over the inventory at `path`, on `computer`, reading copies with
/// `reader` and installations with `installation_reader`, once the window has done what it does when it starts (`inventory::start`): creating a
/// missing inventory, recovering a current one, and nothing to any other, which only the person's
/// explicit upgrade changes (`upgrade_inventory`). Nothing at all while `path` holds nothing and
/// `previous`, where DevHQ kept the inventory before, still holds one (`location`): an empty
/// inventory would stand in for the person's. The app and the IPC contract tests manage this same
/// state. Returns supervision, whose loops are left to the caller, and whether the inventory is
/// current, without which they must not run.
fn manage<R: tauri::Runtime>(
    app: &impl Manager<R>,
    path: PathBuf,
    previous: Option<PathBuf>,
    computer: Computer,
    reader: Reader,
    installation_reader: installations::Reader,
) -> (Monitor, bool) {
    let waiting = previous.as_deref().and_then(location::previous_at);
    let ready =
        location::refuse_to_create(&path, waiting.as_ref()).and_then(|()| inventory::start(&path));
    if let Err(error) = &ready {
        eprintln!(
            "DevHQ serves nothing from its inventory: {} ({})",
            error.message, error.code
        );
    }
    let current = ready.is_ok();
    let monitor = Monitor::new(path.clone());
    app.manage(InventoryPath {
        path,
        previous,
        ready: Arc::new(RwLock::new(ready)),
    });
    app.manage(monitor.clone());
    app.manage(backup::Backups::default());
    app.manage(Upgrades::default());
    app.manage(computer);
    app.manage(reader);
    app.manage(installation_reader);
    (monitor, current)
}

pub fn run() {
    // Which data folders this executable keeps: the installed DevHQ's, or development data apart
    // from them (see `identity`). The agent gate makes the same decision.
    let mut context = tauri::generate_context!();
    identity::apply(context.config_mut());
    tauri::Builder::default()
        .setup(|app| {
            // The data folder in the home, which the agent gate opens too, wherever it was started
            // from (see `identity`); the WebView2 profile alone stays in Tauri's local folder.
            let folder = identity::data_folder()
                .ok_or("The system names no home folder, where DevHQ keeps its data.")?;
            let path = folder.join(identity::DATABASE_FILE);
            let previous = identity::previous_database();
            // Tells the agent gate that a window is open on this inventory, for as long as this
            // process lives. Without it the gate cannot know; the window works the same. Not
            // while the inventory waits at the previous location: nothing is made at the new one.
            let waiting = previous.as_deref().and_then(location::previous_at);
            if location::refuse_to_create(&path, waiting.as_ref()).is_ok() {
                match window_lock::WindowLock::hold(&path) {
                    Ok(lock) => {
                        app.manage(lock);
                    }
                    Err(error) => eprintln!("DevHQ could not hold its window lock: {error}"),
                }
            }
            // Which workstation this computer is lives beside the inventory, outside it, keyed
            // by this computer's fingerprint: a copy of the folder on another computer finds no
            // choice of its own there.
            let computer = Computer::this_one(folder);
            let reader = Reader::this_executable().map_err(|error| error.message)?;
            let installation_reader =
                installations::Reader::this_executable().map_err(|error| error.message)?;
            // Supervision, and noticing what other processes change, live only as long as this
            // process: no service, no system task. Only over an inventory the window serves: one
            // it refused is never opened again until DevHQ starts again.
            let (monitor, current) =
                manage(app, path, previous, computer, reader, installation_reader);
            // The GitHub token, in the system's credential store under this build's identifier.
            app.manage(credentials::Credentials::system());
            app.manage(Arc::new(schedule::Schedule::system()));
            if current {
                supervise(&monitor);
            }
            Ok(())
        })
        .invoke_handler(commands())
        .build(context)
        .expect("error while building DevHQ")
        .run(|app, event| {
            // Closing the window ends supervision: runs in flight are cancelled, none start, and
            // nothing is recorded once shutdown returns (it waits for a commit in progress). It
            // also stops noticing changes and closes the connection that did.
            if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
                if let Some(monitor) = app.try_state::<Monitor>() {
                    monitor.shutdown();
                }
            }
        });
}
