//! `devhq --read-once`: what the window reads when it opens (this workstation's local copies, then
//! its installations, then the repositories on GitHub), once, without a window, by a process that
//! ends when it is done (`docs/copia-para-servidor.md`).
//!
//! Nothing stays running between one reading and the next: whoever wants them fresh starts it
//! again. It is the window's reading, not a second kind: the same use cases, confined readers,
//! deadlines and rules about paths, and each reading is kept as the window's own are, with its time.
//! It checks no HTTP address and supervises nothing, which stays with the window.
//!
//! It reads nothing while a window is open on the inventory, which has read already and may be
//! reading; nor when the system cannot say whether one is. It never creates, upgrades or recovers an
//! inventory: it first looks at it as the agent gate does, without changing a file, and refuses what
//! would need any of that, which is the window's to do, with the person looking.

use crate::inventory::{self, ApiError, Inventory};
use crate::local_copies::readings::{read_copies, Which};
use crate::records::{Actor, Subject};
use crate::workstation::Computer;
use crate::{credentials, github, identity, installations, local_copies, location, window_lock};
use std::io::Write;
use std::path::Path;

/// What one of the three readings did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Part {
    /// The inventory names nothing to read there.
    Nothing,
    /// Not read, and why: something the person has not set up, which is no failure.
    NotRead(String),
    /// How many readings were kept, and what DevHQ failed to read or keep, one line each. A copy
    /// that is not there, or a repository GitHub refuses, is a reading kept, not a failure.
    Read { kept: usize, failures: Vec<String> },
}

/// What a run did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// A window is open: it reads, and this run read nothing.
    WindowOpen,
    Read {
        copies: Part,
        installations: Part,
        github: Part,
    },
}

/// Runs `devhq --read-once` with the arguments after it, and returns the process's exit code: 0
/// when it read what it could be asked to, or a window was open; 1 when it refused to start or failed
/// to read or keep something; 2 when it was asked wrongly. The installed executable has no console,
/// so a scheduled task sees the code alone.
pub fn main(mut args: impl Iterator<Item = String>) -> i32 {
    if let Some(unknown) = args.next() {
        let _ = writeln!(
            std::io::stderr(),
            "devhq --read-once: unknown argument {unknown}\nusage: devhq --read-once"
        );
        return 2;
    }
    let (code, lines) = report(read_this_computer());
    for line in lines {
        let _ = writeln!(std::io::stdout(), "{line}");
    }
    code
}

/// Reads the inventory this executable's window would open, on this computer, with the kept token.
fn read_this_computer() -> Result<Outcome, ApiError> {
    let folder = identity::data_folder().ok_or_else(|| {
        ApiError::read("The system names no home folder, where DevHQ keeps its data.")
    })?;
    read_once(
        &folder.join(identity::DATABASE_FILE),
        identity::previous_database().as_deref(),
        &Computer::this_one(folder),
        &local_copies::Reader::this_executable()?,
        &installations::Reader::this_executable()?,
        || {
            let token = credentials::Credentials::system().github_secret()?;
            token
                .map(|token| github::Https::new(&token).map_err(ApiError::read))
                .transpose()
        },
    )
}

/// The exit code and the lines that say what a run did.
fn report(outcome: Result<Outcome, ApiError>) -> (i32, Vec<String>) {
    let (copies, installations, github) = match outcome {
        Err(error) => {
            return (
                1,
                vec![format!(
                    "Nothing was read: {} ({})",
                    error.message, error.code
                )],
            )
        }
        Ok(Outcome::WindowOpen) => {
            return (
                0,
                vec!["Nothing was read: a DevHQ window is open, and it reads for itself.".into()],
            )
        }
        Ok(Outcome::Read {
            copies,
            installations,
            github,
        }) => (copies, installations, github),
    };
    let mut failed = false;
    let mut lines = Vec::new();
    for (what, part) in [
        ("Local copies", copies),
        ("Installations", installations),
        ("Repositories on GitHub", github),
    ] {
        match part {
            Part::Nothing => lines.push(format!("{what}: the inventory names none to read here.")),
            Part::NotRead(why) => lines.push(format!("{what}: not read. {why}")),
            Part::Read { kept, failures } => {
                lines.push(format!("{what}: {kept} readings kept."));
                failed |= !failures.is_empty();
                lines.extend(
                    failures
                        .iter()
                        .map(|line| format!("{what}: failed: {line}")),
                );
            }
        }
    }
    (i32::from(failed), lines)
}

