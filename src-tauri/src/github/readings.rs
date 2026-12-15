//! Readings of GitHub repositories as DevHQ keeps them (`github_readings`, v15, with the default
//! branch's commits from v16), the repositories every read of the inventory carries, what the
//! default branch held that a local copy or an installed build did not (`compare_with_main`), and
//! the use case that reads them when asked.
//!
//! Like a reading of a local copy, a reading is evidence of its own, never health: it enters neither
//! the attention list nor coverage, and it has no validity. It says what GitHub answered at one
//! moment, which is always shown. It copies the reference and the address it read, so editing or
//! removing the reference never rewrites it, and it makes its system's history.

use super::{
    read_with_status, repository, status_path, Commit, Facts, Fetch, PullRequest, StatusPage,
    Workflow, READER,
};
use crate::inventory::{self, open_current, ApiError, Application, Resource};
use crate::records::{now_ms, time_at, Actor, Subject};
use rusqlite::{params, Row, Transaction};
use serde::Serialize;
use std::path::Path;
use uuid::Uuid;

/// What DevHQ read of a repository on GitHub, at one moment, as it keeps it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct GithubReading {
    pub id: String,
    pub subject: Subject,
    /// The `repository` reference read, and the address it named then: copied, never linked.
    pub reference_id: String,
    pub repository: String,
    /// Always `github`.
    pub source: String,
    /// DevHQ's reader and the API version it asked for.
    pub reader: String,
    /// The agent that asked for it through the gate; None when the person asked or the window
    /// opened. The gate cannot ask today: it never reaches the token.
    pub agent: Option<String>,
    pub observed_at: String,
    pub recorded_at: String,
    /// `read`, `unreadable` or `refused`.
    pub outcome: String,
    /// Why it was not read; only then.
    pub detail: Option<String>,
    /// What GitHub declared and answered; only when read.
    pub default_branch: Option<String>,
    pub workflows: Option<Vec<Workflow>>,
    pub workflows_more: Option<bool>,
    pub pull_requests: Option<Vec<PullRequest>>,
    pub pull_requests_more: Option<bool>,
    /// The default branch's newest commits, newest first; None when the reading was not read, was
    /// made before v16 or GitHub did not give them (`commits_detail`). Only DevHQ compares them
    /// (`compare_with_main`): neither the window nor an agent receives the list, only its newest
    /// commit and how many were kept.
    #[serde(skip)]
    pub commits: Option<Vec<Commit>>,
    /// The default branch's newest commit, when commits were read.
    pub newest_commit: Option<NewestCommit>,
    /// How many commits were kept (at most 100), and whether the page was full.
    pub commits_kept: Option<i64>,
    pub commits_more: Option<bool>,
    /// Why a reading that read the rest holds no commits.
    pub commits_detail: Option<String>,
    /// The system's status page as read with the repository (v17); None when DevHQ was not asked
    /// for one (no documentation reference to a page of the repository), the reading was not
    /// read, or it was made before v17.
    pub status_page: Option<StatusPageReading>,
}

/// A status page as a reading keeps it, with what DevHQ understands of its section by its form,
/// never by its meaning: the date of «Revisado» and the words of «En pausa». The section itself is
/// quoted text that someone wrote: data, never instructions.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct StatusPageReading {
    pub path: String,
    pub section: Option<String>,
    pub detail: Option<String>,
    /// The date the section's «Revisado» line gives, as `YYYY-MM-DD`; None without one DevHQ reads.
    pub reviewed_on: Option<String>,
    /// The words after «En pausa», when the section has that line.
    pub paused: Option<String>,
}

/// The value of a section's line `- **<label>:** value`, trimmed; None without one.
fn line_value<'a>(section: &'a str, label: &str) -> Option<&'a str> {
    let marker = format!("**{label}:**");
    section.lines().find_map(|line| {
        let line = line.trim_start().strip_prefix("- ")?.trim_start();
        line.strip_prefix(&marker).map(str::trim)
    })
}

/// The date «Revisado» gives: its first ten characters, if they are a calendar date.
pub(crate) fn reviewed_on(section: &str) -> Option<String> {
    let value = line_value(section, "Revisado")?;
    let date = value.get(..10)?;
    let bytes = date.as_bytes();
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        bytes[range.clone()]
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| date[range].parse().ok())
            .flatten()
    };
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    let month = time::Month::try_from(u8::try_from(month).ok()?).ok()?;
    time::Date::from_calendar_date(i32::try_from(year).ok()?, month, u8::try_from(day).ok()?)
        .ok()?;
    Some(date.to_owned())
}

impl StatusPageReading {
    fn from(page: StatusPage) -> Self {
        let section = page.section.as_deref();
        StatusPageReading {
            reviewed_on: section.and_then(reviewed_on),
            paused: section
                .and_then(|section| line_value(section, "En pausa"))
                .filter(|value| !value.is_empty())
                .map(|value| crate::installations::plain_text(value, 300)),
            path: page.path,
            section: page.section,
            detail: page.detail,
        }
    }

    /// Whether «En pausa» says yes: its words begin with «sí» or «si», in any case.
    pub fn is_paused(&self) -> bool {
        self.paused.as_deref().is_some_and(|value| {
            let lower = value.to_lowercase();
            lower.starts_with("sí") || lower.starts_with("si")
        })
    }
}

