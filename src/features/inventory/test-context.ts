import { vi } from 'vitest'
import type { InventoryContextValue } from './inventory-context'
import type { AgentAccessMode, ScheduledReading } from './inventory-api'

// Tests judge validity against a fixed clock instead of the machine's.
export const testNow = Date.parse('2026-09-30T12:00:00Z')
export const minutesFromNow = (minutes: number) =>
  new Date(testNow + minutes * 60_000).toISOString()

/** What the system's scheduler says of the daily reading, in `state`. */
export const dailyReading = (
  state: ScheduledReading['state'],
  rest: Partial<ScheduledReading> = {},
): ScheduledReading => ({
  state,
  task: 'DevHQ read once a day',
  starts: null,
  lastRun: null,
  lastResult: null,
  nextRun: state === 'on' ? '2026-10-01T12:00:00' : null,
  ...rest,
})

export function inventoryContext(
  overrides: Partial<InventoryContextValue> = {},
): InventoryContextValue {
  return {
    mode: 'real',
    nativeAvailable: true,
    setMode: vi.fn(),
    snapshot: {
      applications: [],
      resources: [
        {
          id: 'host-1',
          name: 'Host One',
          kind: 'server',
          description: '',
          operatingSystem: 'Linux',
          references: [],
        },
      ],
      sharedRepositories: [],
      localCopies: [],
      installations: [],
      githubRepositories: [],
      observations: [],
      incidents: [],
      events: [],
      httpChecks: [],
      changes: [],
      changesSince: null,
      automatedHistory: { limit: 200, truncated: [] },
    },
    loadState: 'ready',
    error: null,
    errorCode: null,
    now: testNow,
    reload: vi.fn(async () => true),
    dataLocation: vi.fn(async () => ({
      database: '/home/you/DevHQ/inventory.sqlite3',
      directory: '/home/you/DevHQ',
      storedAt: null,
      previous: null,
    })),
    backupInventory: vi.fn(async () => {
      throw new Error('backupInventory is not mocked in this test')
    }),
    listBackups: vi.fn(async () => ({
      directory: '/home/you/DevHQ/backups',
      files: [],
    })),
    agentAccess: vi.fn(async () => ({
      mode: 'off' as const,
      changedAt: null,
      executable: '/opt/devhq/devhq',
    })),
    setAgentAccess: vi.fn(async (mode: AgentAccessMode) => ({
      mode,
      changedAt: new Date(testNow).toISOString(),
      executable: '/opt/devhq/devhq',
    })),
    githubToken: vi.fn(async () => ({
      stored: false,
      store: 'windows_credential_manager' as const,
    })),
    saveGithubToken: vi.fn(async () => ({
      stored: true,
      store: 'windows_credential_manager' as const,
    })),
    removeGithubToken: vi.fn(async () => ({
      stored: false,
      store: 'windows_credential_manager' as const,
    })),
    scheduledReading: vi.fn(async () => dailyReading('off')),
    setScheduledReading: vi.fn(async (on: boolean) => dailyReading(on ? 'on' : 'off')),
    saveResource: vi.fn(async () => {}),
    saveApplication: vi.fn(async () => {}),
    deleteApplication: vi.fn(async () => {}),
    deleteResource: vi.fn(async () => {}),
    recordObservation: vi.fn(async () => {}),
    olderObservations: vi.fn(async () => ({ observations: [], more: false })),
    olderEvents: vi.fn(async () => ({ events: [], more: false })),
    openIncident: vi.fn(async () => {}),
    updateIncidentStatus: vi.fn(async () => {}),
    recordEvent: vi.fn(async () => {}),
    saveHttpCheck: vi.fn(async () => {}),
    removeHttpCheck: vi.fn(async () => {}),
    setHttpCheckPaused: vi.fn(async () => {}),
    runHttpCheck: vi.fn(async () => {
      throw new Error('runHttpCheck is not mocked in this test')
    }),
    checking: [],
    monitor: { checks: [], error: null, recorded: 0, changes: 0 },
    monitorError: null,
    thisWorkstation: {
      resourceId: null,
      chosenAt: null,
      problem: 'not_chosen',
      message:
        'No workstation has been chosen as this computer yet: choose one in Settings › This computer.',
      file: '/home/you/DevHQ/this-workstation.json',
      storedAt: null,
    },
    workstationError: null,
    setThisWorkstation: vi.fn(async () => {
      throw new Error('setThisWorkstation is not mocked in this test')
    }),
    readCopies: vi.fn(async () => {
      throw new Error('readCopies is not mocked in this test')
    }),
    readingCopies: [],
    openingRead: null,
    readGithub: vi.fn(async () => {
      throw new Error('readGithub is not mocked in this test')
    }),
    readingGithub: false,
    openingGithub: null,
    olderReadings: vi.fn(async () => ({ readings: [], more: false })),
    readInstallations: vi.fn(async () => {
      throw new Error('readInstallations is not mocked in this test')
    }),
    readingInstallations: [],
    olderInstallationReadings: vi.fn(async () => ({ readings: [], more: false })),
    inspectUpgrade: vi.fn(async () => {
      throw new Error('inspectUpgrade is not mocked in this test')
    }),
    upgradeInventory: vi.fn(async () => {
      throw new Error('upgradeInventory is not mocked in this test')
    }),
    upgraded: null,
    dismissUpgraded: vi.fn(),
    ...overrides,
  }
}
