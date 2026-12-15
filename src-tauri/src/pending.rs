//! «What work is waiting for me?»: what the readings of local copies, installations and repositories
//! on GitHub say needs looking at, ranked. Answered in Rust for the agent gate and in `src/features/inventory/pending.ts`
//! for the window; both are held to the same fixtures in `contract/pending-work/`, so they can never
//! disagree. Every rule below mirrors one there, down to how ties are broken.
//!
//! It is not health and never enters «Needs attention» or coverage: a reading says what a copy or a
//! file held when it was read, which may no longer be so, and each item carries that reading's
//! moment. It exists because a personal ecosystem of desktop applications has nothing an HTTP check
//! can ask, so without it «what needs my attention?» would always come back empty.
//!
//! - Each declared copy, installation or repository gives at most one item, with every reason it
//!   has, most urgent first; the item ranks by its first reason.
//! - Reasons, most urgent first: a workflow whose newest run on a repository's default branch did
//!   not pass (`main_failing`), the only thing on the list that may be breaking something now; an
//!   operation left halfway in a copy (`operation`), changed, new or unverifiable files (`changes`),
//!   commits on no remote (`unpublished`), stashes (`stashes`), commits only on local branches
//!   whose remote branch was deleted, perhaps merged by squash (`gone_branches`), a pull request that had not changed
//!   for more than `WAITING_MS` when its repository was read (`pr_waiting`), an installed file that declared another version than its application (`version_differs`), an
//!   installed build that is not what a local copy of the same system on the same machine held
//!   (`not_installed`: another commit than HEAD, or, without a declared commit, a newer one), a copy
//!   or an installed build that the default branch on GitHub had commits after (`main_ahead`: see
//!   `github::readings::compare_with_main`; for a build without a declared commit, newer ones), a
//!   system's status page whose «Revisado» was more than `STATUS_OLD_MS` before its repository was
//!   read, or that has no readable date, no section «Estado en corto» or could not be read
//!   (`status_old`), not
//!   found or not readable where declared (`not_found`; for a repository, GitHub's refusal or no
//!   answer), never read on this workstation (`never_read`), and a reading on this workstation older
//!   than `OLD_READING_MS` (`old_reading`), which DevHQ could renew by reading it again. A repository
//!   is on no workstation: it is never read or old wherever DevHQ runs.
//! - Ties keep the order given: copies in the inventory's order, then installations, then
//!   repositories, each in theirs.
//! - Systems of archived applications are left out, as from Read all.

pub mod text;

use crate::github::readings::GithubRepository;
use crate::installations::readings::Installation;
use crate::inventory::ApiError;
use crate::local_copies::readings::LocalCopy;
use crate::records::{parse_time, Subject};
use serde::{Deserialize, Serialize};

/// A reading older than this, on this workstation, is worth renewing: three days.
pub const OLD_READING_MS: i64 = 3 * 24 * 60 * 60 * 1000;

/// A pull request that had not changed for longer than this when its repository was read is
/// waiting: seven days.
pub const WAITING_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// A status page whose «Revisado» was this long before its repository was read is old: 14 days.
pub const STATUS_OLD_MS: i64 = 14 * 24 * 60 * 60 * 1000;

/// Every reason, most urgent first: an item ranks by the position of its first one.
const REASONS: [&str; 14] = [
    "main_failing",
    "operation",
    "changes",
    "unpublished",
    "stashes",
    "gone_branches",
    "pr_waiting",
    "version_differs",
    "not_installed",
    "main_ahead",
    "status_old",
    "not_found",
    "never_read",
    "old_reading",
];

/// What the rules need of a copy's newest reading.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyReadingFacts {
    pub outcome: String,
    pub observed_at: String,
    pub unpublished_on_head: Option<i64>,
    pub unpublished_elsewhere: Option<i64>,
    #[serde(default)]
    pub unpublished_gone: Option<i64>,
    pub stashes: Option<i64>,
    pub changed: Option<i64>,
    pub untracked: Option<i64>,
    pub unverifiable: Option<i64>,
    pub operation: Option<String>,
}

/// What the rules need of a declared local copy.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyFacts {
    pub reference_id: String,
    pub subject: Subject,
    pub machine_id: String,
    pub latest: Option<CopyReadingFacts>,
    /// How HEAD compared with the default branch on GitHub (see `LocalCopy::against_main`).
    #[serde(default)]
    pub against_main: Option<AgainstMainFacts>,
}