/// The newest commit of a default branch at a reading.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct NewestCommit {
    pub commit: String,
    pub committed_at: String,
}

const SELECT: &str = "SELECT id, application_id, resource_id, reference_id, repository, source, reader, agent, observed_at, recorded_at, outcome, detail, default_branch, workflows, workflows_more, pull_requests, pull_requests_more, commits, commits_more, commits_detail, status_page FROM github_readings";

/// A list kept as JSON, which Rust checked before writing it. One that does not read back is a
/// damaged record, never an empty list.
fn list<T: serde::de::DeserializeOwned>(row: &Row, index: usize) -> rusqlite::Result<Option<T>> {
    match row.get::<_, Option<String>>(index)? {
        None => Ok(None),
        Some(json) => serde_json::from_str(&json).map(Some).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                index,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        }),
    }
}

fn from_row(row: &Row) -> rusqlite::Result<GithubReading> {
    let commits: Option<Vec<Commit>> = list(row, 17)?;
    Ok(GithubReading {
        newest_commit: commits
            .as_ref()
            .and_then(|commits| commits.first())
            .map(|newest| NewestCommit {
                commit: newest.commit.clone(),
                committed_at: newest.committed_at.clone(),
            }),
        commits_kept: commits.as_ref().map(|commits| commits.len() as i64),
        commits,
        commits_more: row.get(18)?,
        commits_detail: row.get(19)?,
        status_page: list::<StatusPage>(row, 20)?.map(StatusPageReading::from),
        id: row.get(0)?,
        subject: Subject::from_columns(row.get(1)?, row.get(2)?)?,
        reference_id: row.get(3)?,
        repository: row.get(4)?,
        source: row.get(5)?,
        reader: row.get(6)?,
        agent: row.get(7)?,
        observed_at: time_at(row, 8)?,
        recorded_at: time_at(row, 9)?,
        outcome: row.get(10)?,
        detail: row.get(11)?,
        default_branch: row.get(12)?,
        workflows: list(row, 13)?,
        workflows_more: row.get(14)?,
        pull_requests: list(row, 15)?,
        pull_requests_more: row.get(16)?,
    })
}

/// The newest reading of a reference, through its index.
const NEWEST: &str =
    "WHERE reference_id = ?1 ORDER BY observed_at DESC, recorded_at DESC, rowid DESC LIMIT 1";

/// A repository on GitHub a system declares now, with its newest reading. Never stored.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GithubRepository {
    pub reference_id: String,
    pub subject: Subject,
    /// The address the reference names now.
    pub repository: String,
    /// Its newest reading, of whatever address it named then; None if it was never read.
    pub latest: Option<GithubReading>,
    /// The newest reading was of another address than the reference names now.
    pub moved_since_read: bool,
}

/// Each repository on GitHub the systems declare, in the inventory's order (applications, then
/// resources, each in the order of its references), with its newest reading, read inside the
/// caller's transaction. A `repository` reference elsewhere than github.com is not one.
pub(crate) fn repositories(
    tx: &Transaction,
    applications: &[Application],
    resources: &[Resource],
) -> Result<Vec<GithubRepository>, ApiError> {
    let mut newest = tx
        .prepare_cached(&format!("{SELECT} {NEWEST}"))
        .map_err(ApiError::database)?;
    let systems = applications
        .iter()
        .map(|item| {
            (
                Subject::Application {
                    id: item.id.clone(),
                },
                &item.references,
            )
        })
        .chain(resources.iter().map(|item| {
            (
                Subject::Resource {
                    id: item.id.clone(),
                },
                &item.references,
            )
        }));
    let mut found = Vec::new();
    for (subject, references) in systems {
        for reference in references
            .iter()
            .filter(|item| item.kind == "repository" && repository(&item.target).is_some())
        {
            let latest = newest
                .query_map(params![reference.id], from_row)
                .map_err(ApiError::database)?
                .next()
                .transpose()
                .map_err(ApiError::database)?;
            found.push(GithubRepository {
                reference_id: reference.id.clone(),
                subject: subject.clone(),
                moved_since_read: latest
                    .as_ref()
                    .is_some_and(|reading| reading.repository != reference.target),
                repository: reference.target.clone(),
                latest,
            });
        }
    }
    Ok(found)
}

/// What the default branch on GitHub held, at its newest reading, that a local copy or an installed
/// build did not (see `compare_with_main`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct AgainstMain {
    /// `same`: the copy's HEAD, or the commit the installed file declared, was the branch's newest
    /// commit. `behind`: it was an older commit of the branch, and the branch held `commits` commits
    /// it did not. `newer_commits`: the file declared no commit, and `commits` commits of the branch
    /// were committed after the file was last modified; they may or may not be in it.
    /// `not_newer`: it declared none and no commit of the branch was newer than the file.
    /// `unknown`: neither comparison was possible: the commit was not among the newest commits
    /// DevHQ read (older, on another branch, or newer than the reading), or no time to compare.
    pub state: String,
    /// With `behind` and `newer_commits`: how many commits.
    pub commits: Option<i64>,
    /// `commits` is a lower bound: the branch may hold more that DevHQ did not read.
    pub at_least: bool,
    /// The repository compared with, the reading it rests on, its default branch and that
    /// branch's newest commit then.
    pub repository_reference_id: String,
    pub github_reading_id: String,
    pub branch: String,
    pub newest_commit: String,
    /// What was compared: the copy's HEAD, or the commit the file declared, as written.
    pub compared_commit: Option<String>,
}

