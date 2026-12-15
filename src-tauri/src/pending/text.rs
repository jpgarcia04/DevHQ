//! Pending work in words, for the agent gate: each reason of an item in a few words, from the
//! reading it rests on, and how long ago that reading was made. It is the Rust copy of
//! `src/features/inventory/pending-text.ts`, which writes the same sentences in Overview; both are
//! held to the fixtures in `contract/pending-text/`, so the gate says exactly what the window says.
//!
//! It exists because an agent, and above all a small local model, given reason codes and
//! timestamps, decodes the codes loosely (uncommitted changes taken for unpublished commits) and
//! computes ages it then gets wrong. Given the sentence and the age DevHQ computed, it only has to
//! repeat them. The codes and the times stay beside the words: provenance is always visible.

use super::{OLD_READING_MS, WAITING_MS};
use crate::github::readings::GithubRepository;
use crate::installations::readings::Installation;
use crate::local_copies::readings::LocalCopy;
use crate::records::parse_time;
use serde::Deserialize;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// The native process caps unpublished commits at 1000 and says 1001 for more.
const UNPUBLISHED_LIMIT: i64 = 1000;

/// What the sentences need of an item's newest reading: a copy's, an installation's or GitHub's.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextReading {
    pub observed_at: String,
    pub operation: Option<String>,
    pub changed: Option<i64>,
    pub untracked: Option<i64>,
    pub unverifiable: Option<i64>,
    pub unpublished_on_head: Option<i64>,
    pub unpublished_elsewhere: Option<i64>,
    pub stashes: Option<i64>,
    pub product_version: Option<String>,
    pub detail: Option<String>,
    pub default_branch: Option<String>,
    pub workflows: Option<Vec<TextWorkflow>>,
    pub pull_requests: Option<Vec<TextPullRequest>>,
    pub unpublished_gone: Option<i64>,
    pub status_page: Option<TextStatusPage>,
}

/// A system's status page, as the sentences need it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextStatusPage {
    pub path: String,
    pub section: Option<String>,
    pub detail: Option<String>,
    pub reviewed_on: Option<String>,
}

/// A workflow's newest run that concluded something, by name.
#[derive(Debug, Clone, Deserialize)]
pub struct TextWorkflow {
    pub workflow: String,
    pub conclusion: String,
}

/// An open pull request, as the sentences need it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPullRequest {
    pub number: i64,
    pub updated_at: String,
    pub draft: bool,
}

/// How an installed build compared with a local copy, as the sentences need it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextAgainstCopy {
    pub state: String,
    pub installed_commit: Option<String>,
    pub copy_head: Option<String>,
}

/// How a copy or an installed build compared with the default branch on GitHub, as the sentences
/// need it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextAgainstMain {
    pub state: String,
    pub commits: Option<i64>,
    pub at_least: bool,
    pub branch: String,
}

impl From<&crate::github::readings::AgainstMain> for TextAgainstMain {
    fn from(against: &crate::github::readings::AgainstMain) -> Self {
        TextAgainstMain {
            state: against.state.clone(),
            commits: against.commits,
            at_least: against.at_least,
            branch: against.branch.clone(),
        }
    }
}

/// One pending item as the sentences need it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFacts {
    /// `localCopy`, `installation` or `repository`.
    pub kind: String,
    pub reasons: Vec<String>,
    pub reading: Option<TextReading>,
    /// An installation's: the version its application declares in the inventory.
    #[serde(default)]
    pub declared_version: Option<String>,
    /// An installation's: how the installed build compared with a local copy.
    #[serde(default)]
    pub against_copy: Option<TextAgainstCopy>,
    /// A copy's or an installation's: how it compared with the default branch on GitHub.
    #[serde(default)]
    pub against_main: Option<TextAgainstMain>,
}

impl TextFacts {
    /// A local copy's item, from its newest reading.
    pub fn of_copy(copy: &LocalCopy, reasons: &[&str]) -> Self {
        TextFacts {
            kind: "localCopy".to_owned(),
            reasons: owned(reasons),
            reading: copy.latest.as_ref().map(|reading| TextReading {
                observed_at: reading.observed_at.clone(),
                operation: reading.operation.clone(),
                changed: reading.changed,
                untracked: reading.untracked,
                unverifiable: reading.unverifiable,
                unpublished_on_head: reading.unpublished_on_head,
                unpublished_elsewhere: reading.unpublished_elsewhere,
                unpublished_gone: reading.unpublished_gone,
                stashes: reading.stashes,
                ..TextReading::default()
            }),
            declared_version: None,
            against_copy: None,
            against_main: copy.against_main.as_ref().map(Into::into),
        }
    }