/// Reads once everything the window reads when it opens, over the inventory at `database`, given
/// where DevHQ kept it before (`previous`). `client` gives the GitHub client, or None without a
/// token, and is asked only when the inventory names a repository to read.
pub(crate) fn read_once<F: github::Fetch>(
    database: &Path,
    previous: Option<&Path>,
    computer: &Computer,
    copies: &local_copies::Reader,
    installed: &installations::Reader,
    client: impl FnOnce() -> Result<Option<F>, ApiError>,
) -> Result<Outcome, ApiError> {
    location::refuse_to_create(database, previous.and_then(location::previous_at).as_ref())?;
    match window_lock::window_open(database) {
        Some(false) => {}
        Some(true) => return Ok(Outcome::WindowOpen),
        None => {
            return Err(ApiError::read(
                "The system does not say whether a DevHQ window is open on this inventory.",
            ))
        }
    }
    let inventory = inventory::read_as_found(database, inventory::list_from)?;
    let copies = read_local(
        &inventory,
        computer,
        inventory
            .local_copies
            .iter()
            .map(|copy| (&copy.subject, copy.machine_id.as_str())),
        || {
            let read = read_copies(
                database,
                computer,
                copies,
                &Which::ThisWorkstation,
                &Actor::Person,
            )?;
            Ok((read.readings.len(), read.failures))
        },
    );
    inventory::fold_log(database);
    let installations = read_local(
        &inventory,
        computer,
        inventory
            .installations
            .iter()
            .map(|installation| (&installation.subject, installation.machine_id.as_str())),
        || {
            let read = installations::readings::read_installations(
                database,
                computer,
                installed,
                &Which::ThisWorkstation,
                &Actor::Person,
            )?;
            Ok((read.readings.len(), read.failures))
        },
    );
    inventory::fold_log(database);
    let github = read_github(database, client);
    inventory::fold_log(database);
    Ok(Outcome::Read {
        copies,
        installations,
        github,
    })
}

/// A part that DevHQ could not do at all.
fn broken(error: &ApiError) -> Part {
    Part::Read {
        kept: 0,
        failures: vec![error.message.clone()],
    }
}

/// Runs `read`, which reads the copies or the installations of this workstation, when `declared`
/// (whose each is, and on which machine) has any the window would read: one on this workstation, of
/// anything but an archived application.
fn read_local<'a>(
    inventory: &Inventory,
    computer: &Computer,
    declared: impl Iterator<Item = (&'a Subject, &'a str)>,
    read: impl FnOnce() -> Result<(usize, Vec<local_copies::readings::ReadFailure>), ApiError>,
) -> Part {
    let machines: Vec<&str> = declared
        .filter(|(subject, _)| !inventory.archived(subject))
        .map(|(_, machine)| machine)
        .collect();
    if machines.is_empty() {
        return Part::Nothing;
    }
    let this = computer.resolve(&inventory.resources);
    let Some(machine) = this.resource_id else {
        return Part::NotRead(format!(
            "DevHQ does not know which workstation this computer is: {}",
            this.message.unwrap_or_default()
        ));
    };
    if !machines.contains(&machine.as_str()) {
        return Part::Nothing;
    }
    match read() {
        Ok((kept, failures)) => Part::Read {
            kept,
            failures: failures
                .into_iter()
                .map(|failure| format!("{}: {}", failure.path, failure.message))
                .collect(),
        },
        Err(error) => broken(&error),
    }
}

