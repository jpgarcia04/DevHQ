import type { Channel } from '@tauri-apps/api/core'
import { sameSubject, subjectsOf } from '@/domain/evidence'
import type { EntityRef, Observation, RecordedEvent } from '@/domain/models'
import type {
  AgentAccess,
  GithubToken,
  ScheduledReading,
  BackupFolder,
  CopyReading,
  Installation,
  InstallationBuild,
  GithubReading,
  GithubRepository,
  InstallationReading,
  InstallationReadingPage,
  DataLocation,
  EventPage,
  InventoryApplication,
  InventoryResource,
  InventorySnapshot,
  LocalCopy,
  MonitorStatus,
  ObservationPage,
  ReadingPage,
  SharedRepository,
  ThisWorkstation,
  UpgradeInspection,
} from '@/features/inventory/inventory-api'
import type { PreviewDatabase } from './sample'

/** As in the native process: automated results per system in a snapshot, and per page. */
const limit = 200

/** Where the native process would keep the inventory, on Windows. */
const folder = 'C:\\Users\\you\\DevHQ'

/** Answers every write: the preview has nothing to write to. */
export const readOnly = {
  code: 'preview_read_only',
  message: 'This preview shows sample data and has no database: nothing was saved.',
}

const invalid = (message: string) => ({ code: 'invalid_input', message })

/**
 * Newest first, as the native queries order them: by time, then by when it was recorded, then
 * by the order it was recorded in (the rowid).
 */
function newestFirst<T>(items: T[], time: (item: T) => string, recorded: (item: T) => string) {
  return items
    .map((item, order) => ({ item, order }))
    .sort(
      (a, b) =>
        Date.parse(time(b.item)) - Date.parse(time(a.item)) ||
        Date.parse(recorded(b.item)) - Date.parse(recorded(a.item)) ||
        b.order - a.order,
    )
    .map(({ item }) => item)
}

