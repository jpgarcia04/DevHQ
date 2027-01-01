//! `devhq --export-copy <folder>`: a verified copy of the inventory to send to another machine, made
//! without a window by a process that ends when it is done (`docs/copia-para-servidor.md`).
//!
//! It is «Back up now»'s copy (`VACUUM INTO`, read back with `quick_check` and its schema version,
//! forced to disk) with three differences:
//!
//! - It is not history but something to send: it keeps one fixed name (`NAME`) and replaces the copy
//!   made before it, in one step, so that whoever reads that name finds either the previous copy or
//!   the new one, whole. Any failure before that step leaves the previous copy as it was.
//! - It goes to a folder the person names, never to DevHQ's data folder, and only on this computer's
//!   disks: DevHQ opens no network and does not know where the copy goes next.
//! - It takes the inventory as it finds it (`inventory::read_as_found`, the agent gate's read): it
//!   never creates, upgrades or recovers one, and refuses what would need it.
//!
//! The copy holds the whole inventory: names, paths, repositories and notes. Nothing of
//! `this-workstation.json` or of the GitHub token goes in it.

use crate::backup::{verify, BackupCounts};
use crate::inventory::{self, ApiError};
use crate::{identity, location, this_computer};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The copy's name in the folder it is made in. Not `inventory.sqlite3`: nobody should take it for
/// the inventory, nor put it in its place by copying a folder over another.
pub(crate) const NAME: &str = "devhq-copy.sqlite3";

/// How long it tries to put the new copy in place while the system refuses. On Windows a file
/// somebody has open is not replaced, and a gate reading the previous copy, or an antivirus looking
/// at it, lets go within moments.
const PATIENCE: Duration = Duration::from_secs(10);

/// An exported copy, as it was verified once written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Exported {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub counts: BackupCounts,
}

/// Runs `devhq --export-copy` with the arguments after it, and returns the process's exit code: 0
/// once the new copy has its name, 1 when it was not made, 2 when it was asked wrongly. The
/// installed executable has no console, so a scheduled task sees the code alone.
pub fn main(mut args: impl Iterator<Item = String>) -> i32 {
    let (Some(folder), None) = (args.next(), args.next()) else {
        let _ = writeln!(
            std::io::stderr(),
            "devhq --export-copy: name one folder\nusage: devhq --export-copy <folder>"
        );
        return 2;
    };
    let exported = match identity::database() {
        Some(database) => export(
            &database,
            identity::previous_database().as_deref(),
            Path::new(&folder),
        ),
        None => Err(failed(
            "The system names no home folder, where DevHQ keeps its data.",
        )),
    };
    match exported {
        Ok(copy) => {
            let _ = writeln!(
                std::io::stdout(),
                "Copied and verified: {} ({} bytes, {} applications, {} resources).",
                copy.path.display(),
                copy.size_bytes,
                copy.counts.applications,
                copy.counts.resources
            );
            0
        }
        Err(error) => {
            let _ = writeln!(
                std::io::stderr(),
                "devhq --export-copy: {} ({})",
                error.message,
                error.code
            );
            1
        }
    }
}

fn failed(message: impl Into<String>) -> ApiError {
    ApiError {
        code: "export_error",
        message: message.into(),
    }
}

/// Copies the inventory at `database` into `folder` as `NAME`, in place of the copy there, given
/// where DevHQ kept it before (`previous`).
pub(crate) fn export(
    database: &Path,
    previous: Option<&Path>,
    folder: &Path,
) -> Result<Exported, ApiError> {
    export_with(database, previous, folder, |_| Ok(()))
}