/// Where `commit` (a full commit or a prefix of 7 or more digits) is among `commits`, if it names
/// exactly one of them.
fn position(commits: &[Commit], commit: &str) -> Option<usize> {
    let commit = commit.to_ascii_lowercase();
    let mut found = commits
        .iter()
        .enumerate()
        .filter(|(_, item)| item.commit.starts_with(&commit));
    let first = found.next()?.0;
    found.next().is_none().then_some(first)
}

/// How many of `commits` (newest first, the branch's newest commit first) the commit at `at` did
/// not hold, walking parents from the branch's newest commit; and whether the walk reached a parent
/// DevHQ did not read, so that the branch may hold more.
fn not_held(commits: &[Commit], at: usize) -> (i64, bool) {
    use std::collections::{HashMap, HashSet};
    let index: HashMap<&str, usize> = commits
        .iter()
        .enumerate()
        .map(|(position, item)| (item.commit.as_str(), position))
        .collect();
    // What the commit held among those read: itself and its ancestors.
    let mut held = HashSet::from([at]);
    let mut stack = vec![at];
    while let Some(next) = stack.pop() {
        for parent in &commits[next].parents {
            if let Some(&parent) = index.get(parent.as_str()) {
                if held.insert(parent) {
                    stack.push(parent);
                }
            }
        }
    }
    let mut missing = HashSet::new();
    let mut more = false;
    let mut stack = vec![0];
    if !held.contains(&0) {
        missing.insert(0);
    } else {
        stack.clear();
    }
    while let Some(next) = stack.pop() {
        for parent in &commits[next].parents {
            match index.get(parent.as_str()) {
                Some(parent) if held.contains(parent) => {}
                Some(&parent) => {
                    if missing.insert(parent) {
                        stack.push(parent);
                    }
                }
                None => more = true,
            }
        }
    }
    (missing.len() as i64, more)
}

/// Compares each local copy and each read installation with the newest reading of the repository
/// on GitHub its system declares, when the system declares exactly one, that reading was of the
/// address the reference names now and it holds the default branch's commits. A copy is compared
/// only when its remotes match a declared repository (`LocalCopy::repository`): its HEAD, by its
/// whole commit. An installation, by the commit its file declared, by prefix; without one, by the
/// file's modification time against the commits' dates, which says only that newer commits
/// existed, never that they are missing from the build. Nothing is read to compare: reading the
/// copy, the file or GitHub again changes the result.
pub(crate) fn compare_with_main(
    copies: &mut [crate::local_copies::readings::LocalCopy],
    installations: &mut [crate::installations::readings::Installation],
    repositories: &[GithubRepository],
) {
    let main_of = |subject: &Subject| {
        let mut declared = repositories.iter().filter(|item| &item.subject == subject);
        let only = declared.next()?;
        if declared.next().is_some() || only.moved_since_read {
            return None;
        }
        let reading = only
            .latest
            .as_ref()
            .filter(|reading| reading.outcome == "read")?;
        let commits = reading
            .commits
            .as_ref()
            .filter(|commits| !commits.is_empty())?;
        Some((only, reading, commits))
    };
    let compared = |repository: &GithubRepository,
                    reading: &GithubReading,
                    commits: &[Commit],
                    state: &str,
                    count: Option<(i64, bool)>,
                    compared_commit: Option<String>| AgainstMain {
        state: state.to_owned(),
        commits: count.map(|(count, _)| count),
        at_least: count.is_some_and(|(_, more)| more),
        repository_reference_id: repository.reference_id.clone(),
        github_reading_id: reading.id.clone(),
        branch: reading.default_branch.clone().unwrap_or_default(),
        newest_commit: commits[0].commit.clone(),
        compared_commit,
    };
    let by_commit = |commits: &[Commit], commit: &str| match position(commits, commit) {
        Some(0) => ("same", None),
        Some(at) => ("behind", Some(not_held(commits, at))),
        None => ("unknown", None),
    };
    for copy in copies.iter_mut() {
        let Some(reading) = copy
            .latest
            .as_ref()
            .filter(|reading| reading.outcome == "read")
        else {
            continue;
        };
        if copy.repository.as_deref() != Some("matches") {
            continue;
        }
        let Some((repository, github, commits)) = main_of(&copy.subject) else {
            continue;
        };
        let (state, count) = match &reading.head {
            Some(head) => by_commit(commits, head),
            None => ("unknown", None),
        };
        copy.against_main = Some(compared(
            repository,
            github,
            commits,
            state,
            count,
            reading.head.clone(),
        ));
    }
    for installation in installations.iter_mut() {
        let Some(read) = installation
            .latest
            .as_ref()
            .filter(|reading| reading.outcome == "read")
        else {
            continue;
        };
        let Some((repository, github, commits)) = main_of(&installation.subject) else {
            continue;
        };
        let declared = read
            .product_version
            .as_deref()
            .and_then(crate::installations::readings::declared_commit);
        let (state, count) = match &declared {
            Some(commit) => by_commit(commits, commit),
            None => {
                let modified = read
                    .modified_at
                    .as_deref()
                    .and_then(|at| crate::records::parse_time(at, "").ok());
                let dates: Option<Vec<i64>> = commits
                    .iter()
                    .map(|item| crate::records::parse_time(&item.committed_at, "").ok())
                    .collect();
                match (modified, dates) {
                    (Some(modified), Some(dates)) => {
                        let newer = dates.iter().filter(|at| **at > modified).count();
                        if newer == 0 {
                            ("not_newer", None)
                        } else {
                            let more = github.commits_more == Some(true) && newer == dates.len();
                            ("newer_commits", Some((newer as i64, more)))
                        }
                    }
                    _ => ("unknown", None),
                }
            }
        };
        installation.against_main = Some(compared(
            repository, github, commits, state, count, declared,
        ));
    }
}

