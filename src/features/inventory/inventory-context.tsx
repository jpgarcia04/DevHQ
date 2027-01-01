import { createContext, useContext } from 'react'
import type { EntityRef, Observation } from '@/domain/models'
import type {
  AgentAccess,
  AgentAccessMode,
  ApplicationInput,
  Backup,
  BackupFolder,
  DataLocation,
  EventInput,
  EventPage,
  GithubToken,
  ScheduledReading,
  HttpCheckInput,
  IncidentInput,
  IncidentStatusInput,
  InventorySnapshot,
  MonitorStatus,
  ObservationInput,
  ObservationPage,
  InstallationReadingPage,
  GithubRead,
  InstallationsRead,
  ReadingPage,
  ReadOutcome,
  ResourceInput,
  ThisWorkstation,
  UpgradeInspection,
  UpgradeStep,
  Upgraded,
} from './inventory-api'

export type Mode = 'demo' | 'real'
/**
 * The window's own read when it opens. Each side holds what the native process answered, the
 * message of a call it refused (which read nothing), or null when there was nothing to read.
 */
export interface OpeningRead {
  state: 'reading' | 'done'
  copies: ReadOutcome | string | null
  installations: InstallationsRead | string | null
}

/**
 * The window's own read of the repositories on GitHub when it opens: `no_token` when none is kept,
 * so nothing was asked; otherwise what the native process answered or the message of its refusal.
 */
export interface OpeningGithub {
  state: 'reading' | 'done' | 'no_token'
  outcome: GithubRead | string | null
}

export type LoadState = 'idle' | 'loading' | 'ready' | 'error'
export interface InventoryContextValue {
  mode: Mode
  nativeAvailable: boolean
  setMode: (mode: Mode) => void
  snapshot: InventorySnapshot | null
  loadState: LoadState
  error: string | null
  /** What kind of refusal the failed load was (`schema_outdated`, `schema_newer`…), if DevHQ said. */
  errorCode: string | null
  /** Clock used to judge validity. Refreshed on load and periodically while open. */
  now: number
  reload: () => Promise<boolean>
  /** Where the database file is; it reads nothing from it, so it works when loading fails. */
  dataLocation: () => Promise<DataLocation>
  /** Copies the inventory into its backups folder; it changes nothing in the inventory. */
  backupInventory: () => Promise<Backup>
  /** The files in the backups folder; it reads none of them. */
  listBackups: () => Promise<BackupFolder>
  /** Whether agents may use the agent gate; it reads nothing else. */
  agentAccess: () => Promise<AgentAccess>
  setAgentAccess: (mode: AgentAccessMode) => Promise<AgentAccess>
  /** Whether a GitHub token is kept; it opens nothing of the inventory. */
  githubToken: () => Promise<GithubToken>
  saveGithubToken: (token: string) => Promise<GithubToken>
  removeGithubToken: () => Promise<GithubToken>
  /** Whether the system starts DevHQ's reading once a day, and turning it on or off. */
  scheduledReading: () => Promise<ScheduledReading>
  setScheduledReading: (on: boolean) => Promise<ScheduledReading>
  saveResource: (input: ResourceInput) => Promise<void>
  saveApplication: (input: ApplicationInput) => Promise<void>
  deleteApplication: (id: string) => Promise<void>
  deleteResource: (id: string) => Promise<void>
  recordObservation: (input: ObservationInput) => Promise<void>
  /** Reads automated observations the snapshot left out; it writes nothing. */
  olderObservations: (subject: EntityRef, before: string) => Promise<ObservationPage>
  /** Reads automated events a timeline left out; it writes nothing. */
  olderEvents: (subjects: EntityRef[], before: string) => Promise<EventPage>
  openIncident: (input: IncidentInput) => Promise<void>
  updateIncidentStatus: (input: IncidentStatusInput) => Promise<void>
  recordEvent: (input: EventInput) => Promise<void>
  saveHttpCheck: (input: HttpCheckInput) => Promise<void>
  removeHttpCheck: (subject: EntityRef) => Promise<void>
  setHttpCheckPaused: (subject: EntityRef, paused: boolean) => Promise<void>
  /** Runs the subject's HTTP check once; resolves with the observation it recorded. */
  runHttpCheck: (subject: EntityRef) => Promise<Observation>
  /** Subject keys whose HTTP check was asked to run from this window. */
  checking: string[]
  /** Supervision as the native process reports it; null until it first reports. */
  monitor: MonitorStatus | null
  /** The window could not receive supervision status. */
  monitorError: string | null
  /**
   * Which workstation this computer is, asked of the native process apart from the inventory
   * after each read of it, since whether the choice holds depends on the inventory. Null until
   * it answers, or when it could not.
   */
  thisWorkstation: ThisWorkstation | null
  /** The window could not ask which workstation this computer is. */
  workstationError: string | null
  /** Chooses an existing workstation as this computer; null forgets the choice. */
  setThisWorkstation: (resourceId: string | null) => Promise<ThisWorkstation>
  /**
   * Reads, now, the local copies named, or (null) every one of this workstation but those of
   * archived applications; resolves once the reloaded inventory shows what was kept.
   */
  readCopies: (referenceIds: string[] | null) => Promise<ReadOutcome>
  /** Reference ids of the local copies this window asked to read and that are being read. */
  readingCopies: string[]
  /** Reads a system's readings, a page at a time; it writes nothing. */
  olderReadings: (subject: EntityRef, before: string | null) => Promise<ReadingPage>
  /**
   * Reads, now, the installations named, or (null) every one of this workstation but those of
   * archived applications; resolves once the reloaded inventory shows what was kept.
   */
  readInstallations: (referenceIds: string[] | null) => Promise<InstallationsRead>
  /** Reference ids of the installations this window asked to read and that are being read. */
  readingInstallations: string[]
  /** Reads a system's readings of its installations, a page at a time; it writes nothing. */
  olderInstallationReadings: (
    subject: EntityRef,
    before: string | null,
  ) => Promise<InstallationReadingPage>
  /**
   * What the window read by itself the first time it knew which workstation this computer is,
   * once it opened: every copy and installation of this workstation, as Read all reads them. Null
   * until it tried.
   */
  openingRead: OpeningRead | null
  /**
   * Reads on GitHub, now, the repositories named, or (null) every one of every system but archived
   * applications, with the kept token; resolves once the reloaded inventory shows what was kept.
   */
  readGithub: (referenceIds: string[] | null) => Promise<GithubRead>
  /** Whether this window is reading GitHub. */
  readingGithub: boolean
  /** What the window read on GitHub by itself once it opened. Null until it tried. */
  openingGithub: OpeningGithub | null
  /** Looks at the inventory the window refused as outdated; it changes none of its files. */
  inspectUpgrade: () => Promise<UpgradeInspection>
  /**
   * Backs up and upgrades that inventory if it is still exactly what the person was shown; the
   * window serves it once this resolves, and shows it after `reload`.
   */
  upgradeInventory: (
    from: number,
    fingerprint: string,
    onStep: (step: UpgradeStep) => void,
  ) => Promise<Upgraded>
  /** What the person's upgrade did, kept until dismissed; null when nothing was upgraded. */
  upgraded: Upgraded | null
  dismissUpgraded: () => void
}

export const InventoryContext = createContext<InventoryContextValue | null>(null)

export function useInventory() {
  const value = useContext(InventoryContext)
  if (!value) throw new Error('InventoryProvider is missing')
  return value
}