/// `export`, running `damage` on the new copy once it is written: tests use it to break the copy.
fn export_with(
    database: &Path,
    previous: Option<&Path>,
    folder: &Path,
    damage: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<Exported, ApiError> {
    location::refuse_to_create(database, previous.and_then(location::previous_at).as_ref())?;
    let folder = destination(database, folder)?;
    let target = folder.join(NAME);
    let unwritten = |error: std::io::Error| {
        failed(format!(
            "DevHQ could not write in {}: {error}. Nothing was copied.",
            folder.display()
        ))
    };
    // One export at a time in a folder. The lock goes with the process, however it ends, so
    // whoever holds it knows that a `.partial` there is one that a stopped export left behind.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join(format!("{NAME}.lock")))
        .map_err(unwritten)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(failed(format!(
                "Another DevHQ is making a copy in {}. Nothing was copied.",
                folder.display()
            )))
        }
        Err(TryLockError::Error(error)) => return Err(unwritten(error)),
    }
    replaceable(&target)?;
    let partial = folder.join(format!("{NAME}.partial"));
    let made = copy(database, &partial, damage)
        .and_then(|counts| {
            let size_bytes = std::fs::metadata(&partial).map_err(unwritten)?.len();
            Ok((counts, size_bytes))
        })
        .and_then(|made| {
            replace(&partial, &target).map_err(|error| {
                failed(format!(
                    "The new copy was made, but the system did not let it replace {}: {error}. The copy that was there stays as it was.",
                    target.display()
                ))
            })?;
            Ok(made)
        });
    let (counts, size_bytes) = match made {
        Ok(made) => made,
        Err(error) => {
            let _ = remove(&partial);
            return Err(error);
        }
    };
    // The name too, where the system can confirm it (see `backup::names_on_disk`).
    #[cfg(unix)]
    File::open(&folder)
        .and_then(|folder| folder.sync_all())
        .map_err(|error| {
            failed(format!(
                "The copy {} is complete and verified, but the system did not confirm that its name reached the disk ({error}), so a power cut could still lose it.",
                target.display()
            ))
        })?;
    Ok(Exported {
        path: target,
        size_bytes,
        counts,
    })
}

/// `folder` as the system names it, if DevHQ may leave its copy there: a folder that is there, on
/// this computer's disks, and neither DevHQ's data folder nor inside it, whatever links lead to it.
/// It creates none: a folder that is missing is a drive that is not plugged in, or a typing mistake.
fn destination(database: &Path, folder: &Path) -> Result<PathBuf, ApiError> {
    if let Some(why) = this_computer::refusal(folder) {
        return Err(failed(format!(
            "DevHQ does not leave its copy in {}. {why}",
            folder.display()
        )));
    }
    let real = std::fs::canonicalize(folder).map_err(|error| {
        failed(format!(
            "The folder {} cannot be used: {error}. Nothing was copied.",
            folder.display()
        ))
    })?;
    if !real.is_dir() {
        return Err(failed(format!(
            "{} is not a folder. Nothing was copied.",
            folder.display()
        )));
    }
    // The folder that holds the inventory, and the one where the system really keeps the file, if
    // a link leads there.
    let homes = [
        Some(database.to_owned()),
        std::fs::canonicalize(database).ok(),
    ];
    for home in homes.iter().flatten().filter_map(|file| file.parent()) {
        if std::fs::canonicalize(home).is_ok_and(|home| real.starts_with(home)) {
            return Err(failed(format!(
                "{} is DevHQ's data folder, or is inside it: a copy to send goes somewhere else. Nothing was copied.",
                folder.display()
            )));
        }
    }
    // Without Windows' verbatim prefix, which SQLite and people read badly.
    Ok(PathBuf::from(inventory::plain(&real)))
}

/// Ok when the new copy may take `target`'s name: nothing is there, or a file, and none of the files
/// SQLite pairs with a database by name alone, which it would apply to the new copy.
fn replaceable(target: &Path) -> Result<(), ApiError> {
    let unknown = |error: std::io::Error| {
        failed(format!(
            "DevHQ could not look at {}: {error}. Nothing was copied.",
            target.display()
        ))
    };
    match std::fs::symlink_metadata(target) {
        Ok(found) if !found.is_file() => {
            return Err(failed(format!(
                "{} is not a file DevHQ can replace. Nothing was copied.",
                target.display()
            )))
        }
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(unknown(error)),
        _ => {}
    }
    let beside = inventory::leftovers(target).map_err(unknown)?;
    if let Some(file) = beside.first() {
        return Err(failed(format!(
            "{} is there: some program opened the previous copy to write, and SQLite would apply that file to the new one. Close that program, or remove the file. Nothing was copied.",
            file.display()
        )));
    }
    Ok(())
}

