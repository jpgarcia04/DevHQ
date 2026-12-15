import { afterEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import type { ReactNode } from 'react'
import {
  inventoryApi,
  type CopyReading,
  type GithubRepository,
  type Installation,
  type InstallationReading,
  type InventorySnapshot,
  type LocalCopy,
  type ThisWorkstation,
} from './inventory-api'
import { InventoryContext, useInventory, type InventoryContextValue } from './inventory-context'
import { InventoryProvider } from './inventory-provider'
import { PendingWorkOverview } from './pending-work-overview'
import { RealOverviewPage } from './real-overview-page'
import { inventoryContext, minutesFromNow, testNow } from './test-context'

const shop = { type: 'application' as const, id: 'shop' }
const notes = { type: 'application' as const, id: 'notes' }

const laptop: ThisWorkstation = {
  resourceId: 'laptop',
  chosenAt: minutesFromNow(-60 * 24),
  problem: null,
  message: null,
  file: 'C:\\Users\\Ana Ruiz\\DevHQ\\this-workstation.json',
  storedAt: null,
}

function copyReading(facts: Partial<CopyReading> = {}): CopyReading {
  return {
    id: 'r-shop',
    subject: shop,
    referenceId: 'shop-laptop',
    machineId: 'laptop',
    path: 'C:\\src\\shop',
    source: 'read',
    reader: 'libgit2 1.9.7',
    agent: null,
    observedAt: minutesFromNow(-120),
    recordedAt: minutesFromNow(-120),
    outcome: 'read',
    detail: null,
    branch: 'main',
    head: '0123456789abcdef0123456789abcdef01234567',
    lastCommitAt: minutesFromNow(-60 * 24),
    unpublishedOnHead: 2,
    unpublishedElsewhere: 0,
    unpublishedGone: 0,
    stashes: 0,
    syncedAt: minutesFromNow(-60 * 24),
    remotes: [{ name: 'origin', url: 'git@github.example:ana/shop.git' }],
    operation: null,
    changed: 0,
    untracked: 0,
    unverifiable: 0,
    worktreeUnknown: null,
    ...facts,
  }
}

function installationReading(facts: Partial<InstallationReading> = {}): InstallationReading {
  return {
    id: 'r-notes',
    subject: notes,
    referenceId: 'notes-installed',
    machineId: 'laptop',
    path: 'C:\\Program Files\\Atlas Notes\\atlas-notes.exe',
    source: 'read',
    reader: 'DevHQ installation reader 1',
    agent: 'claude-code',
    observedAt: minutesFromNow(-30),
    recordedAt: minutesFromNow(-30),
    outcome: 'read',
    detail: null,
    storedAt: null,
    sha256: '5f2d9a1c'.repeat(8),
    sizeBytes: 23_620_096,
    modifiedAt: minutesFromNow(-60 * 24 * 2),
    productVersion: '1.5.0+3f9c2ab',
    fileVersion: '1.5.0.0',
    productName: 'Atlas Notes',
    versionUnknown: null,
    processes: 0,
    processesUnexamined: 3,
    processesUnknown: null,
    ...facts,
  }
}

const shopCopy: LocalCopy = {
  referenceId: 'shop-laptop',
  subject: shop,
  machineId: 'laptop',
  path: 'C:\\src\\shop',
  latest: copyReading(),
  movedSinceRead: false,
  repository: 'matches',
  localWork: true,
  againstMain: null,
}
// Never read, on this computer.
const shopSpare: LocalCopy = {
  ...shopCopy,
  referenceId: 'shop-spare',
  path: 'D:\\spare\\shop',
  latest: null,
  repository: null,
  localWork: false,
}
const notesInstalled: Installation = {
  referenceId: 'notes-installed',
  subject: notes,
  machineId: 'laptop',
  path: 'C:\\Program Files\\Atlas Notes\\atlas-notes.exe',
  latest: installationReading(),
  movedSinceRead: false,
  version: 'differs',
  build: { sameSince: minutesFromNow(-30), readings: 1, previous: null, complete: true },
  againstCopy: null,
  againstMain: null,
}

// Read on GitHub an hour ago: CI failing on main, a draft unchanged for ten days and a change
// from yesterday.
const shopOnGithub: GithubRepository = {
  referenceId: 'shop-repo',
  subject: shop,
  repository: 'https://github.com/ana-ruiz/shop',
  latest: {
    id: 'github-1',
    subject: shop,
    referenceId: 'shop-repo',
    repository: 'https://github.com/ana-ruiz/shop',
    source: 'github',
    reader: 'DevHQ GitHub reader 1 (REST 2022-11-28)',
    agent: null,
    observedAt: minutesFromNow(-60),
    recordedAt: minutesFromNow(-60),
    outcome: 'read',
    detail: null,
    defaultBranch: 'main',
    workflows: [
      {
        workflow: 'Audit',
        conclusion: 'success',
        commit: 'a'.repeat(40),
        finishedAt: minutesFromNow(-90),
        address: 'https://github.com/ana-ruiz/shop/actions/runs/2',
      },
      {
        workflow: 'CI',
        conclusion: 'timed_out',
        commit: 'a'.repeat(40),
        finishedAt: minutesFromNow(-90),
        address: 'https://github.com/ana-ruiz/shop/actions/runs/1',
      },
    ],
    workflowsMore: false,
    pullRequests: [
      {
        number: 7,
        title: 'Audit dependencies',
        draft: true,
        updatedAt: minutesFromNow(-60 * 24 * 10),
        address: 'https://github.com/ana-ruiz/shop/pull/7',
      },
      {
        number: 8,
        title: 'Fix the cart',
        draft: false,
        updatedAt: minutesFromNow(-60 * 24),
        address: 'https://github.com/ana-ruiz/shop/pull/8',
      },
    ],
    pullRequestsMore: false,
    newestCommit: { commit: 'a'.repeat(40), committedAt: minutesFromNow(-120) },
    commitsKept: 12,
    commitsMore: false,
    commitsDetail: null,
    statusPage: null,
  },
  movedSinceRead: false,
}

const reference = (id: string, kind: 'local_copy' | 'installation', target: string) => ({
  id,
  kind,
  target,
  label: null,
  machineId: 'laptop',
})

const snapshot: InventorySnapshot = {
  applications: [
    {
      id: 'shop',
      name: 'Shop',
      description: '',
      lifecycle: 'production',
      version: null,
      components: [],
      references: [
        reference('shop-laptop', 'local_copy', 'C:\\src\\shop'),
        reference('shop-spare', 'local_copy', 'D:\\spare\\shop'),
      ],
    },
    {
      id: 'notes',
      name: 'Atlas Notes',
      description: '',
      lifecycle: 'production',
      version: '1.4.0',
      components: [],
      references: [
        reference(
          'notes-installed',
          'installation',
          'C:\\Program Files\\Atlas Notes\\atlas-notes.exe',
        ),
      ],
    },
  ],
  resources: [
    {
      id: 'laptop',
      name: 'Laptop',
      kind: 'workstation',
      description: '',
      operatingSystem: '',
      references: [],
    },
  ],
  sharedRepositories: [],
  localCopies: [shopSpare, shopCopy],
  installations: [notesInstalled],
  githubRepositories: [],
  observations: [],
  incidents: [],
  events: [],
  httpChecks: [],
  changes: [],
  changesSince: null,
  automatedHistory: { limit: 200, truncated: [] },
}

function renderWith(value: InventoryContextValue, children: ReactNode) {
  return render(
    <MemoryRouter>
      <InventoryContext.Provider value={value}>{children}</InventoryContext.Provider>
    </MemoryRouter>,
  )
}

describe('Pending work in Overview', () => {
  it('ranks what the readings say is waiting, each with its reasons and when it was read', () => {
    renderWith(
      inventoryContext({ snapshot, thisWorkstation: laptop, now: testNow }),
      <PendingWorkOverview />,
    )
    const section = screen.getByRole('region', { name: /Pending work/ })
    const rows = within(section).getAllByRole('listitem')
    expect(rows).toHaveLength(3)
    // Unpublished commits before another version, and both before a copy never read.
    expect(rows[0]).toHaveTextContent('Shop')
    expect(rows[0]).toHaveTextContent('2 commits on no remote')
    expect(rows[0]).toHaveTextContent('Read 2 hours ago')
    expect(rows[1]).toHaveTextContent('Atlas Notes')
    expect(rows[1]).toHaveTextContent('The file declared 1.5.0+3f9c2ab, the inventory 1.4.0')
    expect(rows[1]).toHaveTextContent('asked by claude-code')
    expect(rows[2]).toHaveTextContent('D:\\spare\\shop')
    expect(rows[2]).toHaveTextContent('Never read on this computer')
    expect(section).toHaveTextContent('Not health: none of it is in Needs attention.')
  })

  it('says when the installed build is not what the local copy held', () => {
    const behind = {
      ...notesInstalled,
      version: 'matches' as const,
      againstCopy: {
        state: 'other_commit' as const,
        copyReferenceId: 'notes-copy',
        copyReadingId: 'copy-reading',
        installedCommit: '3f9c2ab',
        copyHead: '9b8a7c6d5e4f3a2b1c0d9e8f7a6b5c4d3e2f1a07',
      },
    }
    renderWith(
      inventoryContext({
        snapshot: { ...snapshot, localCopies: [], installations: [behind] },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    expect(
      screen.getByText(
        "The installed build is commit 3f9c2ab, the local copy's HEAD was 9b8a7c6d5e4f",
      ),
    ).toBeInTheDocument()
  })

  it('says what the default branch on GitHub had after a copy and an installed build', () => {
    const onGithub = {
      ...shopOnGithub,
      subject: notes,
      referenceId: 'notes-repo',
      latest: { ...shopOnGithub.latest!, workflows: [], pullRequests: [] },
    }
    const against = {
      repositoryReferenceId: 'notes-repo',
      githubReadingId: 'github-1',
      branch: 'main',
      newestCommit: 'a'.repeat(40),
      comparedCommit: null,
      atLeast: false,
    }
    renderWith(
      inventoryContext({
        snapshot: {
          ...snapshot,
          localCopies: [
            {
              ...shopCopy,
              latest: copyReading({ unpublishedOnHead: 0, unpublishedElsewhere: 0 }),
              againstMain: { ...against, state: 'behind', commits: 3 },
            },
          ],
          installations: [
            {
              ...notesInstalled,
              version: 'matches',
              againstMain: { ...against, state: 'newer_commits', commits: 100, atLeast: true },
            },
          ],
          githubRepositories: [onGithub],
        },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    const rows = within(screen.getByRole('region', { name: /Pending work/ })).getAllByRole(
      'listitem',
    )
    expect(rows[0]).toHaveTextContent('Main on GitHub had 3 commits it did not have')
    expect(rows[0]).toHaveTextContent('compared with GitHub as read 1 hour ago')
    expect(rows[1]).toHaveTextContent(
      'Main on GitHub had at least 100 commits newer than the installed file',
    )
  })

  it('says a reading older than three days is worth renewing, with what it held', () => {
    const old = { ...shopCopy, latest: copyReading({ observedAt: minutesFromNow(-60 * 24 * 4) }) }
    renderWith(
      inventoryContext({
        snapshot: { ...snapshot, localCopies: [old], installations: [] },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    expect(
      screen.getByText('2 commits on no remote · read more than 3 days ago'),
    ).toBeInTheDocument()
  })

  it('never reassures when nothing is declared, and says nothing waits when readings agree', () => {
    const { unmount } = renderWith(
      inventoryContext({
        snapshot: { ...snapshot, localCopies: [], installations: [] },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    expect(
      screen.getByText(/No local copy, installation or repository on GitHub is declared/),
    ).toBeInTheDocument()
    unmount()
    const clean = { ...shopCopy, latest: copyReading({ unpublishedOnHead: 0 }), localWork: false }
    renderWith(
      inventoryContext({
        snapshot: { ...snapshot, localCopies: [clean], installations: [] },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    expect(
      screen.getByText(
        'No reading says work is waiting in a local copy, an installation or a repository on GitHub.',
      ),
    ).toBeInTheDocument()
  })

  it('puts a failing default branch first and a forgotten pull request after the stashes', () => {
    const refused: GithubRepository = {
      ...shopOnGithub,
      referenceId: 'notes-repo',
      subject: notes,
      repository: 'https://github.com/ana-ruiz/notes',
      latest: {
        ...shopOnGithub.latest!,
        referenceId: 'notes-repo',
        subject: notes,
        repository: 'https://github.com/ana-ruiz/notes',
        outcome: 'refused',
        detail: 'GitHub refused the token (401): it expired, was revoked or is not valid.',
        defaultBranch: null,
        workflows: null,
        workflowsMore: null,
        pullRequests: null,
        pullRequestsMore: null,
      },
    }
    renderWith(
      inventoryContext({
        snapshot: { ...snapshot, githubRepositories: [refused, shopOnGithub] },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    const section = screen.getByRole('region', { name: /Pending work/ })
    const rows = within(section).getAllByRole('listitem')
    expect(rows[0]).toHaveTextContent('Repository on GitHub')
    expect(rows[0]).toHaveTextContent('https://github.com/ana-ruiz/shop')
    expect(rows[0]).toHaveTextContent(
      'CI did not pass on main · 1 pull request unchanged for more than 7 days (#7), 1 draft among them',
    )
    expect(rows[0]).toHaveTextContent('Read on GitHub 1 hour ago')
    expect(rows.at(-2)).toHaveTextContent(
      'Not read: GitHub refused the token (401): it expired, was revoked or is not valid',
    )
    expect(within(section).getByRole('button', { name: 'Read GitHub' })).toBeEnabled()
  })

  it('says commits of branches whose remote was deleted apart, and an old status page with its section', () => {
    const squashed = {
      ...shopCopy,
      latest: copyReading({ unpublishedOnHead: 0, unpublishedGone: 3 }),
    }
    const reviewedLongAgo: GithubRepository = {
      ...shopOnGithub,
      latest: {
        ...shopOnGithub.latest!,
        workflows: [],
        pullRequests: [],
        statusPage: {
          path: 'docs/estado.md',
          section: '- **Revisado:** 2020-01-01\n\n### Siguiente paso\n\nShip the audit.',
          detail: null,
          reviewedOn: '2020-01-01',
          paused: null,
        },
      },
    }
    renderWith(
      inventoryContext({
        snapshot: {
          ...snapshot,
          localCopies: [squashed],
          installations: [],
          githubRepositories: [reviewedLongAgo],
        },
        thisWorkstation: laptop,
        now: testNow,
      }),
      <PendingWorkOverview />,
    )
    const section = screen.getByRole('region', { name: /Pending work/ })
    const rows = within(section).getAllByRole('listitem')
    expect(rows).toHaveLength(2)
    expect(rows[0]).toHaveTextContent(
      '3 commits on branches whose remote branch was deleted (perhaps merged already)',
    )
    expect(rows[0]).not.toHaveTextContent('on no remote')
    expect(rows[1]).toHaveTextContent(
      'Its status page (docs/estado.md) was last reviewed on 2020-01-01',
    )
    // The section itself, quoted as its people wrote it.
    expect(within(rows[1]!).getByText(/Estado en corto, in docs\/estado.md/)).toBeInTheDocument()
    expect(rows[1]).toHaveTextContent('Ship the audit.')
  })

  it('says it beside the ecosystem status, which stays about health', () => {
    renderWith(
      inventoryContext({ snapshot, thisWorkstation: laptop, now: testNow }),
      <RealOverviewPage />,
    )
    const status = screen.getByRole('region', { name: 'Ecosystem status' })
    expect(status).toHaveTextContent('No recorded problems, but coverage is incomplete.')
    expect(status).toHaveTextContent(
      'Apart from health, 3 things are waiting in local copies, installations and repositories',
    )
  })
})

function SelectRealInventory() {
  const { setMode } = useInventory()
  return <button onClick={() => setMode('real')}>Select real inventory</button>
}

describe('the read of GitHub when the window opens', () => {
  afterEach(() => vi.restoreAllMocks())

  function open(stored: boolean) {
    vi.spyOn(inventoryApi, 'watchHttpMonitor').mockResolvedValue()
    const list = vi
      .spyOn(inventoryApi, 'list')
      .mockResolvedValue({ ...snapshot, githubRepositories: [{ ...shopOnGithub, latest: null }] })
    // Unknown workstation: copies and installations are not read, GitHub still is.
    vi.spyOn(inventoryApi, 'thisWorkstation').mockResolvedValue({
      ...laptop,
      resourceId: null,
      chosenAt: null,
      problem: 'not_chosen',
      message: 'No workstation has been chosen as this computer yet.',
    })
    vi.spyOn(inventoryApi, 'githubToken').mockResolvedValue({
      stored,
      store: 'windows_credential_manager',
    })
    const readGithub = vi
      .spyOn(inventoryApi, 'readGithub')
      .mockResolvedValue({ readings: [shopOnGithub.latest!], failures: [] })
    render(
      <MemoryRouter>
        <InventoryProvider>
          <SelectRealInventory />
          <PendingWorkOverview />
        </InventoryProvider>
      </MemoryRouter>,
    )
    return { list, readGithub }
  }

  it('reads every repository once when a token is kept, and says what it read', async () => {
    const { list, readGithub } = open(true)
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Select real inventory' }))
    expect(
      await screen.findByText('When DevHQ opened, it read 1 repository on GitHub.'),
    ).toBeInTheDocument()
    expect(readGithub).toHaveBeenCalledExactlyOnceWith(null)
    expect(list).toHaveBeenCalledTimes(2)
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(readGithub).toHaveBeenCalledTimes(1)
  })

  it('asks nothing without a token, and says why', async () => {
    const { readGithub } = open(false)
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Select real inventory' }))
    expect(
      await screen.findByText(/No GitHub token is kept, so DevHQ did not read the repositories/),
    ).toBeInTheDocument()
    expect(readGithub).not.toHaveBeenCalled()
    // The repository is never read, never calm.
    expect(screen.getByText('Never read on GitHub')).toBeInTheDocument()
  })

  it('reads again only when asked, and says a refused read read nothing', async () => {
    const { readGithub } = open(false)
    readGithub.mockRejectedValue({ code: 'no_token', message: 'No GitHub token is kept.' })
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Select real inventory' }))
    await user.click(await screen.findByRole('button', { name: 'Read GitHub' }))
    expect(
      await screen.findByText('No GitHub token is kept. Nothing was read.'),
    ).toBeInTheDocument()
    expect(readGithub).toHaveBeenCalledExactlyOnceWith(null)
  })
})

describe('the read when the window opens', () => {
  afterEach(() => vi.restoreAllMocks())

  function open(workstation: ThisWorkstation) {
    vi.spyOn(inventoryApi, 'watchHttpMonitor').mockResolvedValue()
    const list = vi.spyOn(inventoryApi, 'list').mockResolvedValue(snapshot)
    vi.spyOn(inventoryApi, 'thisWorkstation').mockResolvedValue(workstation)
    const readCopies = vi.spyOn(inventoryApi, 'readCopies')
    const readInstallations = vi.spyOn(inventoryApi, 'readInstallations')
    render(
      <MemoryRouter>
        <InventoryProvider>
          <SelectRealInventory />
          <PendingWorkOverview />
        </InventoryProvider>
      </MemoryRouter>,
    )
    return { list, readCopies, readInstallations }
  }

  it("reads this computer's copies, then its installations, once, and says what it read", async () => {
    const { list, readCopies, readInstallations } = open(laptop)
    readCopies.mockResolvedValue({
      readings: [copyReading()],
      failures: [
        {
          referenceId: 'shop-spare',
          subject: shop,
          path: 'D:\\spare\\shop',
          message: 'The reader did not answer within 30 s.',
        },
      ],
      thisWorkstation: laptop,
    })
    readInstallations.mockResolvedValue({
      readings: [installationReading()],
      failures: [],
      thisWorkstation: laptop,
    })
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Select real inventory' }))
    expect(
      await screen.findByText(
        'When DevHQ opened, it read 1 local copy (1 could not be read and kept nothing); read 1 installation.',
      ),
    ).toBeInTheDocument()
    expect(readCopies).toHaveBeenCalledExactlyOnceWith(null)
    expect(readInstallations).toHaveBeenCalledExactlyOnceWith(null)
    expect(readCopies.mock.invocationCallOrder[0]).toBeLessThan(
      readInstallations.mock.invocationCallOrder[0]!,
    )
    // Each read reloads the inventory; nothing reads again by itself after that.
    expect(list).toHaveBeenCalledTimes(3)
    await new Promise((resolve) => setTimeout(resolve, 50))
    expect(readCopies).toHaveBeenCalledTimes(1)
  })

  it('says a refused read read nothing, and goes on with the installations', async () => {
    const { readCopies, readInstallations } = open(laptop)
    readCopies.mockRejectedValue({ code: 'read_error', message: 'The inventory is busy' })
    readInstallations.mockResolvedValue({ readings: [], failures: [], thisWorkstation: laptop })
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Select real inventory' }))
    expect(
      await screen.findByText(
        'When DevHQ opened, it failed to read the local copies (The inventory is busy. Nothing was read); read 0 installations.',
      ),
    ).toBeInTheDocument()
  })

  it('reads nothing while DevHQ does not know which workstation this computer is', async () => {
    const { list, readCopies, readInstallations } = open({
      ...laptop,
      resourceId: null,
      chosenAt: null,
      problem: 'not_chosen',
      message: 'No workstation has been chosen as this computer yet.',
    })
    const user = userEvent.setup()
    await user.click(screen.getByRole('button', { name: 'Select real inventory' }))
    await waitFor(() => expect(list).toHaveBeenCalledTimes(1))
    await screen.findByRole('region', { name: /Pending work/ })
    expect(readCopies).not.toHaveBeenCalled()
    expect(readInstallations).not.toHaveBeenCalled()
  })
})