const byName = <T extends { id: string; name: string }>(items: T[]) =>
  [...items].sort(
    (a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.id.localeCompare(b.id),
  )

/**
 * Each repository URL more than one system declares, as the native process derives it at each
 * read: by exact equality, in the order first declared (applications, then resources, in the
 * snapshot's order), with every system that declares it.
 */
export function sharedRepositories(
  applications: InventoryApplication[],
  resources: InventoryResource[],
): SharedRepository[] {
  const found = new Map<string, EntityRef[]>()
  const systems: { subject: EntityRef; system: InventoryApplication | InventoryResource }[] = [
    ...applications.map((system) => ({
      subject: { type: 'application' as const, id: system.id },
      system,
    })),
    ...resources.map((system) => ({
      subject: { type: 'resource' as const, id: system.id },
      system,
    })),
  ]
  for (const { subject, system } of systems)
    for (const reference of system.references) {
      if (reference.kind !== 'repository') continue
      const declaring = found.get(reference.target) ?? []
      if (!declaring.some((item) => sameSubject(item, subject))) declaring.push(subject)
      found.set(reference.target, declaring)
    }
  return [...found]
    .filter(([, declaring]) => declaring.length > 1)
    .map(([target, declaring]) => ({ target, systems: declaring }))
}

/**
 * Where a remote or a repository URL points, as the native process compares them (see
 * `remotes::location`): host and path, regardless of protocol, user, port, case, surrounding
 * slashes and a trailing `.git`. Null for what is not compared: a path on disk, a remote helper.
 */
export function remoteLocation(url: string): string | null {
  const text = url.trim()
  let host: string
  let path: string
  if (/^(https?|ssh|git):\/\//i.test(text)) {
    // Read the authority by hand: the URL parser keeps unknown schemes' hosts opaque.
    const match = /^[a-z]+:\/\/(?:[^@/]*@)?([^/:]+)(?::\d+)?(\/.*)?$/i.exec(text)
    if (!match) return null
    host = match[1]!
    path = match[2] ?? ''
  } else {
    const scp = /^(?:[^@/:]+@)?([^/:]+):(.*)$/.exec(text)
    if (!scp || text.includes('::') || /^[a-z]:[\\/]/i.test(text)) return null
    host = scp[1]!
    path = scp[2]!
  }
  path = path
    .replace(/^\/+|\/+$/g, '')
    .replace(/\.git$/, '')
    .replace(/\/+$/, '')
  if (!host || !path) return null
  return `${host.toLowerCase()}/${path.toLowerCase()}`
}

/** Whether a reading found work that existed only in its copy. */
function holdsLocalWork(reading: CopyReading) {
  const some = (count: number | null) => (count ?? 0) > 0
  return (
    reading.outcome === 'read' &&
    (some(reading.unpublishedOnHead) ||
      some(reading.unpublishedElsewhere) ||
      some(reading.stashes) ||
      some(reading.changed) ||
      some(reading.untracked) ||
      some(reading.unverifiable) ||
      reading.operation !== null)
  )
}

/** A version as the native process compares it (`installations::readings::comparable`). */
function comparableVersion(version: string) {
  const text = version.trim().split('+')[0]!.trim()
  return /^[vV]\d/.test(text) ? text.slice(1) : text
}

/** Numbers and dots without the zeros at the end, or null for any other text. */
function versionNumbers(version: string) {
  if (!/^\d+(\.\d+)*$/.test(version)) return null
  const parts = version.split('.').map(Number)
  while (parts.at(-1) === 0) parts.pop()
  return parts.join('.')
}

/** Whether two versions are the same one, as the native process decides (`same_version`). */
export function sameVersion(declared: string, installed: string) {
  const [a, b] = [comparableVersion(declared), comparableVersion(installed)]
  const [numbersA, numbersB] = [versionNumbers(a), versionNumbers(b)]
  return a.toLowerCase() === b.toLowerCase() || (numbersA !== null && numbersA === numbersB)
}

/** How many readings before the newest the native process looks at (`LOOK_BACK`). */
export const lookBack = 200

/** Since when the file is the build `newest` found, as the native process derives it. */
function buildSince(
  newest: InstallationReading,
  earlier: InstallationReading[],
): InstallationBuild {
  const looked = earlier.slice(0, lookBack)
  const build: InstallationBuild = {
    sameSince: newest.observedAt,
    readings: 1,
    previous: null,
    complete: earlier.length <= lookBack,
  }
  for (const reading of looked) {
    if (reading.path !== newest.path || reading.machineId !== newest.machineId) {
      build.complete = true
      break
    }
    if (reading.sha256 === null) continue
    if (reading.sha256 === newest.sha256) {
      build.sameSince = reading.observedAt
      build.readings += 1
    } else {
      build.previous = {
        observedAt: reading.observedAt,
        sha256: reading.sha256,
        productVersion: reading.productVersion,
      }
      build.complete = true
      break
    }
  }
  return build
}

/**
 * Each installation the systems declare, with its newest reading and what the native process
 * derives from it, in the snapshot's order. `readings` are newest first.
 */
export function installations(
  applications: InventoryApplication[],
  resources: InventoryResource[],
  readings: InstallationReading[],
): Installation[] {
  const systems = [
    ...applications.map((system) => ({
      subject: { type: 'application' as const, id: system.id },
      references: system.references,
      declares: true,
      version: system.version,
    })),
    ...resources.map((system) => ({
      subject: { type: 'resource' as const, id: system.id },
      references: system.references,
      declares: false,
      version: null,
    })),
  ]
  return systems.flatMap(({ subject, references, declares, version }) =>
    references
      .filter((reference) => reference.kind === 'installation' && reference.machineId)
      .map((reference) => {
        const own = readings.filter((reading) => reading.referenceId === reference.id)
        const latest = own[0] ?? null
        const read = latest?.outcome === 'read' ? latest : null
        const compared =
          !declares || !read
            ? null
            : read.productVersion === null
              ? ('unknown' as const)
              : version === null
                ? ('undeclared' as const)
                : sameVersion(version, read.productVersion)
                  ? ('matches' as const)
                  : ('differs' as const)
        return {
          referenceId: reference.id,
          subject,
          machineId: reference.machineId!,
          path: reference.target,
          latest,
          movedSinceRead:
            !!latest &&
            (latest.path !== reference.target || latest.machineId !== reference.machineId),
          version: compared,
          build: read ? buildSince(read, own.slice(1)) : null,
          againstCopy: null,
          againstMain: null,
        }
      }),
  )
}

/** Owner and name of a repository on GitHub as the native reader accepts it (`github::repository`). */
export function onGithub(url: string): boolean {
  const match = /^https:\/\/github\.com\/([A-Za-z0-9-]{1,39})\/([A-Za-z0-9._-]+)$/.exec(url)
  if (!match) return false
  const name = match[2]!.replace(/\.git$/, '')
  return name.length >= 1 && name.length <= 100 && name !== '.' && name !== '..'
}

/** Each repository on GitHub the systems declare, with its newest reading. `readings` newest first. */
export function githubRepositories(
  applications: InventoryApplication[],
  resources: InventoryResource[],
  readings: GithubReading[],
): GithubRepository[] {
  const systems = [
    ...applications.map((system) => ({
      subject: { type: 'application' as const, id: system.id },
      references: system.references,
    })),
    ...resources.map((system) => ({
      subject: { type: 'resource' as const, id: system.id },
      references: system.references,
    })),
  ]
  return systems.flatMap(({ subject, references }) =>
    references
      .filter((reference) => reference.kind === 'repository' && onGithub(reference.target))
      .map((reference) => {
        const latest = readings.find((reading) => reading.referenceId === reference.id) ?? null
        return {
          referenceId: reference.id,
          subject,
          repository: reference.target,
          latest,
          movedSinceRead: !!latest && latest.repository !== reference.target,
        }
      }),
  )
}

/** The commit a build wrote after a `+` in its version, as the native process reads it. */
export function declaredCommit(version: string) {
  const plus = version.indexOf('+')
  if (plus < 0) return null
  const commit = version
    .slice(plus + 1)
    .trim()
    .split('.')[0]!
  return /^[0-9a-fA-F]{7,40}$/.test(commit) ? commit.toLowerCase() : null
}

/**
 * Each read installation beside the newest successful reading of a local copy of the same system
 * on the same machine, as the native process compares them (`compare_with_copies`).
 */
export function compareWithCopies(found: Installation[], copies: LocalCopy[]): Installation[] {
  return found.map((installation) => {
    const read = installation.latest?.outcome === 'read' ? installation.latest : null
    if (!read) return installation
    let newest: { copy: LocalCopy; reading: CopyReading; at: number } | null = null
    for (const copy of copies) {
      const reading = copy.latest
      if (
        !reading ||
        reading.outcome !== 'read' ||
        !sameSubject(copy.subject, installation.subject) ||
        copy.machineId !== installation.machineId
      )
        continue
      const at = Date.parse(reading.observedAt)
      if (Number.isNaN(at)) continue
      if (!newest || at > newest.at) newest = { copy, reading, at }
    }
    if (!newest) return installation
    const { copy, reading } = newest
    const installedCommit = read.productVersion ? declaredCommit(read.productVersion) : null
    const modified = read.modifiedAt ? Date.parse(read.modifiedAt) : NaN
    const lastCommit = reading.lastCommitAt ? Date.parse(reading.lastCommitAt) : NaN
    const state =
      installedCommit !== null
        ? reading.head === null
          ? ('unknown' as const)
          : reading.head.toLowerCase().startsWith(installedCommit)
            ? ('head' as const)
            : ('other_commit' as const)
        : Number.isNaN(modified) || Number.isNaN(lastCommit)
          ? ('unknown' as const)
          : lastCommit > modified
            ? ('newer_commits' as const)
            : ('not_newer' as const)
    return {
      ...installation,
      againstCopy: {
        state,
        copyReferenceId: copy.referenceId,
        copyReadingId: reading.id,
        installedCommit,
        copyHead: reading.head,
      },
    }
  })
}

/**
 * Each local copy the systems declare, with its newest reading and what the native process
 * derives from it, in the snapshot's order: applications, then resources, each in the order of its
 * references.
 */
export function localCopies(
  applications: InventoryApplication[],
  resources: InventoryResource[],
  newestReadings: CopyReading[],
): LocalCopy[] {
  const systems = [
    ...applications.map((system) => ({
      subject: { type: 'application' as const, id: system.id },
      system,
    })),
    ...resources.map((system) => ({
      subject: { type: 'resource' as const, id: system.id },
      system,
    })),
  ]
  return systems.flatMap(({ subject, system }) => {
    const declared = system.references
      .filter((reference) => reference.kind === 'repository')
      .map((reference) => remoteLocation(reference.target))
      .filter((location) => location !== null)
    return system.references
      .filter((reference) => reference.kind === 'local_copy' && reference.machineId)
      .map((reference) => {
        const latest =
          newestReadings.find((reading) => reading.referenceId === reference.id) ?? null
        const found = (latest?.remotes ?? [])
          .map((remote) => (remote.url ? remoteLocation(remote.url) : null))
          .filter((location) => location !== null)
        const repository = !found.length
          ? null
          : !declared.length
            ? ('undeclared' as const)
            : found.some((location) => declared.includes(location))
              ? ('matches' as const)
              : ('differs' as const)
        return {
          referenceId: reference.id,
          subject,
          machineId: reference.machineId!,
          path: reference.target,
          latest,
          movedSinceRead:
            latest !== null &&
            (latest.path !== reference.target || latest.machineId !== reference.machineId),
          repository,
          localWork: latest !== null && holdsLocalWork(latest),
          againstMain: null,
        }
      })
  })
}

/**
 * The read commands of the native process over sample data, with its windowing and paging
 * rules: every manual record but only the latest automated results of each system, and older
 * ones a page at a time from an anchor. Every write is refused. Only the preview loads this.
 */
export function previewBackend(database: PreviewDatabase) {
  const observations = newestFirst(
    database.observations,
    (item) => item.observedAt,
    (item) => item.recordedAt,
  )
  const events = newestFirst(
    database.events,
    (item) => item.occurredAt,
    (item) => item.recordedAt,
  )
  const readings = newestFirst(
    database.copyReadings,
    (item) => item.observedAt,
    (item) => item.recordedAt,
  )
  const installationReadings = newestFirst(
    database.installationReadings,
    (item) => item.observedAt,
    (item) => item.recordedAt,
  )
  const githubReadings = newestFirst(
    database.githubReadings,
    (item) => item.observedAt,
    (item) => item.recordedAt,
  )
  const exists = (subject: EntityRef) =>
    subjectsOf(database).some((item) => sameSubject(item, subject))
  const automated = (item: Observation | RecordedEvent) => item.source === 'http'
  const unavailable = () => {
    if (database.unavailable) throw database.unavailable
  }

  function list(): InventorySnapshot {
    unavailable()
    const kept = new Set<string>()
    const truncated: InventorySnapshot['automatedHistory']['truncated'] = []
    for (const subject of subjectsOf(database)) {
      const own = observations.filter(
        (item) => automated(item) && sameSubject(item.subject, subject),
      )
      for (const item of own.slice(0, limit)) kept.add(item.id)
      if (own.length > limit) truncated.push({ subject, since: own[limit - 1]!.observedAt })
    }
    const applications = byName(database.applications)
    const resources = byName(database.resources)
    return {
      applications,
      resources,
      sharedRepositories: sharedRepositories(applications, resources),
      localCopies: localCopies(applications, resources, readings),
      installations: compareWithCopies(
        installations(applications, resources, installationReadings),
        localCopies(applications, resources, readings),
      ),
      githubRepositories: githubRepositories(applications, resources, githubReadings),
      observations: observations.filter((item) => !automated(item) || kept.has(item.id)),
      incidents: [...database.incidents].sort(
        (a, b) => Date.parse(b.openedAt) - Date.parse(a.openedAt),
      ),
      events: events.filter(
        (item) => !automated(item) || (item.observationId !== null && kept.has(item.observationId)),
      ),
      httpChecks: database.httpChecks,
      changes: database.changes,
      changesSince: database.changesSince,
      automatedHistory: { limit, truncated },
    }
  }

  function olderObservations(subject: EntityRef, before: string): ObservationPage {
    if (!exists(subject)) throw invalid(`The ${subject.type} ${subject.id} does not exist.`)
    const anchor = observations.findIndex(
      (item) => item.id === before && sameSubject(item.subject, subject),
    )
    if (anchor === -1) throw invalid(`Observation ${before} is not one of this ${subject.type}'s.`)
    const older = observations
      .slice(anchor + 1)
      .filter((item) => automated(item) && sameSubject(item.subject, subject))
    return { observations: older.slice(0, limit), more: older.length > limit }
  }

  function olderEvents(subjects: EntityRef[], before: string): EventPage {
    if (!subjects.length) throw invalid('Choose at least one application or resource.')
    const missing = subjects.find((subject) => !exists(subject))
    if (missing) throw invalid(`The ${missing.type} ${missing.id} does not exist.`)
    const ours = (subject: EntityRef) => subjects.some((item) => sameSubject(item, subject))
    const anchor = events.findIndex((item) => item.id === before && ours(item.subject))
    if (anchor === -1) throw invalid(`Event ${before} is not one of these systems' events.`)
    const older = events.slice(anchor + 1).filter((item) => automated(item) && ours(item.subject))
    return { events: older.slice(0, limit), more: older.length > limit }
  }

  function olderReadings(subject: EntityRef, before: string | null): ReadingPage {
    if (!exists(subject)) throw invalid(`The ${subject.type} ${subject.id} does not exist.`)
    const own = readings.filter((item) => sameSubject(item.subject, subject))
    const anchor = before === null ? -1 : own.findIndex((item) => item.id === before)
    if (before !== null && anchor === -1)
      throw invalid(`Reading ${before} is not one of this ${subject.type}'s.`)
    const older = own.slice(anchor + 1)
    return { readings: older.slice(0, limit), more: older.length > limit }
  }

  function olderInstallationReadings(
    subject: EntityRef,
    before: string | null,
  ): InstallationReadingPage {
    if (!exists(subject)) throw invalid(`The ${subject.type} ${subject.id} does not exist.`)
    const own = installationReadings.filter((item) => sameSubject(item.subject, subject))
    const anchor = before === null ? -1 : own.findIndex((item) => item.id === before)
    if (before !== null && anchor === -1)
      throw invalid(`Reading ${before} is not one of this ${subject.type}'s.`)
    const older = own.slice(anchor + 1)
    return { readings: older.slice(0, limit), more: older.length > limit }
  }

  /**
   * What the native process answers when the window looks at its inventory: what it found, for
   * one it refused as outdated; the refusal itself, for one it refused otherwise; and that it
   * serves it, for one it reads.
   */
  function inspectUpgrade(): UpgradeInspection {
    if (database.upgrade) return database.upgrade
    unavailable()
    return {
      database: `${folder}\\inventory.sqlite3`,
      storedAt: null,
      state: 'current',
      storedVersion: 17,
      version: 17,
      message:
        "DevHQ serves this inventory: it is in this DevHQ's schema, with nothing to upgrade.",
      upgradable: false,
      problems: [],
      tables: [],
      fingerprint: null,
      backups: `${folder}\\backups`,
    }
  }

  /** What supervision would report: each active check due one interval after its last run. */
  function monitorStatus(): MonitorStatus {
    return {
      checks: database.httpChecks.map((check) => {
        const last = observations.find(
          (item) => automated(item) && sameSubject(item.subject, check.subject),
        )
        const next =
          last && check.monitor === 'active' && check.monitorIntervalMinutes
            ? new Date(
                Date.parse(last.observedAt) + check.monitorIntervalMinutes * 60_000,
              ).toISOString()
            : null
        return {
          subject: check.subject,
          running: false,
          lastRunAt: last?.observedAt ?? null,
          nextRunAt: next,
          lastError: null,
        }
      }),
      error: null,
      recorded: 0,
      changes: 0,
    }
  }

  return (command: string, args: Record<string, unknown> = {}): unknown => {
    switch (command) {
      case 'list_inventory':
        return list()
      case 'data_location':
        return {
          database: `${folder}\\inventory.sqlite3`,
          directory: folder,
          storedAt: null,
          previous: null,
        } satisfies DataLocation
      // Listing reads the folder, not the inventory. Backing up writes, so it is refused.
      case 'list_backups':
        return { directory: `${folder}\\backups`, files: database.backups } satisfies BackupFolder
      // The preview's sample is closed to agents; opening it writes, so it is refused.
      case 'agent_access':
        return {
          mode: 'off',
          changedAt: null,
          executable: 'C:\\Users\\Ana Ruiz\\AppData\\Local\\DevHQ\\devhq.exe',
        } satisfies AgentAccess
      // The preview keeps no token; saving or removing one writes, so it is refused.
      case 'github_token':
        return { stored: false, store: 'windows_credential_manager' } satisfies GithubToken
      // Turning it on or off writes, so it is refused.
      case 'scheduled_reading':
        return {
          state: 'off',
          task: 'DevHQ read once a day (development data)',
          starts: null,
          lastRun: null,
          lastResult: null,
          nextRun: null,
        } satisfies ScheduledReading
      case 'older_observations':
        return olderObservations(args.subject as EntityRef, args.before as string)
      case 'older_events':
        return olderEvents(args.subjects as EntityRef[], args.before as string)
      case 'watch_http_monitor':
        ;(args.channel as Channel<MonitorStatus>).onmessage(monitorStatus())
        return null
      // Choosing a workstation and reading copies write, so they are refused.
      case 'this_workstation':
        unavailable()
        return database.thisWorkstation satisfies ThisWorkstation
      case 'older_readings':
        return olderReadings(args.subject as EntityRef, (args.before as string | null) ?? null)
      case 'older_installation_readings':
        return olderInstallationReadings(
          args.subject as EntityRef,
          (args.before as string | null) ?? null,
        )
      // Looking changes nothing; upgrading writes, so it is refused like every write.
      case 'inspect_upgrade':
        return inspectUpgrade()
      default:
        throw readOnly
    }
  }
}