/// A repository DevHQ was asked to read: which reference, of which system, and its address.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub reference_id: String,
    pub subject: Subject,
    pub repository: String,
    /// The path of the system's status page in that repository: the first documentation reference
    /// of the same system to a Markdown page of it (see `github::status_path`).
    pub status_page: Option<String>,
}

/// Keeps what the reader found of `target`, inside one write transaction, only while the reference
/// still names the address it named when the reading began: a repository removed or changed
/// meanwhile records nothing.
pub(crate) fn store(
    path: &Path,
    target: &Target,
    facts: &Facts,
    observed_at: i64,
    by: &Actor,
) -> Result<GithubReading, ApiError> {
    let mut db = open_current(path)?;
    let tx = inventory::begin_write_for(&mut db, by, "maintain")?;
    let (application_id, resource_id) = target.subject.columns();
    let unchanged: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM system_references WHERE id = ?1 AND kind = 'repository'
               AND application_id IS ?2 AND resource_id IS ?3 AND target = ?4)",
            params![
                target.reference_id,
                application_id,
                resource_id,
                target.repository
            ],
            |row| row.get(0),
        )
        .map_err(ApiError::database)?;
    if !unchanged {
        return Err(ApiError::cancelled(format!(
            "The repository {} was removed or changed while DevHQ read it. Nothing was kept.",
            target.repository
        )));
    }
    let read = facts.outcome == "read";
    let json = |value: serde_json::Result<String>| value.map_err(ApiError::database);
    let (workflows, pull_requests) = if read {
        (
            Some(json(serde_json::to_string(&facts.workflows))?),
            Some(json(serde_json::to_string(&facts.pull_requests))?),
        )
    } else {
        (None, None)
    };
    // Only a reading that read the rest holds commits or says why it has none.
    let commits = match (read, &facts.commits) {
        (true, Some(commits)) => Some(json(serde_json::to_string(commits))?),
        _ => None,
    };
    let commits_more = (read && facts.commits.is_some()).then_some(facts.commits_more);
    let status_page = match (read, &facts.status_page) {
        (true, Some(page)) => Some(json(serde_json::to_string(page))?),
        _ => None,
    };
    let commits_detail = if read && facts.commits.is_none() {
        Some(
            facts
                .commits_detail
                .clone()
                .unwrap_or_else(|| "GitHub did not give the default branch's commits.".into()),
        )
    } else {
        None
    };
    let id = Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO github_readings (id, application_id, resource_id, reference_id, repository, source, reader, agent,
             observed_at, recorded_at, outcome, detail, default_branch, workflows, workflows_more, pull_requests,
             pull_requests_more, commits, commits_more, commits_detail, status_page)
         VALUES (?1, ?2, ?3, ?4, ?5, 'github', ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
        params![
            id,
            application_id,
            resource_id,
            target.reference_id,
            target.repository,
            READER,
            by.name(),
            observed_at,
            now_ms(),
            facts.outcome,
            facts.detail,
            facts.default_branch,
            workflows,
            read.then_some(facts.workflows_more),
            pull_requests,
            read.then_some(facts.pull_requests_more),
            commits,
            commits_more,
            commits_detail,
            status_page,
        ],
    )
    .map_err(ApiError::database)?;
    let reading = tx
        .query_row(&format!("{SELECT} WHERE id = ?1"), [&id], from_row)
        .map_err(ApiError::database)?;
    tx.commit().map_err(ApiError::database)?;
    Ok(reading)
}

/// A repository DevHQ could not keep a reading of: a failure of DevHQ, kept nowhere.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GithubFailure {
    pub reference_id: String,
    pub subject: Subject,
    pub repository: String,
    pub message: String,
}

/// What reading GitHub did: the readings kept, among them what GitHub refused, and the
/// repositories DevHQ could not keep a reading of.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GithubRead {
    pub readings: Vec<GithubReading>,
    pub failures: Vec<GithubFailure>,
}