    /// An installation's item, from its newest reading and the version its application declares.
    pub fn of_installation(
        installation: &Installation,
        declared_version: Option<String>,
        reasons: &[&str],
    ) -> Self {
        TextFacts {
            kind: "installation".to_owned(),
            reasons: owned(reasons),
            reading: installation.latest.as_ref().map(|reading| TextReading {
                observed_at: reading.observed_at.clone(),
                product_version: reading.product_version.clone(),
                ..TextReading::default()
            }),
            declared_version,
            against_copy: installation
                .against_copy
                .as_ref()
                .map(|against| TextAgainstCopy {
                    state: against.state.clone(),
                    installed_commit: against.installed_commit.clone(),
                    copy_head: against.copy_head.clone(),
                }),
            against_main: installation.against_main.as_ref().map(Into::into),
        }
    }

    /// A repository's item, from its newest reading on GitHub.
    pub fn of_repository(repository: &GithubRepository, reasons: &[&str]) -> Self {
        TextFacts {
            kind: "repository".to_owned(),
            reasons: owned(reasons),
            reading: repository.latest.as_ref().map(|reading| TextReading {
                observed_at: reading.observed_at.clone(),
                detail: reading.detail.clone(),
                default_branch: reading.default_branch.clone(),
                workflows: reading.workflows.as_ref().map(|workflows| {
                    workflows
                        .iter()
                        .map(|run| TextWorkflow {
                            workflow: run.workflow.clone(),
                            conclusion: run.conclusion.clone(),
                        })
                        .collect()
                }),
                pull_requests: reading.pull_requests.as_ref().map(|pulls| {
                    pulls
                        .iter()
                        .map(|pull| TextPullRequest {
                            number: pull.number,
                            updated_at: pull.updated_at.clone(),
                            draft: pull.draft,
                        })
                        .collect()
                }),
                status_page: reading.status_page.as_ref().map(|page| TextStatusPage {
                    path: page.path.clone(),
                    section: page.section.clone(),
                    detail: page.detail.clone(),
                    reviewed_on: page.reviewed_on.clone(),
                }),
                ..TextReading::default()
            }),
            declared_version: None,
            against_copy: None,
            against_main: None,
        }
    }
}

fn owned(reasons: &[&str]) -> Vec<String> {
    reasons.iter().map(|reason| (*reason).to_owned()).collect()
}

