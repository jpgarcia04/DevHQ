import { counted } from '@/shared/count'
import { unpublishedText } from './local-copies'
import {
  failedConclusions,
  oldReadingMs,
  waitingMs,
  type PendingItem,
  type PendingReason,
} from './pending'

/**
 * Pending work in words: each reason of an item in a few words, from the reading it rests on, and
 * how long ago that reading was made. Overview shows these sentences, and the agent gate gives the
 * same ones beside each item (`src-tauri/src/pending/text.rs`), so that an agent, or a small model,
 * repeats what DevHQ says instead of decoding reasons and computing ages from timestamps. Both
 * sides are held to the same fixtures in `contract/pending-text/`.
 */

const day = 24 * 60 * 60 * 1000

/** What the sentences need of an item's newest reading: a copy's, an installation's or GitHub's. */
export interface PendingTextReading {
  observedAt: string
  operation?: string | null
  changed?: number | null
  untracked?: number | null
  unverifiable?: number | null
  unpublishedOnHead?: number | null
  unpublishedElsewhere?: number | null
  stashes?: number | null
  productVersion?: string | null
  detail?: string | null
  defaultBranch?: string | null
  workflows?: { workflow: string; conclusion: string }[] | null
  pullRequests?: { number: number; updatedAt: string; draft: boolean }[] | null
  unpublishedGone?: number | null
  statusPage?: {
    path: string
    section: string | null
    detail: string | null
    reviewedOn: string | null
  } | null
}

export interface PendingTextFacts {
  kind: PendingItem['kind']
  reasons: PendingReason[]
  reading: PendingTextReading | null
  /** An installation's: the version its application declares in the inventory. */
  declaredVersion?: string | null
  /** An installation's: how the installed build compared with a local copy. */
  againstCopy?: { state: string; installedCommit?: string | null; copyHead?: string | null } | null
  /** A copy's or an installation's: how it compared with the default branch on GitHub. */
  againstMain?: {
    state: string
    commits?: number | null
    atLeast?: boolean
    branch?: string
  } | null
}