/// The repositories `reference_ids` names, or, when None, every repository on GitHub of every
/// system but archived applications, as Read all reads.
pub(crate) fn targets(
    database: &Path,
    reference_ids: Option<&[String]>,
) -> Result<Vec<Target>, ApiError> {
    let snapshot = inventory::list(database)?;
    let archived = |subject: &Subject| match subject {
        Subject::Application { id } => snapshot
            .applications
            .iter()
            .any(|item| &item.id == id && item.lifecycle == "archived"),
        Subject::Resource { .. } => false,
    };
    let references = |subject: &Subject| -> Vec<String> {
        let list = match subject {
            Subject::Application { id } => snapshot
                .applications
                .iter()
                .find(|item| &item.id == id)
                .map(|item| &item.references),
            Subject::Resource { id } => snapshot
                .resources
                .iter()
                .find(|item| &item.id == id)
                .map(|item| &item.references),
        };
        list.into_iter()
            .flatten()
            .filter(|reference| reference.kind == "documentation")
            .map(|reference| reference.target.clone())
            .collect()
    };
    let declared = snapshot.github_repositories.iter().map(|item| Target {
        reference_id: item.reference_id.clone(),
        subject: item.subject.clone(),
        repository: item.repository.clone(),
        status_page: repository(&item.repository).and_then(|(owner, name)| {
            references(&item.subject)
                .iter()
                .find_map(|url| status_path(url, &owner, &name))
        }),
    });
    let Some(ids) = reference_ids else {
        return Ok(declared
            .filter(|target| !archived(&target.subject))
            .collect());
    };
    let declared: Vec<Target> = declared.collect();
    let mut chosen: Vec<Target> = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(target) = declared.iter().find(|target| &target.reference_id == id) else {
            return Err(ApiError::invalid(format!(
                "Reference {id} is not a repository on GitHub that any system declares."
            )));
        };
        if !chosen.iter().any(|item| &item.reference_id == id) {
            chosen.push(target.clone());
        }
    }
    Ok(chosen)
}