/// Writes the inventory at `database` into `partial`, reads it back and forces it to disk.
fn copy(
    database: &Path,
    partial: &Path,
    damage: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<BackupCounts, ApiError> {
    let text = partial.to_str().ok_or_else(|| {
        failed("The folder's path is not valid Unicode, which SQLite needs. Nothing was copied.")
    })?;
    // `read_as_found` reads again when the files changed under it, and then what it copied before
    // does not count: each time starts on a file of its own.
    inventory::read_as_found(database, |db| {
        remove(partial)
            .and_then(|()| File::options().write(true).create_new(true).open(partial))
            .map_err(|error| {
                failed(format!(
                    "DevHQ could not start the copy {}: {error}.",
                    partial.display()
                ))
            })?;
        db.execute("VACUUM INTO ?1", [text])
            .map_err(|error| failed(format!("Copying the inventory failed: {error}.")))?;
        Ok(())
    })?;
    damage(partial).map_err(|error| failed(error.to_string()))?;
    let (_, _, counts) = verify(partial).map_err(failed)?;
    // Windows flushes only through a handle that can write.
    File::options()
        .write(true)
        .open(partial)
        .and_then(|file| file.sync_all())
        .map_err(|error| failed(format!("Writing the copy to disk failed: {error}.")))?;
    Ok(counts)
}

/// Removes the file at `path`, if it is there.
fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Gives `partial` the name `target`, in place of the file that has it, in one step, trying again
/// for `PATIENCE` while the system refuses because something has that file open.
fn replace(partial: &Path, target: &Path) -> std::io::Result<()> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match std::fs::rename(partial, target) {
            Err(_) if cfg!(windows) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::tests::{
        disposable, dump, linked_folder, remove_linked, resolved_temp_dir, writer,
    };
    use crate::inventory::{save_resource, ResourceInput, SCHEMA_VERSION};
    use rusqlite::{Connection, OpenFlags};
    use serde_json::{json, Value};

    /// An inventory with one resource, in a data folder of its own, and a folder beside it for
    /// the copies.
    struct World {
        database: PathBuf,
        out: PathBuf,
    }

    impl World {
        fn new() -> Self {
            let root = disposable(
                resolved_temp_dir().join(format!("devhq-export-test-{}", uuid::Uuid::new_v4())),
            );
            let (data, out) = (root.join("data"), root.join("out"));
            std::fs::create_dir_all(&data).unwrap();
            std::fs::create_dir(&out).unwrap();
            let database = data.join("inventory.sqlite3");
            inventory::start(&database).unwrap();
            let world = Self { database, out };
            world.add("Host");
            world
        }

        fn add(&self, name: &str) {
            save_resource(
                &self.database,
                ResourceInput {
                    id: None,
                    name: name.into(),
                    kind: "server".into(),
                    description: String::new(),
                    operating_system: String::new(),
                    references: vec![],
                },
            )
            .unwrap();
        }

        fn export(&self) -> Result<Exported, ApiError> {
            export(&self.database, None, &self.out)
        }

        fn copy(&self) -> PathBuf {
            self.out.join(NAME)
        }

        /// The names in the copies' folder, without the lock's.
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.out)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .filter(|name| name != "devhq-copy.sqlite3.lock")
                .collect();
            names.sort();
            names
        }
    }

    fn readonly(path: &Path) -> Connection {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
    }

    /// Every row of every table, by table.
    fn rows(db: &Connection) -> Vec<(String, Vec<String>)> {
        let tables: Vec<String> = db
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        tables
            .into_iter()
            .map(|table| {
                let rows = dump(db, &table);
                (table, rows)
            })
            .collect()
    }

    /// What the agent gate answers over the inventory at `database`, as a server runs it.
    fn gate(database: &Path, tool: &str) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": {} } });
        let mut output = Vec::new();
        crate::gate::serve(
            database,
            None,
            Some("read"),
            crate::workstation::Computer {
                local: database.parent().unwrap().join("local"),
                fingerprint: Some("server".into()),
            },
            format!("{request}\n").as_bytes(),
            &mut output,
        )
        .unwrap();
        serde_json::from_slice(&output).unwrap()
    }

    /// As while a window is open: the latest change is only in the log another process holds.
    #[test]
    fn a_copy_holds_every_row_even_what_an_open_window_still_has_in_the_log() {
        let world = World::new();
        let window = writer(&world.database, "log");
        let copy = world.export().unwrap();
        assert_eq!(copy.path, world.copy());
        assert_eq!(copy.counts.resources, 2);
        assert_eq!(world.names(), [NAME], "one file, and no .partial");
        let exported = readonly(&world.copy());
        let version: i64 = exported
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let mode: String = exported
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "delete", "complete by itself");
        assert_eq!(rows(&exported), rows(&readonly(&world.database)));
        drop(window);
    }

    /// With the window closed: it reads the file alone, and leaves it, and what is beside it, as
    /// they were. The next copy takes the previous one's place.
    #[test]
    fn a_copy_changes_nothing_of_the_inventory_and_replaces_the_previous_one() {
        let world = World::new();
        let listed = |folder: &Path| {
            let mut files: Vec<_> = std::fs::read_dir(folder)
                .unwrap()
                .map(|entry| {
                    let path = entry.unwrap().path();
                    let content = inventory::content(&path).unwrap();
                    (path, content)
                })
                .collect();
            files.sort();
            files
        };
        let data = world.database.parent().unwrap();
        let before = listed(data);
        assert_eq!(world.export().unwrap().counts.resources, 1);
        assert_eq!(listed(data), before);
        world.add("Second");
        assert_eq!(world.export().unwrap().counts.resources, 2);
        assert_eq!(world.names(), [NAME]);
        assert_eq!(
            rows(&readonly(&world.copy())),
            rows(&readonly(&world.database))
        );
    }

    #[test]
    fn the_gate_serves_a_copy_as_it_serves_the_inventory() {
        let world = World::new();
        crate::access::set_agent_access(&world.database, "maintain").unwrap();
        world.export().unwrap();
        let (from_copy, from_inventory) = (
            gate(&world.copy(), "list_systems"),
            gate(&world.database, "list_systems"),
        );
        assert_eq!(
            from_copy["result"]["structuredContent"]["resources"],
            from_inventory["result"]["structuredContent"]["resources"]
        );
        let systems = &from_copy["result"]["structuredContent"]["resources"];
        assert!(systems.to_string().contains("Host"), "{from_copy}");
        // Serving it left nothing beside it, so the next copy finds the folder as it expects.
        assert_eq!(world.names(), [NAME]);
        world.export().unwrap();
    }

    #[test]
    fn a_copy_that_fails_leaves_the_previous_one_as_it_was() {
        let world = World::new();
        world.export().unwrap();
        let before = std::fs::read(world.copy()).unwrap();
        world.add("Second");
        let damaged = export_with(&world.database, None, &world.out, |copy| {
            let mut bytes = std::fs::read(copy)?;
            let middle = bytes.len() / 2;
            bytes[middle..].fill(0xAA);
            std::fs::write(copy, bytes)
        })
        .unwrap_err();
        assert_eq!(damaged.code, "export_error");
        assert_eq!(std::fs::read(world.copy()).unwrap(), before);
        assert_eq!(world.names(), [NAME], "the damaged copy is gone");
    }

    /// Stopped halfway (killed, the computer turned off), an export leaves its `.partial`: the next
    /// one starts over on it. One still in progress is left alone.
    #[test]
    fn a_copy_left_halfway_does_not_stop_the_next_one() {
        let world = World::new();
        let partial = world.out.join("devhq-copy.sqlite3.partial");
        std::fs::write(&partial, "half a copy").unwrap();
        let other = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(world.out.join("devhq-copy.sqlite3.lock"))
            .unwrap();
        other.lock().unwrap();
        let busy = world.export().unwrap_err();
        assert!(busy.message.contains("Another DevHQ"), "{}", busy.message);
        assert_eq!(std::fs::read(&partial).unwrap(), b"half a copy");
        drop(other);
        world.export().unwrap();
        assert_eq!(world.names(), [NAME]);
    }

    #[test]
    fn a_copy_never_goes_into_the_data_folder_nor_over_anything_but_a_file() {
        let world = World::new();
        let data = world.database.parent().unwrap();
        let inside = data.join("backups");
        std::fs::create_dir(&inside).unwrap();
        for folder in [data, &inside] {
            let refused = export(&world.database, None, folder).unwrap_err();
            assert!(
                refused.message.contains("data folder"),
                "{}",
                refused.message
            );
        }
        for folder in ["", "out", "https://copies.example/", r"\\server\copies"] {
            let refused = export(&world.database, None, Path::new(folder)).unwrap_err();
            assert!(
                refused.message.contains("does not leave its copy"),
                "{folder}: {}",
                refused.message
            );
        }
        let missing = world.out.join("unplugged");
        assert!(export(&world.database, None, &missing).is_err());
        assert!(!missing.exists(), "it creates no folder");
        assert!(export(&world.database, None, &world.database).is_err());
        assert!(world.names().is_empty());

        std::fs::create_dir(world.copy()).unwrap();
        assert!(world.export().is_err());
        std::fs::remove_dir(world.copy()).unwrap();
        let log = world.out.join("devhq-copy.sqlite3-wal");
        std::fs::write(&log, "another database's log").unwrap();
        let refused = world.export().unwrap_err();
        assert!(refused.message.contains("-wal"), "{}", refused.message);
        assert!(log.exists());
        assert!(!world.copy().exists());
    }

    /// A link that leads to the data folder is the data folder.
    #[test]
    fn a_link_to_the_data_folder_is_refused_too() {
        let linked = linked_folder();
        let (real, link) = linked.clone();
        let database = real.join("inventory.sqlite3");
        inventory::start(&database).unwrap();
        // Asked for through the link and exported to the real folder, and the other way round.
        for (database, folder) in [(link.join("inventory.sqlite3"), &real), (database, &link)] {
            let refused = export(&database, None, folder).unwrap_err();
            assert!(
                refused.message.contains("data folder"),
                "{}",
                refused.message
            );
        }
        remove_linked(linked);
    }

    /// It takes the inventory as it is: a missing, an older or a half-written one is refused, and
    /// left as it was.
    #[test]
    fn a_copy_never_creates_upgrades_or_recovers_an_inventory() {
        let world = World::new();
        let data = world.database.parent().unwrap().to_owned();
        let missing = data.join("nothing.sqlite3");
        assert!(export(&missing, None, &world.out).is_err());
        assert!(!missing.exists());

        // Still at the previous location: the message sends the person to move it.
        let waiting = export(&missing, Some(&world.database), &world.out).unwrap_err();
        assert_eq!(waiting.code, "move_pending");

        // Killed with a change in the log: only the window's start recovers it.
        let mut window = Some(writer(&world.database, "log"));
        drop(window.take());
        let log = inventory::beside(&world.database, "-wal");
        let before = std::fs::read(&log).unwrap();
        assert_eq!(world.export().unwrap_err().code, "needs_recovery");
        assert_eq!(std::fs::read(&log).unwrap(), before);
        inventory::start(&world.database).unwrap();

        Connection::open(&world.database)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION - 1)
            .unwrap();
        assert_eq!(world.export().unwrap_err().code, "schema_outdated");
        assert!(world.names().is_empty());
    }

    #[test]
    fn asked_wrongly_it_does_nothing() {
        for args in [vec![], vec!["/tmp", "/other"]] {
            assert_eq!(main(args.into_iter().map(String::from)), 2);
        }
    }
}