/// A whole number as `en-GB` writes it: «1,200».
fn grouped(count: i64) -> String {
    let digits = count.unsigned_abs().to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if count < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// A count with its noun in the right number: «1 stash», «2 stashes», «1,200 new entries».
pub(crate) fn counted(count: i64, one: &str, many: &str) -> String {
    format!("{} {}", grouped(count), if count == 1 { one } else { many })
}

/// Names in a short list: «CI», «CI and Lint», «CI, Lint and Deploy».
pub(crate) fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The first characters of a commit as written, as many as the window shows.
pub(crate) fn short(commit: Option<&String>) -> String {
    commit.map_or_else(
        || "unknown".to_owned(),
        |commit| commit.chars().take(12).collect(),
    )
}

/// A time that cannot be read compares as nothing, as `Date.parse` gives NaN in the window.
fn millis(value: &str) -> Option<i64> {
    parse_time(value, "A time").ok()
}

/// What a status page read with a repository says for `status_old`.
fn status_text(reading: Option<&TextReading>) -> String {
    let page = reading.and_then(|reading| reading.status_page.clone());
    let Some(page) = page else {
        return "its status page was not read".to_owned();
    };
    let path = page.path;
    if page.section.is_none() {
        let why = page
            .detail
            .as_deref()
            .map_or("it could not be read", |detail| {
                detail.strip_suffix('.').unwrap_or(detail)
            })
            .to_owned();
        return format!("its status page ({path}) says nothing DevHQ reads: {why}");
    }
    let (Some(reviewed), Some(read_at)) = (
        page.reviewed_on,
        reading.and_then(|reading| millis(&reading.observed_at)),
    ) else {
        return format!("its status page ({path}) gives no «Revisado» date DevHQ reads");
    };
    let days = millis(&format!("{reviewed}T00:00:00Z"))
        .map_or(0, |reviewed_at| (read_at - reviewed_at) / DAY_MS);
    format!(
        "its status page ({path}) was last reviewed on {reviewed}, {} before it was read",
        counted(days, "day", "days")
    )
}

/// What a repository's reading says for one reason.
fn repository_text(reason: &str, reading: Option<&TextReading>) -> String {
    match reason {
        "main_failing" => {
            let failed: Vec<String> = reading
                .and_then(|reading| reading.workflows.as_ref())
                .into_iter()
                .flatten()
                .filter(|run| crate::github::FAILED.contains(&run.conclusion.as_str()))
                .map(|run| run.workflow.clone())
                .collect();
            let branch = reading
                .and_then(|reading| reading.default_branch.as_deref())
                .unwrap_or("the default branch");
            format!("{} did not pass on {branch}", listed(&failed))
        }
        "pr_waiting" => {
            let read_at = reading.and_then(|reading| millis(&reading.observed_at));
            let waiting: Vec<&TextPullRequest> = reading
                .and_then(|reading| reading.pull_requests.as_ref())
                .into_iter()
                .flatten()
                .filter(|pull| {
                    matches!((read_at, millis(&pull.updated_at)),
                        (Some(read), Some(updated)) if read - updated > WAITING_MS)
                })
                .collect();
            let numbers: Vec<String> = waiting
                .iter()
                .map(|pull| format!("#{}", pull.number))
                .collect();
            let drafts = waiting.iter().filter(|pull| pull.draft).count() as i64;
            format!(
                "{} unchanged for more than {} ({}){}",
                counted(waiting.len() as i64, "pull request", "pull requests"),
                counted(WAITING_MS / DAY_MS, "day", "days"),
                listed(&numbers),
                if drafts > 0 {
                    format!(", {} among them", counted(drafts, "draft", "drafts"))
                } else {
                    String::new()
                }
            )
        }
        "not_found" => format!(
            "not read: {}",
            reading
                .and_then(|reading| reading.detail.as_deref())
                .map_or("GitHub did not answer", |detail| detail
                    .strip_suffix('.')
                    .unwrap_or(detail))
        ),
        "status_old" => status_text(reading),
        "never_read" => "never read on GitHub".to_owned(),
        "old_reading" => format!(
            "read more than {} ago",
            counted(OLD_READING_MS / DAY_MS, "day", "days")
        ),
        other => other.to_owned(),
    }
}

/// What a copy's or an installation's reading says for one reason.
fn reading_text(reason: &str, facts: &TextFacts) -> String {
    let reading = facts.reading.as_ref();
    let count = |pick: fn(&TextReading) -> Option<i64>| reading.and_then(pick).unwrap_or(0);
    match reason {
        "operation" => format!(
            "a {} left halfway",
            reading
                .and_then(|reading| reading.operation.as_deref())
                .map_or_else(|| "git operation".to_owned(), |op| op.replacen('_', "-", 1))
        ),
        "changes" => [
            (count(|r| r.changed), "changed file", "changed files"),
            (count(|r| r.untracked), "new entry", "new entries"),
            (
                count(|r| r.unverifiable),
                "unverifiable file",
                "unverifiable files",
            ),
        ]
        .into_iter()
        .filter(|(count, _, _)| *count != 0)
        .map(|(count, one, many)| counted(count, one, many))
        .collect::<Vec<_>>()
        .join(", "),
        "unpublished" => {
            let commits = count(|r| r.unpublished_on_head) + count(|r| r.unpublished_elsewhere);
            let number = if commits > UNPUBLISHED_LIMIT {
                format!("{UNPUBLISHED_LIMIT}+")
            } else {
                commits.to_string()
            };
            format!(
                "{number} {} on no remote",
                if commits == 1 { "commit" } else { "commits" }
            )
        }
        "stashes" => counted(count(|r| r.stashes), "stash", "stashes"),
        "gone_branches" => {
            let commits = count(|r| r.unpublished_gone);
            let number = if commits > UNPUBLISHED_LIMIT {
                format!("{UNPUBLISHED_LIMIT}+")
            } else {
                commits.to_string()
            };
            format!(
                "{number} {} on branches whose remote branch was deleted (perhaps merged already)",
                if commits == 1 { "commit" } else { "commits" }
            )
        }
        "version_differs" => format!(
            "the file declared {}, the inventory {}",
            reading
                .and_then(|reading| reading.product_version.as_deref())
                .unwrap_or("a version"),
            facts.declared_version.as_deref().unwrap_or("none")
        ),
        "not_installed" => {
            let against = facts.against_copy.as_ref();
            if against.is_some_and(|against| against.state == "newer_commits") {
                "the local copy held a commit newer than the installed file".to_owned()
            } else {
                format!(
                    "the installed build is commit {}, the local copy's HEAD was {}",
                    short(against.and_then(|against| against.installed_commit.as_ref())),
                    short(against.and_then(|against| against.copy_head.as_ref()))
                )
            }
        }
        "main_ahead" => {
            let against = facts.against_main.clone().unwrap_or_default();
            let commits = format!(
                "{}{}",
                if against.at_least { "at least " } else { "" },
                counted(against.commits.unwrap_or(0), "commit", "commits")
            );
            let branch = if against.branch.is_empty() {
                "the default branch"
            } else {
                against.branch.as_str()
            };
            match (facts.kind.as_str(), against.state.as_str()) {
                ("localCopy", _) => format!("{branch} on GitHub had {commits} it did not have"),
                (_, "newer_commits") => {
                    format!("{branch} on GitHub had {commits} newer than the installed file")
                }
                _ => format!("{branch} on GitHub had {commits} after the installed build"),
            }
        }
        "not_found" => "not found where declared, or not readable".to_owned(),
        "never_read" => "never read on this computer".to_owned(),
        "old_reading" => format!(
            "read more than {} ago",
            counted(OLD_READING_MS / DAY_MS, "day", "days")
        ),
        other => other.to_owned(),
    }
}

/// Each reason of an item in a few words, in the order of its reasons.
pub fn says(facts: &TextFacts) -> Vec<String> {
    facts
        .reasons
        .iter()
        .map(|reason| {
            if facts.kind == "repository" {
                repository_text(reason, facts.reading.as_ref())
            } else {
                reading_text(reason, facts)
            }
        })
        .collect()
}

/// How long before `now` (milliseconds since the Unix epoch) a reading was made: «just now»,
/// «5 min ago», «3 hours ago», «2 days ago». Minutes round half up, as `Math.round` does in the
/// window; a reading after `now` can only come from a clock that changed, and says so. None when
/// the time cannot be read, which a stored reading never has.
pub fn read_ago(observed_at: &str, now: i64) -> Option<String> {
    let elapsed = now - millis(observed_at)?;
    let minutes = (elapsed as f64 / 60_000.0 + 0.5).floor() as i64;
    let hours = minutes / 60;
    let days = hours / 24;
    Some(if minutes < 0 {
        "after now, by this computer's clock".to_owned()
    } else if minutes < 1 {
        "just now".to_owned()
    } else if minutes < 60 {
        format!("{minutes} min ago")
    } else if hours < 24 {
        format!("{} ago", counted(hours, "hour", "hours"))
    } else {
        format!("{} ago", counted(days, "day", "days"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_contract::fixtures;

    #[derive(Deserialize)]
    struct Entry {
        #[serde(flatten)]
        facts: TextFacts,
        says: Vec<String>,
        read: Option<String>,
    }

    #[derive(Deserialize)]
    struct Case {
        now: String,
        entries: Vec<Entry>,
    }

    #[test]
    fn says_every_pending_text_fixture_as_the_window_does() {
        let cases = fixtures("pending-text");
        assert!(!cases.is_empty());
        for (name, case) in cases {
            let case: Case = serde_json::from_value(case).unwrap_or_else(|error| {
                panic!("contract/pending-text/{name}.json: {error}");
            });
            let now = parse_time(&case.now, "now").unwrap();
            for (index, entry) in case.entries.iter().enumerate() {
                assert_eq!(says(&entry.facts), entry.says, "{name}, entry {index}");
                assert_eq!(
                    entry
                        .facts
                        .reading
                        .as_ref()
                        .and_then(|reading| read_ago(&reading.observed_at, now)),
                    entry.read,
                    "{name}, entry {index}"
                );
            }
        }
    }

    #[test]
    fn groups_thousands_as_the_window_does() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000), "1,000");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(grouped(-1_200), "-1,200");
    }

    #[test]
    fn a_time_that_cannot_be_read_has_no_age() {
        assert_eq!(read_ago("yesterday", 0), None);
    }
}