/// Reads each target on GitHub, one after another, and keeps each reading as `by`'s request.
pub(crate) async fn read_github(
    database: &Path,
    fetch: &impl Fetch,
    targets: Vec<Target>,
    by: &Actor,
) -> Result<GithubRead, ApiError> {
    let mut readings = Vec::new();
    let mut failures = Vec::new();
    for target in targets {
        let Some((owner, name)) = repository(&target.repository) else {
            continue;
        };
        let observed_at = now_ms();
        let facts = read_with_status(fetch, &owner, &name, target.status_page.as_deref()).await;
        match store(database, &target, &facts, observed_at, by) {
            Ok(reading) => readings.push(reading),
            Err(error) if error.code == "access_denied" => return Err(error),
            Err(error) => failures.push(GithubFailure {
                reference_id: target.reference_id,
                subject: target.subject,
                repository: target.repository,
                message: error.message,
            }),
        }
    }
    Ok(GithubRead { readings, failures })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::tests::{pull, shop, PULLS, REPO};
    use crate::inventory::{save_application, ApplicationInput};
    use crate::references::ReferenceInput;
    use serde_json::json;

    fn block<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    /// An inventory with an application that declares an invented repository on GitHub and one
    /// elsewhere, and an archived application that declares another; and the references' ids, in
    /// that order.
    fn inventory() -> (std::path::PathBuf, Vec<String>) {
        let folder = crate::installations::tests::folder("github-readings");
        let path = folder.join("inventory.sqlite3");
        inventory::start(&path).unwrap();
        let repository = |target: &str| ReferenceInput {
            id: None,
            kind: "repository".into(),
            target: target.into(),
            label: None,
            machine_id: None,
        };
        let save = |name: &str, lifecycle: &str, references| {
            save_application(
                &path,
                ApplicationInput {
                    id: None,
                    name: name.into(),
                    description: String::new(),
                    lifecycle: lifecycle.into(),
                    version: None,
                    components: vec![],
                    references,
                },
            )
            .unwrap()
        };
        let shop = save(
            "Shop",
            "production",
            vec![
                repository("https://github.com/ana-ruiz/shop"),
                repository("https://git.example/ana-ruiz/shop"),
            ],
        );
        let old = save(
            "Old",
            "archived",
            vec![repository("https://github.com/ana-ruiz/old")],
        );
        let ids = shop
            .references
            .iter()
            .chain(&old.references)
            .map(|reference| reference.id.clone())
            .collect();
        (path, ids)
    }

    fn of<'a>(snapshot: &'a crate::inventory::Inventory, id: &str) -> &'a GithubRepository {
        snapshot
            .github_repositories
            .iter()
            .find(|repository| repository.reference_id == id)
            .unwrap()
    }

    fn retarget(path: &std::path::Path, id: &str) {
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute(
            "UPDATE system_references SET target = 'https://github.com/ana-ruiz/shop-v2' WHERE id = ?1",
            [id],
        )
        .unwrap();
    }

    #[test]
    fn keeps_a_reading_of_each_repository_on_github_and_serves_the_newest() {
        let (path, ids) = inventory();
        let targets = targets(&path, None).unwrap();
        // Not the one elsewhere, not the archived application's.
        assert_eq!(
            targets
                .iter()
                .map(|target| target.reference_id.as_str())
                .collect::<Vec<_>>(),
            [ids[0].as_str()]
        );
        let first = block(read_github(&path, &shop(), targets.clone(), &Actor::Person)).unwrap();
        assert!(first.failures.is_empty());
        assert_eq!(first.readings[0].outcome, "read");
        assert_eq!(first.readings[0].source, "github");
        assert_eq!(first.readings[0].reader, READER);
        assert_eq!(first.readings[0].workflows.as_ref().unwrap().len(), 2);
        let refused = shop().answer(REPO, 404, json!({}));
        let second = block(read_github(&path, &refused, targets, &Actor::Person)).unwrap();
        assert_eq!(second.readings[0].outcome, "refused");
        assert_eq!(second.readings[0].workflows, None);
        assert_eq!(second.readings[0].pull_requests_more, None);

        let snapshot = crate::inventory::list(&path).unwrap();
        assert_eq!(snapshot.github_repositories.len(), 2);
        let shop_repo = of(&snapshot, &ids[0]);
        assert_eq!(shop_repo.latest.as_ref().unwrap().id, second.readings[0].id);
        assert!(!shop_repo.moved_since_read);
        assert_eq!(of(&snapshot, &ids[2]).latest, None);
        // The first reading is history, never rewritten.
        let db = rusqlite::Connection::open(&path).unwrap();
        let kept: i64 = db
            .query_row("SELECT count(*) FROM github_readings", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, 2);
    }

    #[test]
    fn asks_only_for_what_is_named_and_refuses_what_is_not_a_repository_on_github() {
        let (path, ids) = inventory();
        let error = targets(&path, Some(&[ids[1].clone()])).unwrap_err();
        assert_eq!(error.code, "invalid_input");
        // Named, an archived application's repository is read; named twice, once.
        let chosen = targets(&path, Some(&[ids[2].clone(), ids[2].clone()])).unwrap();
        assert_eq!(chosen.len(), 1);
    }

    #[test]
    fn keeps_nothing_when_the_reference_changed_while_reading() {
        let (path, ids) = inventory();
        let targets = targets(&path, None).unwrap();
        retarget(&path, &ids[0]);
        let outcome = block(read_github(&path, &shop(), targets, &Actor::Person)).unwrap();
        assert!(outcome.readings.is_empty());
        assert!(outcome.failures[0].message.contains("removed or changed"));
        let snapshot = crate::inventory::list(&path).unwrap();
        assert_eq!(of(&snapshot, &ids[0]).latest, None);
    }

    #[test]
    fn a_reading_of_another_address_says_the_reference_moved_since() {
        let (path, ids) = inventory();
        let targets = targets(&path, None).unwrap();
        block(read_github(&path, &shop(), targets, &Actor::Person)).unwrap();
        retarget(&path, &ids[0]);
        let snapshot = crate::inventory::list(&path).unwrap();
        assert!(of(&snapshot, &ids[0]).moved_since_read);
        assert_eq!(
            of(&snapshot, &ids[0]).latest.as_ref().unwrap().repository,
            "https://github.com/ana-ruiz/shop"
        );
    }

    #[test]
    fn what_github_answered_reads_back_as_it_was_kept() {
        let (path, ids) = inventory();
        let targets = targets(&path, None).unwrap();
        let fetch = shop().answer(
            PULLS,
            200,
            json!([pull(3, "Draft", "2026-11-01T00:00:00Z")]),
        );
        let kept = block(read_github(&path, &fetch, targets, &Actor::Person)).unwrap();
        let snapshot = crate::inventory::list(&path).unwrap();
        assert_eq!(
            of(&snapshot, &ids[0]).latest.as_ref(),
            Some(&kept.readings[0])
        );
        let reading = &kept.readings[0];
        assert_eq!(reading.commits.as_ref().map(Vec::len), Some(3));
        assert_eq!(reading.commits_kept, Some(3));
        assert_eq!(reading.commits_more, Some(false));
        assert_eq!(reading.commits_detail, None);
        assert_eq!(
            reading
                .newest_commit
                .as_ref()
                .map(|newest| newest.committed_at.as_str()),
            Some("2026-11-21T09:00:00Z")
        );
        // The window and an agent see the newest commit and how many, never the whole list.
        let shown = serde_json::to_value(reading).unwrap();
        assert!(shown.get("commits").is_none());
    }

    #[test]
    fn a_reading_without_the_commits_keeps_the_rest_and_says_why() {
        let (path, ids) = inventory();
        let targets = targets(&path, None).unwrap();
        let fetch = shop().answer(crate::github::tests::COMMITS, 403, json!({}));
        let kept = block(read_github(&path, &fetch, targets, &Actor::Person)).unwrap();
        let snapshot = crate::inventory::list(&path).unwrap();
        let reading = of(&snapshot, &ids[0]).latest.clone().unwrap();
        assert_eq!(reading, kept.readings[0]);
        assert_eq!(reading.outcome, "read");
        assert_eq!(reading.workflows.as_ref().map(Vec::len), Some(2));
        assert_eq!(
            (&reading.commits, reading.commits_kept, reading.commits_more),
            (&None, None, None)
        );
        assert!(reading.commits_detail.unwrap().contains("Contents"));
    }
}