fn read_github<F: github::Fetch>(
    database: &Path,
    client: impl FnOnce() -> Result<Option<F>, ApiError>,
) -> Part {
    let targets = match github::readings::targets(database, None) {
        Ok(targets) if targets.is_empty() => return Part::Nothing,
        Ok(targets) => targets,
        Err(error) => return broken(&error),
    };
    let client = match client() {
        Ok(Some(client)) => client,
        Ok(None) => {
            return Part::NotRead(
                "No GitHub token is kept: save one in Settings to read GitHub.".into(),
            )
        }
        Err(error) => return broken(&error),
    };
    let read = tauri::async_runtime::block_on(github::readings::read_github(
        database,
        &client,
        targets,
        &Actor::Person,
    ));
    match read {
        Ok(read) => Part::Read {
            kept: read.readings.len(),
            failures: read
                .failures
                .into_iter()
                .map(|failure| format!("{}: {}", failure.repository, failure.message))
                .collect(),
        },
        Err(error) => broken(&error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::tests::{shop, Invented};
    use crate::inventory::tests::writer;
    use crate::inventory::{
        list, save_application, save_resource, Application, ApplicationInput, ResourceInput,
    };
    use crate::local_copies::tests::{folder, git, path_text};
    use crate::references::ReferenceInput;
    use std::path::PathBuf;

    /// An inventory in a folder of its own, with a workstation that this computer is, and the
    /// confined readers of the test executable.
    struct World {
        folder: PathBuf,
        database: PathBuf,
        computer: Computer,
        machine: String,
    }

    impl World {
        fn new() -> Self {
            let folder = folder("read-once");
            let database = folder.join("inventory.sqlite3");
            inventory::start(&database).unwrap();
            let machine = save_resource(
                &database,
                ResourceInput {
                    id: None,
                    name: "Laptop".into(),
                    kind: "workstation".into(),
                    description: String::new(),
                    operating_system: String::new(),
                    references: vec![],
                },
            )
            .unwrap()
            .id;
            let computer = Computer {
                local: folder.join("local"),
                fingerprint: Some("read-once-test".into()),
            };
            computer
                .choose(&list(&database).unwrap().resources, Some(&machine))
                .unwrap();
            Self {
                folder,
                database,
                computer,
                machine,
            }
        }

        /// Declares an application with a copy, an installation and a repository on GitHub.
        fn declare(&self, name: &str, lifecycle: &str) -> Application {
            let copy = self.folder.join(format!("{name}-copy"));
            std::fs::create_dir(&copy).unwrap();
            git(&copy, &["init", "-q", "-b", "main"]);
            git(&copy, &["commit", "-q", "--allow-empty", "-m", "First"]);
            let installed = self.folder.join(format!("{name}.exe"));
            std::fs::write(&installed, installations::tests::executable("1.2.0")).unwrap();
            let reference = |kind: &str, target: String, machine: bool| ReferenceInput {
                id: None,
                kind: kind.into(),
                target,
                label: None,
                machine_id: machine.then(|| self.machine.clone()),
            };
            save_application(
                &self.database,
                ApplicationInput {
                    id: None,
                    name: name.into(),
                    description: String::new(),
                    lifecycle: lifecycle.into(),
                    version: None,
                    components: vec![],
                    references: vec![
                        reference("local_copy", path_text(&copy), true),
                        reference("installation", path_text(&installed), true),
                        reference(
                            "repository",
                            "https://github.com/ana-ruiz/shop".into(),
                            false,
                        ),
                    ],
                },
            )
            .unwrap()
        }

        fn run(&self, client: Option<Invented>) -> Result<Outcome, ApiError> {
            read_once(
                &self.database,
                None,
                &self.computer,
                &local_copies::tests::test_reader("confined", &[]),
                &installations::tests::test_reader("confined"),
                || Ok(client),
            )
        }

        /// How many readings of each kind the inventory holds.
        fn kept(&self) -> [i64; 3] {
            let db = rusqlite::Connection::open(&self.database).unwrap();
            ["copy_readings", "installation_readings", "github_readings"].map(|table| {
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
            })
        }
    }

    fn one() -> Part {
        Part::Read {
            kept: 1,
            failures: vec![],
        }
    }

    #[test]
    fn reads_once_what_the_window_reads_when_it_opens() {
        let world = World::new();
        world.declare("Shop", "production");
        world.declare("Old", "archived");
        let outcome = world.run(Some(shop())).unwrap();
        assert_eq!(
            outcome,
            Outcome::Read {
                copies: one(),
                installations: one(),
                github: one(),
            }
        );
        assert_eq!(world.kept(), [1, 1, 1], "nothing of the archived one");
        // Kept as the window's own: asked by nobody else.
        let snapshot = list(&world.database).unwrap();
        let newest = snapshot
            .local_copies
            .iter()
            .find_map(|copy| copy.latest.as_ref())
            .unwrap();
        assert_eq!(newest.agent, None);
        assert_eq!(report(Ok(outcome)).0, 0);
        // A second run adds its readings; it never rewrites the first ones.
        world.run(Some(shop())).unwrap();
        assert_eq!(world.kept(), [2, 2, 2]);
    }

    #[test]
    fn reads_nothing_while_a_window_is_open() {
        let world = World::new();
        world.declare("Shop", "production");
        let window = window_lock::WindowLock::hold(&world.database).unwrap();
        assert_eq!(world.run(Some(shop())).unwrap(), Outcome::WindowOpen);
        assert_eq!(world.kept(), [0, 0, 0]);
        assert_eq!(report(Ok(Outcome::WindowOpen)).0, 0);
        drop(window);
        world.run(Some(shop())).unwrap();
        assert_eq!(world.kept(), [1, 1, 1]);
    }

    /// Not being able to ask is not «no window».
    #[test]
    fn reads_nothing_when_nobody_can_say_whether_a_window_is_open() {
        let world = World::new();
        world.declare("Shop", "production");
        // A folder where the lock's file goes: it opens on Unix and cannot be locked as a file on
        // Windows; where the system does answer, the run goes on, and there is nothing to check.
        std::fs::create_dir(window_lock::lock_path(&world.database)).unwrap();
        if window_lock::window_open(&world.database).is_none() {
            assert_eq!(world.run(Some(shop())).unwrap_err().code, "read_error");
            assert_eq!(world.kept(), [0, 0, 0]);
        }
    }

    /// What the person has not set up is said, and is not a failure; the rest is read.
    #[test]
    fn without_a_workstation_or_a_token_it_says_so_and_reads_the_rest() {
        let mut world = World::new();
        assert_eq!(
            world.run(None).unwrap(),
            Outcome::Read {
                copies: Part::Nothing,
                installations: Part::Nothing,
                github: Part::Nothing,
            },
            "an inventory that names nothing"
        );
        world.declare("Shop", "production");
        world.computer.fingerprint = Some("another computer".into());
        let outcome = world.run(None).unwrap();
        let Outcome::Read {
            copies: Part::NotRead(copies),
            installations: Part::NotRead(_),
            github: Part::NotRead(github),
        } = &outcome
        else {
            panic!("{outcome:?}")
        };
        assert!(copies.contains("which workstation"), "{copies}");
        assert!(github.contains("token"), "{github}");
        let (code, lines) = report(Ok(outcome));
        assert_eq!((code, lines.len()), (0, 3), "{lines:?}");
        world.run(Some(shop())).unwrap();
        assert_eq!(world.kept(), [0, 0, 1]);
    }

    /// A reader that fails is DevHQ's failure: it is said, the exit code carries it, and the others
    /// go on.
    #[test]
    fn a_failure_reaches_the_exit_code_and_stops_nothing_else() {
        let world = World::new();
        world.declare("Shop", "production");
        let outcome = read_once(
            &world.database,
            None,
            &world.computer,
            &local_copies::tests::test_reader("garbage", &[]),
            &installations::tests::test_reader("confined"),
            || Ok(Some(shop())),
        )
        .unwrap();
        assert_eq!(world.kept(), [0, 1, 1]);
        let (code, lines) = report(Ok(outcome));
        assert_eq!(code, 1);
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("Local copies: failed: ")),
            "{lines:?}"
        );
    }

    /// Never the one to create, upgrade or recover an inventory.
    #[test]
    fn refuses_an_inventory_that_is_missing_or_needs_recovering() {
        let world = World::new();
        world.declare("Shop", "production");
        let missing = World {
            database: world.folder.join("nothing.sqlite3"),
            folder: world.folder.clone(),
            computer: world.computer.clone(),
            machine: world.machine.clone(),
        };
        let refused = missing.run(Some(shop()));
        assert_eq!(report(refused).0, 1);
        assert!(!missing.database.exists());
        // A window that was killed with a change in the log.
        drop(writer(&world.database, "log"));
        let log = inventory::beside(&world.database, "-wal");
        let before = std::fs::read(&log).unwrap();
        assert_eq!(world.run(Some(shop())).unwrap_err().code, "needs_recovery");
        assert_eq!(std::fs::read(&log).unwrap(), before);
    }

    /// An agent's gate that reads while the readings are kept, and closes last, would leave their
    /// log with nothing holding it, which every gate refuses: the run empties it before it ends.
    #[test]
    fn leaves_the_inventory_readable_by_a_gate_that_was_reading_meanwhile() {
        let world = World::new();
        world.declare("Shop", "production");
        let release = world.folder.join("release");
        // It reads through the log that another process held when it came, and goes on holding it
        // when that process is gone.
        let other = writer(&world.database, "connection");
        let reader = inventory::tests::reader(&world.database, &release, "connection");
        drop(other);
        world.run(Some(shop())).unwrap();
        std::fs::write(&release, "").unwrap();
        assert!(reader.finished());
        let readings = inventory::read_as_found(&world.database, |db| {
            Ok(inventory::list_from(db)?.local_copies.len())
        });
        assert_eq!(readings.unwrap(), 1);
    }

    #[test]
    fn asked_wrongly_it_does_nothing() {
        assert_eq!(main(["--all".to_owned()].into_iter()), 2);
    }
}
