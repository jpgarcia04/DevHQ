import { useCallback, useEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { subjectKey } from '@/domain/evidence'
import type { EntityRef, Observation } from '@/domain/models'
import {
  inventoryApi,
  inventoryError,
  inventoryErrorCode,
  type GithubRead,
  type InstallationsRead,
  type InventorySnapshot,
  type MonitorStatus,
  type ReadOutcome,
  type ThisWorkstation,
  type UpgradeStep,
  type Upgraded,
} from './inventory-api'
import {
  InventoryContext,
  type LoadState,
  type Mode,
  type OpeningGithub,
  type OpeningRead,
} from './inventory-context'
import { readAllInstallations } from './installations'
import { readAllTargets } from './local-copies'

const nativeAvailable = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
// Re-evaluates validity while the window stays open. It reads no data and runs no checks:
// supervision is planned and run by the native process, which pushes its status here.
const clockInterval = 30_000

export function InventoryProvider({ children }: { children: ReactNode }) {
  const [mode, setMode] = useState<Mode>(nativeAvailable ? 'real' : 'demo')
  const [snapshot, setSnapshot] = useState<InventorySnapshot | null>(null)
  const [loadState, setLoadState] = useState<LoadState>('idle')
  const [error, setError] = useState<string | null>(null)
  const [errorCode, setErrorCode] = useState<string | null>(null)
  const [now, setNow] = useState(() => Date.now())
  const [checking, setChecking] = useState<string[]>([])
  const [monitor, setMonitor] = useState<MonitorStatus | null>(null)
  const [monitorError, setMonitorError] = useState<string | null>(null)
  const [thisWorkstation, setThisWorkstation] = useState<ThisWorkstation | null>(null)
  const [workstationError, setWorkstationError] = useState<string | null>(null)
  const [readingCopies, setReadingCopies] = useState<string[]>([])
  const [readingInstallations, setReadingInstallations] = useState<string[]>([])
  const [upgraded, setUpgraded] = useState<Upgraded | null>(null)
  const [openingRead, setOpeningRead] = useState<OpeningRead | null>(null)
  // The window reads this workstation's copies and installations once, when it opens.
  const openingReadStarted = useRef(false)
  const [readingGithub, setReadingGithub] = useState(false)
  const [openingGithub, setOpeningGithub] = useState<OpeningGithub | null>(null)
  // And the repositories on GitHub once, when it opens, whatever this computer is.
  const openingGithubStarted = useRef(false)
  // What the last status said, to tell when the inventory may have changed since.
  const seen = useRef<{ recorded: number; changes: number } | null>(null)
  // Reads overlap: a quiet read can still be in flight when a write's reload starts, and answer
  // after it. Each read takes a ticket; an answer older than one already applied is dropped,
  // so the window never goes back to a state from before a write it has shown.
  const issued = useRef(0)
  const applied = useRef(0)
  // Only the latest question about this workstation is answered on screen.
  const asked = useRef(0)

  // Kept apart from the inventory: the list stays as the native process gives it, and a failure
  // here leaves the inventory shown. Asked after each read, because whether the choice holds (the
  // resource exists and is a workstation) depends on the inventory.
  const askWorkstation = useCallback(async () => {
    const question = ++asked.current
    try {
      const answer = await inventoryApi.thisWorkstation()
      if (question !== asked.current) return
      setThisWorkstation(answer)
      setWorkstationError(null)
    } catch (cause) {
      if (question !== asked.current) return
      setThisWorkstation(null)
      setWorkstationError(inventoryError(cause))
    }
  }, [])

  const read = useCallback(async () => {
    const ticket = ++issued.current
    try {
      const next = await inventoryApi.list()
      if (ticket > applied.current) {
        applied.current = ticket
        setSnapshot(next)
        setNow(Date.now())
        setError(null)
        setErrorCode(null)
        setLoadState('ready')
        void askWorkstation()
      }
      return true
    } catch (cause) {
      if (ticket > applied.current) {
        applied.current = ticket
        setSnapshot(null)
        setError(inventoryError(cause))
        setErrorCode(inventoryErrorCode(cause))
        setLoadState('error')
      }
      return false
    }
  }, [askWorkstation])

  const reload = useCallback(async () => {
    setLoadState('loading')
    setError(null)
    return read()
  }, [read])

  // New evidence from a scheduled run, or a change another process committed, appears without
  // a loading state, so the page, open forms and expanded records stay as they are. A failure is
  // shown like any failed load.
  const refresh = useCallback(() => void read(), [read])

  useEffect(() => {
    if (mode !== 'real') return
    Promise.resolve().then(() => void reload())
    const timer = window.setInterval(() => setNow(Date.now()), clockInterval)
    return () => window.clearInterval(timer)
  }, [mode, reload])

  useEffect(() => {
    if (mode !== 'real') return
    let current = true
    seen.current = null
    inventoryApi
      .watchHttpMonitor((status) => {
        if (!current) return
        setMonitor(status)
        setMonitorError(null)
        // Runs that recorded evidence, or commits by other connections, since the last status:
        // read the inventory again. The first status compares with launch, when both were 0.
        const before = seen.current ?? { recorded: 0, changes: 0 }
        if (status.recorded !== before.recorded || status.changes !== before.changes) refresh()
        seen.current = { recorded: status.recorded, changes: status.changes }
      })
      .catch((cause) => {
        if (current) setMonitorError(inventoryError(cause))
      })
    return () => {
      current = false
    }
  }, [mode, refresh])

  // A write is only reported as done once the reloaded snapshot shows it.
  const persist = async (write: Promise<unknown>, record: string) => {
    await write
    if (!(await reload()))
      throw new Error(`${record} saved, but the inventory could not be reloaded. Retry loading it.`)
  }

  // The request runs in the native process; the window stays usable while it does.
  const runHttpCheck = async (subject: EntityRef) => {
    const key = subjectKey(subject)
    setChecking((current) => [...current, key])
    try {
      let observation: Observation
      try {
        observation = await inventoryApi.runHttpCheck(subject)
      } catch (cause) {
        // Rust stores an observation and its event in one transaction and only then
        // answers, so a rejected call means DevHQ failed and nothing was stored.
        const message = inventoryError(cause)
        const sentence = /[.!?]$/.test(message) ? message : `${message}.`
        throw new Error(`${sentence} No observation was recorded.`, { cause })
      }
      if (!(await reload()))
        throw new Error(
          'The HTTP check result was saved, but the inventory could not be reloaded. Retry loading it.',
        )
      return observation
    } finally {
      setChecking((current) => current.filter((item) => item !== key))
    }
  }

  // Each copy is read in a confined process of its own, one after another, up to 30 s each; the
  // window stays usable meanwhile.
  const readCopies = async (referenceIds: string[] | null) => {
    const ids =
      referenceIds ??
      (snapshot ? readAllTargets(snapshot, thisWorkstation).map((copy) => copy.referenceId) : [])
    setReadingCopies((current) => [...current, ...ids])
    try {
      let outcome: ReadOutcome
      try {
        outcome = await inventoryApi.readCopies(referenceIds)
      } catch (cause) {
        // Before reading, the native process checks what was asked and answers; a copy it could
        // not read once it started is in the outcome's failures. So a rejected call read nothing.
        const message = inventoryError(cause)
        const sentence = /[.!?]$/.test(message) ? message : `${message}.`
        throw new Error(`${sentence} Nothing was read.`, { cause })
      }
      setThisWorkstation(outcome.thisWorkstation)
      setWorkstationError(null)
      if (!(await reload()))
        throw new Error(
          'The readings were kept, but the inventory could not be reloaded. Retry loading it.',
        )
      return outcome
    } finally {
      setReadingCopies((current) => {
        const left = [...current]
        // One entry per request: a copy asked for twice stays marked until both are done.
        for (const id of ids) {
          const index = left.indexOf(id)
          if (index >= 0) left.splice(index, 1)
        }
        return left
      })
    }
  }

  // Each installation's file is read as data in a confined process of its own, one after another,
  // up to 30 s each; the window stays usable meanwhile.
  const readInstallations = async (referenceIds: string[] | null) => {
    const ids =
      referenceIds ??
      (snapshot
        ? readAllInstallations(snapshot, thisWorkstation).map((item) => item.referenceId)
        : [])
    setReadingInstallations((current) => [...current, ...ids])
    try {
      let outcome: InstallationsRead
      try {
        outcome = await inventoryApi.readInstallations(referenceIds)
      } catch (cause) {
        // As with copies: a rejected call read nothing; a file DevHQ could not read once it
        // started is in the outcome's failures.
        const message = inventoryError(cause)
        const sentence = /[.!?]$/.test(message) ? message : `${message}.`
        throw new Error(`${sentence} Nothing was read.`, { cause })
      }
      setThisWorkstation(outcome.thisWorkstation)
      setWorkstationError(null)
      if (!(await reload()))
        throw new Error(
          'The readings were kept, but the inventory could not be reloaded. Retry loading it.',
        )
      return outcome
    } finally {
      setReadingInstallations((current) => {
        const left = [...current]
        // One entry per request: an installation asked for twice stays marked until both are done.
        for (const id of ids) {
          const index = left.indexOf(id)
          if (index >= 0) left.splice(index, 1)
        }
        return left
      })
    }
  }

  // When the window opens, and as soon as it knows which workstation this computer is, it reads
  // every copy and installation of this workstation once, as Read all would, so that pending work
  // rests on fresh readings without anyone asking. Copies first, then installations, one call at a
  // time; the window stays usable meanwhile. It never reads again by itself: Read and Read all do.
  const readWhenOpening = async (copies: boolean, installations: boolean) => {
    const outcome = async <T,>(wanted: boolean, read: () => Promise<T>) => {
      if (!wanted) return null
      try {
        return await read()
      } catch (cause) {
        return inventoryError(cause)
      }
    }
    setOpeningRead({ state: 'reading', copies: null, installations: null })
    const copiesRead = await outcome(copies, () => readCopies(null))
    setOpeningRead({ state: 'reading', copies: copiesRead, installations: null })
    const installationsRead = await outcome(installations, () => readInstallations(null))
    setOpeningRead({ state: 'done', copies: copiesRead, installations: installationsRead })
  }
  useEffect(() => {
    if (mode !== 'real' || loadState !== 'ready' || !snapshot || !thisWorkstation?.resourceId)
      return
    if (openingReadStarted.current) return
    openingReadStarted.current = true
    const copies = readAllTargets(snapshot, thisWorkstation).length > 0
    const installations = readAllInstallations(snapshot, thisWorkstation).length > 0
    if (copies || installations)
      Promise.resolve().then(() => void readWhenOpening(copies, installations))
    // Once per window, so the read functions of later renders are never needed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, loadState, snapshot, thisWorkstation])

  // The repositories are read one after another, each within 30 s; the window stays usable.
  const readGithub = async (referenceIds: string[] | null) => {
    setReadingGithub(true)
    try {
      let outcome: GithubRead
      try {
        outcome = await inventoryApi.readGithub(referenceIds)
      } catch (cause) {
        // A refused call read nothing; what GitHub refused once asked is a reading, and kept.
        const message = inventoryError(cause)
        const sentence = /[.!?]$/.test(message) ? message : `${message}.`
        throw new Error(`${sentence} Nothing was read.`, { cause })
      }
      if (!(await reload()))
        throw new Error(
          'The readings were kept, but the inventory could not be reloaded. Retry loading it.',
        )
      return outcome
    } finally {
      setReadingGithub(false)
    }
  }

  // Once per window, as soon as the inventory is shown: if it names repositories on GitHub and a
  // token is kept, every one of them is read, as Read GitHub would. Without a token nothing is
  // asked, and Pending work says why. It never reads again by itself.
  useEffect(() => {
    if (mode !== 'real' || loadState !== 'ready' || !snapshot) return
    if (openingGithubStarted.current) return
    openingGithubStarted.current = true
    const archived = new Set(
      snapshot.applications.filter((app) => app.lifecycle === 'archived').map((app) => app.id),
    )
    const wanted = snapshot.githubRepositories.some(
      (repository) =>
        repository.subject.type === 'resource' || !archived.has(repository.subject.id),
    )
    if (!wanted) return
    Promise.resolve().then(async () => {
      try {
        const token = await inventoryApi.githubToken()
        if (!token.stored) {
          setOpeningGithub({ state: 'no_token', outcome: null })
          return
        }
        setOpeningGithub({ state: 'reading', outcome: null })
        setOpeningGithub({ state: 'done', outcome: await readGithub(null) })
      } catch (cause) {
        setOpeningGithub({ state: 'done', outcome: inventoryError(cause) })
      }
    })
    // Once per window, so the read function of later renders is never needed.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, loadState, snapshot])

  // Once committed, the native process serves the inventory: reading it again shows it, with what
  // the upgrade did above it, which supervision's first reloads must not take away.
  const upgradeInventory = async (
    from: number,
    fingerprint: string,
    onStep: (step: UpgradeStep) => void,
  ) => {
    const outcome = await inventoryApi.upgradeInventory(from, fingerprint, onStep)
    setUpgraded(outcome)
    await reload()
    return outcome
  }

  const chooseWorkstation = async (resourceId: string | null) => {
    const answer = await inventoryApi.setThisWorkstation(resourceId)
    asked.current++
    setThisWorkstation(answer)
    setWorkstationError(null)
    return answer
  }

  return (
    <InventoryContext.Provider
      value={{
        mode,
        nativeAvailable,
        setMode,
        snapshot,
        loadState,
        error,
        errorCode,
        now,
        reload,
        dataLocation: inventoryApi.dataLocation,
        backupInventory: inventoryApi.backupInventory,
        listBackups: inventoryApi.listBackups,
        agentAccess: inventoryApi.agentAccess,
        setAgentAccess: inventoryApi.setAgentAccess,
        githubToken: inventoryApi.githubToken,
        saveGithubToken: inventoryApi.saveGithubToken,
        removeGithubToken: inventoryApi.removeGithubToken,
        scheduledReading: inventoryApi.scheduledReading,
        setScheduledReading: inventoryApi.setScheduledReading,
        saveResource: (input) => persist(inventoryApi.saveResource(input), 'Resource'),
        saveApplication: (input) => persist(inventoryApi.saveApplication(input), 'Application'),
        deleteApplication: (id) =>
          persist(inventoryApi.deleteApplication(id), 'Application deletion'),
        deleteResource: (id) => persist(inventoryApi.deleteResource(id), 'Resource deletion'),
        recordObservation: (input) => persist(inventoryApi.recordObservation(input), 'Observation'),
        olderObservations: inventoryApi.olderObservations,
        olderEvents: inventoryApi.olderEvents,
        openIncident: (input) => persist(inventoryApi.openIncident(input), 'Incident'),
        updateIncidentStatus: (input) =>
          persist(inventoryApi.updateIncidentStatus(input), 'Incident change'),
        recordEvent: (input) => persist(inventoryApi.recordEvent(input), 'Event'),
        saveHttpCheck: (input) => persist(inventoryApi.saveHttpCheck(input), 'HTTP check'),
        removeHttpCheck: (subject) =>
          persist(inventoryApi.removeHttpCheck(subject), 'HTTP check removal'),
        setHttpCheckPaused: (subject, paused) =>
          persist(inventoryApi.setHttpCheckPaused(subject, paused), paused ? 'Pause' : 'Resume'),
        runHttpCheck,
        checking,
        monitor,
        monitorError,
        thisWorkstation,
        workstationError,
        setThisWorkstation: chooseWorkstation,
        readCopies,
        readingCopies,
        openingRead,
        readGithub,
        readingGithub,
        openingGithub,
        olderReadings: inventoryApi.olderReadings,
        readInstallations,
        readingInstallations,
        olderInstallationReadings: inventoryApi.olderInstallationReadings,
        inspectUpgrade: inventoryApi.inspectUpgrade,
        upgradeInventory,
        upgraded,
        dismissUpgraded: () => setUpgraded(null),
      }}
    >
      {children}
    </InventoryContext.Provider>
  )
}