/// What the rules need of an installation's newest reading.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallationReadingFacts {
    pub outcome: String,
    pub observed_at: String,
}

/// What the rules need of a declared installation.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallationFacts {
    pub reference_id: String,
    pub subject: Subject,
    pub machine_id: String,
    pub latest: Option<InstallationReadingFacts>,
    /// `matches`, `differs`, `undeclared`, `unknown`, or None (see `Installation::version`).
    pub version: Option<String>,
    /// How the installed build compared with a local copy (see `Installation::against_copy`).
    #[serde(default)]
    pub against_copy: Option<AgainstCopyFacts>,
    /// How the installed build compared with the default branch on GitHub (see
    /// `Installation::against_main`).
    #[serde(default)]
    pub against_main: Option<AgainstMainFacts>,
}

/// What the rules need of a comparison with the default branch on GitHub: its state, `same`,
/// `behind`, `newer_commits`, `not_newer` or `unknown`.
#[derive(Debug, Clone, Deserialize)]
pub struct AgainstMainFacts {
    pub state: String,
}

/// Whether a comparison with the default branch says the branch had commits after it.
fn main_ahead(against: Option<&AgainstMainFacts>) -> bool {
    matches!(
        against.map(|against| against.state.as_str()),
        Some("behind" | "newer_commits")
    )
}

fn main_facts(against: Option<&crate::github::readings::AgainstMain>) -> Option<AgainstMainFacts> {
    against.map(|against| AgainstMainFacts {
        state: against.state.clone(),
    })
}

/// What the rules need of that comparison: its state, `head`, `other_commit`, `newer_commits`,
/// `not_newer` or `unknown`.
#[derive(Debug, Clone, Deserialize)]
pub struct AgainstCopyFacts {
    pub state: String,
}

/// What the rules need of a workflow's newest run that concluded something.
#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowFacts {
    pub conclusion: String,
}

/// What the rules need of an open pull request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestFacts {
    pub updated_at: String,
}

/// What the rules need of a repository's newest reading.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryReadingFacts {
    pub outcome: String,
    pub observed_at: String,
    pub workflows: Option<Vec<WorkflowFacts>>,
    pub pull_requests: Option<Vec<PullRequestFacts>>,
    /// The system's status page, when one was read with the repository.
    #[serde(default)]
    pub status_page: Option<StatusPageFacts>,
}

/// What the rules need of a status page: whether its section was read, and the date of its
/// «Revisado».
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusPageFacts {
    pub section: Option<String>,
    pub reviewed_on: Option<String>,
}

/// What the rules need of a declared repository on GitHub.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryFacts {
    pub reference_id: String,
    pub subject: Subject,
    pub latest: Option<RepositoryReadingFacts>,
}

impl From<&GithubRepository> for RepositoryFacts {
    fn from(repository: &GithubRepository) -> Self {
        RepositoryFacts {
            reference_id: repository.reference_id.clone(),
            subject: repository.subject.clone(),
            latest: repository
                .latest
                .as_ref()
                .map(|reading| RepositoryReadingFacts {
                    outcome: reading.outcome.clone(),
                    observed_at: reading.observed_at.clone(),
                    workflows: reading.workflows.as_ref().map(|workflows| {
                        workflows
                            .iter()
                            .map(|workflow| WorkflowFacts {
                                conclusion: workflow.conclusion.clone(),
                            })
                            .collect()
                    }),
                    pull_requests: reading.pull_requests.as_ref().map(|pulls| {
                        pulls
                            .iter()
                            .map(|pull| PullRequestFacts {
                                updated_at: pull.updated_at.clone(),
                            })
                            .collect()
                    }),
                    status_page: reading.status_page.as_ref().map(|page| StatusPageFacts {
                        section: page.section.clone(),
                        reviewed_on: page.reviewed_on.clone(),
                    }),
                }),
        }
    }
}

impl From<&LocalCopy> for CopyFacts {
    fn from(copy: &LocalCopy) -> Self {
        CopyFacts {
            reference_id: copy.reference_id.clone(),
            subject: copy.subject.clone(),
            machine_id: copy.machine_id.clone(),
            latest: copy.latest.as_ref().map(|reading| CopyReadingFacts {
                outcome: reading.outcome.clone(),
                observed_at: reading.observed_at.clone(),
                unpublished_on_head: reading.unpublished_on_head,
                unpublished_elsewhere: reading.unpublished_elsewhere,
                unpublished_gone: reading.unpublished_gone,
                stashes: reading.stashes,
                changed: reading.changed,
                untracked: reading.untracked,
                unverifiable: reading.unverifiable,
                operation: reading.operation.clone(),
            }),
            against_main: main_facts(copy.against_main.as_ref()),
        }
    }
}