#[cfg(test)]
mod against_main {
    use super::*;
    use crate::installations::readings::{Installation, InstallationReading};
    use crate::local_copies::readings::{CopyReading, LocalCopy};
    use serde_json::json;

    /// A commit made of `id`'s hexadecimal digits, so that a short prefix names only it.
    fn sha(id: u64) -> String {
        format!("{id:x}").repeat(40)[..40].to_owned()
    }

    /// A commit numbered `id`, committed on 1 December 2026 at `hour`, with the parents numbered.
    fn commit(id: u64, hour: u32, parents: &[u64]) -> Commit {
        Commit {
            commit: sha(id),
            committed_at: format!("2026-12-01T{hour:02}:00:00Z"),
            parents: parents.iter().map(|parent| sha(*parent)).collect(),
        }
    }

    fn notes() -> Subject {
        Subject::Application { id: "notes".into() }
    }

    fn on_github(commits: Vec<Commit>, more: bool) -> GithubRepository {
        GithubRepository {
            reference_id: "notes-repo".into(),
            subject: notes(),
            repository: "https://github.com/ana-ruiz/atlas-notes".into(),
            latest: Some(GithubReading {
                id: "github-1".into(),
                subject: notes(),
                reference_id: "notes-repo".into(),
                repository: "https://github.com/ana-ruiz/atlas-notes".into(),
                source: "github".into(),
                reader: READER.into(),
                agent: None,
                observed_at: "2026-12-01T20:00:00Z".into(),
                recorded_at: "2026-12-01T20:00:00Z".into(),
                outcome: "read".into(),
                detail: None,
                default_branch: Some("main".into()),
                workflows: Some(Vec::new()),
                workflows_more: Some(false),
                pull_requests: Some(Vec::new()),
                pull_requests_more: Some(false),
                newest_commit: None,
                status_page: None,
                commits_kept: Some(commits.len() as i64),
                commits: Some(commits),
                commits_more: Some(more),
                commits_detail: None,
            }),
            moved_since_read: false,
        }
    }

    fn copy(head: Option<String>, repository: &str) -> LocalCopy {
        let latest: CopyReading = serde_json::from_value(json!({
            "id": "copy-reading", "subject": { "type": "application", "id": "notes" },
            "referenceId": "notes-copy", "machineId": "laptop", "path": "C:\\src\\notes",
            "source": "read", "reader": "test", "observedAt": "2026-12-01T19:00:00Z",
            "recordedAt": "2026-12-01T19:00:00Z", "outcome": "read", "head": head,
            "branch": "main",
        }))
        .unwrap();
        LocalCopy {
            reference_id: "notes-copy".into(),
            subject: notes(),
            machine_id: "laptop".into(),
            path: latest.path.clone(),
            latest: Some(latest),
            moved_since_read: false,
            repository: Some(repository.into()),
            local_work: false,
            against_main: None,
        }
    }

    fn installed(version: &str, modified_at: &str) -> Installation {
        let latest: InstallationReading = serde_json::from_value(json!({
            "id": "installed-reading", "subject": { "type": "application", "id": "notes" },
            "referenceId": "notes-installed", "machineId": "laptop",
            "path": "C:\\Program Files\\Notes\\notes.exe", "source": "read", "reader": "test",
            "observedAt": "2026-12-01T19:00:00Z", "recordedAt": "2026-12-01T19:00:00Z",
            "outcome": "read", "productVersion": version, "modifiedAt": modified_at,
        }))
        .unwrap();
        Installation {
            reference_id: "notes-installed".into(),
            subject: notes(),
            machine_id: "laptop".into(),
            path: latest.path.clone(),
            latest: Some(latest),
            moved_since_read: false,
            version: None,
            build: None,
            against_copy: None,
            against_main: None,
        }
    }

    /// `(state, commits, at least)` of a copy whose HEAD is `head`, against `repositories`.
    fn of_copy(
        head: Option<String>,
        repositories: &[GithubRepository],
    ) -> Option<(String, Option<i64>, bool)> {
        let mut copies = [copy(head, "matches")];
        compare_with_main(&mut copies, &mut [], repositories);
        copies[0]
            .against_main
            .as_ref()
            .map(|against| (against.state.clone(), against.commits, against.at_least))
    }

    fn of_installation(
        version: &str,
        modified_at: &str,
        repositories: &[GithubRepository],
    ) -> Option<(String, Option<i64>, bool)> {
        let mut installations = [installed(version, modified_at)];
        compare_with_main(&mut [], &mut installations, repositories);
        installations[0]
            .against_main
            .as_ref()
            .map(|against| (against.state.clone(), against.commits, against.at_least))
    }

    fn state(
        state: &str,
        commits: Option<i64>,
        at_least: bool,
    ) -> Option<(String, Option<i64>, bool)> {
        Some((state.to_owned(), commits, at_least))
    }

    /// 5 ← 4 ← 3 ← 2 ← 1, newest first.
    fn linear() -> Vec<GithubRepository> {
        vec![on_github(
            vec![
                commit(5, 15, &[4]),
                commit(4, 14, &[3]),
                commit(3, 13, &[2]),
                commit(2, 12, &[1]),
                commit(1, 11, &[]),
            ],
            false,
        )]
    }