/** Names in a short list: «CI», «CI and Lint», «CI, Lint and Deploy». */
function listed(names: string[]) {
  return names.length < 2
    ? (names[0] ?? '')
    : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`
}

/** What a status page read with a repository says for `status_old`. */
function statusText(reading: PendingTextReading | null) {
  const page = reading?.statusPage
  if (!page) return 'its status page was not read'
  if (page.section === null)
    return `its status page (${page.path}) says nothing DevHQ reads: ${page.detail?.replace(/\.$/, '') ?? 'it could not be read'}`
  if (page.reviewedOn === null || !reading)
    return `its status page (${page.path}) gives no «Revisado» date DevHQ reads`
  // Whole days, cut toward zero as the gate's integer division does.
  const days = Math.trunc(
    (Date.parse(reading.observedAt) - Date.parse(`${page.reviewedOn}T00:00:00Z`)) / day,
  )
  return `its status page (${page.path}) was last reviewed on ${page.reviewedOn}, ${counted(days, 'day')} before it was read`
}

/** What a repository's reading says for one reason. */
function repositoryText(reason: PendingReason, reading: PendingTextReading | null) {
  switch (reason) {
    case 'main_failing': {
      const failed = (reading?.workflows ?? []).filter((run) =>
        failedConclusions.includes(run.conclusion),
      )
      return `${listed(failed.map((run) => run.workflow))} did not pass on ${reading?.defaultBranch ?? 'the default branch'}`
    }
    case 'pr_waiting': {
      const readAt = reading ? Date.parse(reading.observedAt) : 0
      const waiting = (reading?.pullRequests ?? []).filter(
        (pull) => readAt - Date.parse(pull.updatedAt) > waitingMs,
      )
      const drafts = waiting.filter((pull) => pull.draft).length
      return `${counted(waiting.length, 'pull request')} unchanged for more than ${counted(waitingMs / day, 'day')} (${listed(waiting.map((pull) => `#${pull.number}`))})${drafts ? `, ${counted(drafts, 'draft')} among them` : ''}`
    }
    case 'status_old':
      return statusText(reading)
    case 'not_found':
      return `not read: ${reading?.detail?.replace(/\.$/, '') ?? 'GitHub did not answer'}`
    case 'never_read':
      return 'never read on GitHub'
    case 'old_reading':
      return `read more than ${counted(oldReadingMs / day, 'day')} ago`
    default:
      return reason
  }
}

/** What a copy's or an installation's reading says for one reason. */
function readingText(reason: PendingReason, facts: PendingTextFacts) {
  const reading = facts.reading
  switch (reason) {
    case 'operation':
      return `a ${reading?.operation?.replace('_', '-') ?? 'git operation'} left halfway`
    case 'changes':
      return [
        reading?.changed ? counted(reading.changed, 'changed file') : '',
        reading?.untracked ? counted(reading.untracked, 'new entry', 'new entries') : '',
        reading?.unverifiable ? counted(reading.unverifiable, 'unverifiable file') : '',
      ]
        .filter(Boolean)
        .join(', ')
    case 'unpublished': {
      const commits = (reading?.unpublishedOnHead ?? 0) + (reading?.unpublishedElsewhere ?? 0)
      return `${unpublishedText(commits)} ${commits === 1 ? 'commit' : 'commits'} on no remote`
    }
    case 'stashes':
      return counted(reading?.stashes ?? 0, 'stash', 'stashes')
    case 'gone_branches': {
      const commits = reading?.unpublishedGone ?? 0
      return `${unpublishedText(commits)} ${commits === 1 ? 'commit' : 'commits'} on branches whose remote branch was deleted (perhaps merged already)`
    }
    case 'version_differs':
      return `the file declared ${reading?.productVersion ?? 'a version'}, the inventory ${facts.declaredVersion ?? 'none'}`
    case 'not_installed':
      return facts.againstCopy?.state === 'newer_commits'
        ? 'the local copy held a commit newer than the installed file'
        : `the installed build is commit ${facts.againstCopy?.installedCommit?.slice(0, 12) ?? 'unknown'}, the local copy's HEAD was ${facts.againstCopy?.copyHead?.slice(0, 12) ?? 'unknown'}`
    case 'main_ahead': {
      const against = facts.againstMain
      const commits = `${against?.atLeast ? 'at least ' : ''}${counted(against?.commits ?? 0, 'commit')}`
      const branch = against?.branch || 'the default branch'
      if (facts.kind === 'localCopy') return `${branch} on GitHub had ${commits} it did not have`
      return against?.state === 'newer_commits'
        ? `${branch} on GitHub had ${commits} newer than the installed file`
        : `${branch} on GitHub had ${commits} after the installed build`
    }
    case 'main_failing':
    case 'pr_waiting':
    case 'status_old':
      return reason
    case 'not_found':
      return 'not found where declared, or not readable'
    case 'never_read':
      return 'never read on this computer'
    case 'old_reading':
      return `read more than ${counted(oldReadingMs / day, 'day')} ago`
  }
}

/** Each reason of an item in a few words, in the order of its reasons. */
export function pendingTexts(facts: PendingTextFacts): string[] {
  return facts.reasons.map((reason) =>
    facts.kind === 'repository'
      ? repositoryText(reason, facts.reading)
      : readingText(reason, facts),
  )
}

/**
 * How long before `now` a reading was made: «just now», «5 min ago», «3 hours ago», «2 days ago».
 * A reading after `now` can only come from a clock that changed, and says so.
 */
export function readAgo(observedAt: string, now: string | number): string {
  const minutes = Math.round((new Date(now).getTime() - new Date(observedAt).getTime()) / 60_000)
  if (minutes < 0) return "after now, by this computer's clock"
  if (minutes < 1) return 'just now'
  if (minutes < 60) return `${minutes} min ago`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} ${hours === 1 ? 'hour' : 'hours'} ago`
  const days = Math.floor(hours / 24)
  return `${days} ${days === 1 ? 'day' : 'days'} ago`
}