impl From<&Installation> for InstallationFacts {
    fn from(installation: &Installation) -> Self {
        InstallationFacts {
            reference_id: installation.reference_id.clone(),
            subject: installation.subject.clone(),
            machine_id: installation.machine_id.clone(),
            latest: installation
                .latest
                .as_ref()
                .map(|reading| InstallationReadingFacts {
                    outcome: reading.outcome.clone(),
                    observed_at: reading.observed_at.clone(),
                }),
            version: installation.version.clone(),
            against_copy: installation
                .against_copy
                .as_ref()
                .map(|against| AgainstCopyFacts {
                    state: against.state.clone(),
                }),
            against_main: main_facts(installation.against_main.as_ref()),
        }
    }
}

/// What a declared copy or installation is waiting for.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PendingItem {
    /// `localCopy`, `installation` or `repository`.
    pub kind: &'static str,
    pub reference_id: String,
    pub subject: Subject,
    /// Most urgent first; never empty.
    pub reasons: Vec<&'static str>,
}

/// A time read from the inventory. One that cannot be read is a damaged record, never a guess.
fn millis(value: &str) -> Result<i64, ApiError> {
    parse_time(value, "A stored time").map_err(|error| ApiError::database(error.message))
}

/// Whether a status page read at `read_at` needs looking at: no section, no readable «Revisado»,
/// or one more than `STATUS_OLD_MS` before the reading.
fn status_old(page: &StatusPageFacts, read_at: i64) -> Result<bool, ApiError> {
    let (Some(_), Some(reviewed)) = (&page.section, &page.reviewed_on) else {
        return Ok(true);
    };
    Ok(read_at - millis(&format!("{reviewed}T00:00:00Z"))? > STATUS_OLD_MS)
}

/// Whether a reading on this workstation is old enough to be worth renewing.
fn old(observed_at: &str, here: bool, now: i64) -> Result<bool, ApiError> {
    Ok(here && now - millis(observed_at)? > OLD_READING_MS)
}