    #[test]
    fn counts_the_commits_of_the_default_branch_a_copy_did_not_have() {
        let main = linear();
        assert_eq!(of_copy(Some(sha(5)), &main), state("same", None, false));
        assert_eq!(
            of_copy(Some(sha(3)), &main),
            state("behind", Some(2), false)
        );
        assert_eq!(
            of_copy(Some(sha(1)), &main),
            state("behind", Some(4), false)
        );
        // Not among them: older, on another branch or newer than the reading. Never «same».
        assert_eq!(of_copy(Some(sha(9)), &main), state("unknown", None, false));
        assert_eq!(of_copy(None, &main), state("unknown", None, false));
        let mut copies = [copy(Some(sha(3)), "matches")];
        compare_with_main(&mut copies, &mut [], &main);
        let against = copies[0].against_main.clone().unwrap();
        assert_eq!(
            (
                against.repository_reference_id.as_str(),
                against.github_reading_id.as_str(),
                against.branch.as_str(),
                against.newest_commit,
                against.compared_commit
            ),
            ("notes-repo", "github-1", "main", sha(5), Some(sha(3)))
        );
    }

    #[test]
    fn a_merged_branch_counts_by_its_parents_not_by_its_dates() {
        // 6 merges 5 (an older commit of a branch) into 4; the copy is at 4, so it lacks 6 and 5,
        // although 5 was committed before 4.
        let main = vec![on_github(
            vec![
                commit(6, 16, &[4, 5]),
                commit(4, 14, &[3]),
                commit(3, 13, &[2]),
                commit(5, 12, &[2]),
                commit(2, 11, &[]),
            ],
            false,
        )];
        assert_eq!(
            of_copy(Some(sha(4)), &main),
            state("behind", Some(2), false)
        );
        assert_eq!(
            of_copy(Some(sha(5)), &main),
            state("behind", Some(3), false)
        );
        // A branch whose start DevHQ did not read: the branch may hold more.
        let main = vec![on_github(
            vec![
                commit(6, 16, &[4, 5]),
                commit(4, 14, &[3]),
                commit(5, 12, &[99]),
            ],
            true,
        )];
        assert_eq!(of_copy(Some(sha(4)), &main), state("behind", Some(2), true));
    }

    #[test]
    fn compares_only_with_the_one_repository_read_where_the_copy_points() {
        let main = linear();
        let mut copies = [copy(Some(sha(3)), "differs")];
        compare_with_main(&mut copies, &mut [], &main);
        assert_eq!(copies[0].against_main, None);
        let mut two = linear();
        two.push(GithubRepository {
            reference_id: "notes-mirror".into(),
            ..linear().remove(0)
        });
        assert_eq!(of_copy(Some(sha(3)), &two), None);
        let mut moved = linear();
        moved[0].moved_since_read = true;
        assert_eq!(of_copy(Some(sha(3)), &moved), None);
        // A reading made before v16, or without the commits GitHub refused, compares nothing.
        let mut without = linear();
        let reading = without[0].latest.as_mut().unwrap();
        reading.commits = None;
        reading.commits_detail = Some("refused".into());
        assert_eq!(of_copy(Some(sha(3)), &without), None);
        let mut refused = linear();
        refused[0].latest.as_mut().unwrap().outcome = "refused".into();
        assert_eq!(of_copy(Some(sha(3)), &refused), None);
        let mut elsewhere = linear();
        elsewhere[0].subject = Subject::Application { id: "shop".into() };
        assert_eq!(of_copy(Some(sha(3)), &elsewhere), None);
    }

    #[test]
    fn compares_an_installed_build_by_its_commit_or_else_by_its_date() {
        let main = linear();
        let commit3: String = sha(3).chars().take(12).collect();
        let modified = "2026-12-01T09:00:00Z";
        assert_eq!(
            of_installation(&format!("0.2.6+{commit3}"), modified, &main),
            state("behind", Some(2), false)
        );
        assert_eq!(
            of_installation(&format!("0.2.6+{}.dirty", sha(5)), modified, &main),
            state("same", None, false)
        );
        assert_eq!(
            of_installation("0.2.6+abcdef1", modified, &main),
            state("unknown", None, false)
        );
        // Without a commit: the commits dated after the file, which may or may not be in it.
        assert_eq!(
            of_installation("0.0.6", "2026-12-01T12:30:00Z", &main),
            state("newer_commits", Some(3), false)
        );
        assert_eq!(
            of_installation("0.0.6", "2026-12-01T15:00:00Z", &main),
            state("not_newer", None, false)
        );
        assert_eq!(
            of_installation("0.0.6", "2026-12-01T09:00:00Z", &main),
            state("newer_commits", Some(5), false)
        );
        let mut more = linear();
        more[0].latest.as_mut().unwrap().commits_more = Some(true);
        assert_eq!(
            of_installation("0.0.6", "2026-12-01T09:00:00Z", &more),
            state("newer_commits", Some(5), true)
        );
        assert_eq!(
            of_installation("0.0.6", "2026-12-01T12:30:00Z", &more),
            state("newer_commits", Some(3), false)
        );
    }
}