/// The pending work among the copies, installations and repositories given, most urgent first, at
/// `now` (milliseconds since the Unix epoch). `this` is the workstation this computer is, if DevHQ knows
/// it; `archived` names the applications that are archived.
pub fn assess(
    copies: &[CopyFacts],
    installations: &[InstallationFacts],
    repositories: &[RepositoryFacts],
    this: Option<&str>,
    archived: &[String],
    now: i64,
) -> Result<Vec<PendingItem>, ApiError> {
    let left_out = |subject: &Subject| match subject {
        Subject::Application { id } => archived.contains(id),
        Subject::Resource { .. } => false,
    };
    let some = |count: Option<i64>| count.is_some_and(|count| count > 0);
    let mut items = Vec::new();
    for copy in copies.iter().filter(|copy| !left_out(&copy.subject)) {
        let here = this == Some(copy.machine_id.as_str());
        let mut reasons = Vec::new();
        match &copy.latest {
            None if here => reasons.push("never_read"),
            None => {}
            Some(reading) => {
                if reading.outcome == "read" {
                    if reading.operation.is_some() {
                        reasons.push("operation");
                    }
                    if some(reading.changed)
                        || some(reading.untracked)
                        || some(reading.unverifiable)
                    {
                        reasons.push("changes");
                    }
                    if some(reading.unpublished_on_head) || some(reading.unpublished_elsewhere) {
                        reasons.push("unpublished");
                    }
                    if some(reading.stashes) {
                        reasons.push("stashes");
                    }
                    if some(reading.unpublished_gone) {
                        reasons.push("gone_branches");
                    }
                    if main_ahead(copy.against_main.as_ref()) {
                        reasons.push("main_ahead");
                    }
                } else {
                    reasons.push("not_found");
                }
                if old(&reading.observed_at, here, now)? {
                    reasons.push("old_reading");
                }
            }
        }
        if !reasons.is_empty() {
            items.push(PendingItem {
                kind: "localCopy",
                reference_id: copy.reference_id.clone(),
                subject: copy.subject.clone(),
                reasons,
            });
        }
    }
    for installation in installations
        .iter()
        .filter(|installation| !left_out(&installation.subject))
    {
        let here = this == Some(installation.machine_id.as_str());
        let mut reasons = Vec::new();
        match &installation.latest {
            None if here => reasons.push("never_read"),
            None => {}
            Some(reading) => {
                if reading.outcome != "read" {
                    reasons.push("not_found");
                } else {
                    if installation.version.as_deref() == Some("differs") {
                        reasons.push("version_differs");
                    }
                    if matches!(
                        installation
                            .against_copy
                            .as_ref()
                            .map(|against| against.state.as_str()),
                        Some("other_commit" | "newer_commits")
                    ) {
                        reasons.push("not_installed");
                    }
                    if main_ahead(installation.against_main.as_ref()) {
                        reasons.push("main_ahead");
                    }
                }
                if old(&reading.observed_at, here, now)? {
                    reasons.push("old_reading");
                }
            }
        }
        if !reasons.is_empty() {
            items.push(PendingItem {
                kind: "installation",
                reference_id: installation.reference_id.clone(),
                subject: installation.subject.clone(),
                reasons,
            });
        }
    }
    for repository in repositories
        .iter()
        .filter(|repository| !left_out(&repository.subject))
    {
        let mut reasons = Vec::new();
        match &repository.latest {
            None => reasons.push("never_read"),
            Some(reading) => {
                if reading.outcome == "read" {
                    if reading.workflows.iter().flatten().any(|workflow| {
                        crate::github::FAILED.contains(&workflow.conclusion.as_str())
                    }) {
                        reasons.push("main_failing");
                    }
                    let read_at = millis(&reading.observed_at)?;
                    let mut waiting = false;
                    for pull in reading.pull_requests.iter().flatten() {
                        waiting |= read_at - millis(&pull.updated_at)? > WAITING_MS;
                    }
                    if waiting {
                        reasons.push("pr_waiting");
                    }
                    if let Some(page) = &reading.status_page {
                        if status_old(page, read_at)? {
                            reasons.push("status_old");
                        }
                    }
                } else {
                    reasons.push("not_found");
                }
                if old(&reading.observed_at, true, now)? {
                    reasons.push("old_reading");
                }
            }
        }
        if !reasons.is_empty() {
            items.push(PendingItem {
                kind: "repository",
                reference_id: repository.reference_id.clone(),
                subject: repository.subject.clone(),
                reasons,
            });
        }
    }
    let rank = |item: &PendingItem| {
        REASONS
            .iter()
            .position(|reason| *reason == item.reasons[0])
            .unwrap_or(REASONS.len())
    };
    // Stable: equal ranks keep the order they were gathered in.
    items.sort_by_key(rank);
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_contract::fixtures;
    use serde_json::{json, Value};

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Case {
        now: String,
        this_workstation: Option<String>,
        archived: Vec<String>,
        local_copies: Vec<CopyFacts>,
        installations: Vec<InstallationFacts>,
        github_repositories: Vec<RepositoryFacts>,
        expected: Value,
    }

    #[test]
    fn answers_every_pending_work_fixture_as_the_window_does() {
        let cases = fixtures("pending-work");
        assert!(!cases.is_empty());
        for (name, case) in cases {
            let case: Case = serde_json::from_value(case).unwrap_or_else(|error| {
                panic!("contract/pending-work/{name}.json: {error}");
            });
            let now = parse_time(&case.now, "now").unwrap();
            let items = assess(
                &case.local_copies,
                &case.installations,
                &case.github_repositories,
                case.this_workstation.as_deref(),
                &case.archived,
                now,
            )
            .unwrap();
            assert_eq!(
                json!(items),
                case.expected,
                "contract/pending-work/{name}.json"
            );
        }
    }

    #[test]
    fn an_unreadable_stored_time_is_an_error_not_a_guess() {
        let copy = CopyFacts {
            reference_id: "ref".into(),
            subject: Subject::Application { id: "app".into() },
            machine_id: "laptop".into(),
            latest: Some(CopyReadingFacts {
                outcome: "read".into(),
                observed_at: "yesterday".into(),
                unpublished_on_head: None,
                unpublished_elsewhere: None,
                unpublished_gone: None,
                stashes: None,
                changed: None,
                untracked: None,
                unverifiable: None,
                operation: None,
            }),
            against_main: None,
        };
        let error = assess(&[copy], &[], &[], Some("laptop"), &[], 0).unwrap_err();
        assert_eq!(error.code, "database_error");
    }
}
