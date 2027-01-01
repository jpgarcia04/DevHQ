import { afterEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { MemoryRouter } from 'react-router-dom'
import { formatBytes } from '@/shared/size'
import { formatMoment } from '@/shared/time'
import type { Backup, BackupFolder } from './inventory-api'
import { InventoryContext, type InventoryContextValue } from './inventory-context'
import { RealSettingsPage } from './real-settings-page'
import { dailyReading, inventoryContext } from './test-context'

const folder = 'C:\\Users\\Ana Ruiz\\DevHQ'
const database = `${folder}\\inventory.sqlite3`
// Where the system keeps that folder's files when a link or a junction leads elsewhere.
const elsewhere = 'D:\\Datos\\DevHQ'
// Where DevHQ kept the inventory before its data left AppData.
const previous = 'C:\\Users\\Ana Ruiz\\AppData\\Roaming\\com.devhq.desktop\\inventory.sqlite3'
// Where Windows keeps a file of that folder for a DevHQ started from a packaged app.
const packaged =
  'C:\\Users\\Ana Ruiz\\AppData\\Local\\Packages\\Claude_pzs8sxrjxfjjc\\LocalCache\\Roaming\\com.devhq.desktop\\inventory.sqlite3'

function renderSettings(value: InventoryContextValue) {
  return render(
    <MemoryRouter>
      <InventoryContext.Provider value={value}>
        <RealSettingsPage />
      </InventoryContext.Provider>
    </MemoryRouter>,
  )
}

const located = () =>
  vi.fn(async () => ({ database, directory: folder, storedAt: null, previous: null }))

// Matched on the whole paragraph, which file names in their own elements split.
const paragraph = (text: RegExp) => (_: string, element: Element | null) =>
  element?.tagName === 'P' && text.test(element.textContent ?? '')

describe('the database file in Settings', () => {
  afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('shows where the native process keeps it and how to back it up', async () => {
    renderSettings(inventoryContext({ dataLocation: located() }))
    expect(screen.getByText('Locating the database file…')).toBeInTheDocument()
    expect(await screen.findByText(database)).toBeInTheDocument()
    // A closed file is complete only without a log or journal left beside it.
    expect(
      screen.getByText(
        paragraph(
          /^With DevHQ closed, a copy of the database file is a complete backup when neither inventory\.sqlite3-wal nor inventory\.sqlite3-journal is beside it\./,
        ),
      ),
    ).toBeInTheDocument()
  })

  it('restores a backup by setting every file of the replaced one aside, never deleting one', async () => {
    renderSettings(inventoryContext({ dataLocation: located() }))
    const byHand = (await screen.findByRole('heading', { name: 'By hand' })).parentElement!
    // SQLite applies a -journal or -wal it finds beside a file to it, and the latest committed
    // changes may be only there: telling anyone to delete one, or to drop a backup beside one,
    // either corrupts the restored file or loses what was committed.
    expect(byHand.textContent).not.toMatch(/delet|remov|eras|discard|wipe/i)
    expect(
      within(byHand).getByText(
        paragraph(
          /^To restore a backup, close DevHQ, then move inventory\.sqlite3 and, if they are there, inventory\.sqlite3-wal, inventory\.sqlite3-shm and inventory\.sqlite3-journal together into a new, empty folder outside the database file’s folder, overwriting nothing\. Keep them: .* Then copy the backup in as inventory\.sqlite3, with nothing of the replaced file left beside it, /,
        ),
      ),
    ).toBeInTheDocument()
    // Files that still need recovering are another case: no backup is presumed to hold the same.
    expect(
      within(byHand).getByText(
        paragraph(
          /^Restoring is not recovering\. If inventory\.sqlite3-journal or inventory\.sqlite3-wal is still there with DevHQ closed, .*the file is not complete on its own, .*Copy them with the file and its inventory\.sqlite3-shm, together and under their names, and put no backup in their place on the guess that it holds the same\./,
        ),
      ),
    ).toBeInTheDocument()
  })

  it('copies the path, or says to copy it by hand', async () => {
    const user = userEvent.setup()
    const writeText = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error('denied'))
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } })
    renderSettings(inventoryContext({ dataLocation: located() }))
    await user.click(await screen.findByRole('button', { name: 'Copy path' }))
    expect(writeText).toHaveBeenCalledWith(database)
    expect(screen.getByText('Path copied.').closest('[role="status"]')).not.toBeNull()
    await user.click(screen.getByRole('button', { name: 'Copy path' }))
    expect(
      screen.getByText('The path could not be copied: select it and copy it.'),
    ).toBeInTheDocument()
  })

  it('lets «Path copied.» go after a few seconds and answers every click anew', async () => {
    const writeText = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error('denied'))
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } })
    renderSettings(inventoryContext({ dataLocation: located() }))
    const button = await screen.findByRole('button', { name: 'Copy path' })
    // Only the simulated clock moves from here: real time spent by a busy machine adds nothing.
    // user-event waits on timers of its own, so the click is a plain event inside act, which
    // also lets the copy's promise settle.
    vi.useFakeTimers()
    const click = () => act(async () => void fireEvent.click(button))
    await click()
    const first = screen.getByText('Path copied.')
    act(() => vi.advanceTimersByTime(1000))
    // Copying again shows the confirmation anew and gives it its full time again.
    await click()
    const second = screen.getByText('Path copied.')
    expect(second).not.toBe(first)
    act(() => vi.advanceTimersByTime(2900))
    expect(screen.getByText('Path copied.')).toBe(second)
    act(() => vi.advanceTimersByTime(200))
    expect(screen.queryByText('Path copied.')).not.toBeInTheDocument()
    // A failure says what to do instead, so it stays.
    await click()
    act(() => vi.advanceTimersByTime(10_000))
    expect(
      screen.getByText('The path could not be copied: select it and copy it.'),
    ).toBeInTheDocument()
  })

  it('shows and copies where the file system really keeps it, and says why', async () => {
    const user = userEvent.setup()
    const writeText = vi.fn().mockResolvedValue(undefined)
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } })
    const kept = `${elsewhere}\\inventory.sqlite3`
    renderSettings(
      inventoryContext({
        dataLocation: vi.fn(async () => ({
          database,
          directory: folder,
          storedAt: kept,
          previous: null,
        })),
      }),
    )
    // The path File Explorer and every other program open is the one shown and copied.
    expect(await screen.findByText(kept)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Copy path' }))
    expect(writeText).toHaveBeenCalledWith(kept)
    expect(
      screen.getByText(
        paragraph(
          /^DevHQ asked for C:\\Users\\Ana Ruiz\\DevHQ\\inventory\.sqlite3, but the file system keeps the file at the path above\. A link or a junction can do that, .*Claude or Codex desktop app\. A DevHQ started another way may see another inventory there, so agents can read this one but not change it\. Back up, copy and restore at the path above\.$/,
        ),
      ),
    ).toBeInTheDocument()
  })

  it('says nothing more when the file is where DevHQ asked for it', async () => {
    renderSettings(inventoryContext({ dataLocation: located() }))
    expect(await screen.findByText(database)).toBeInTheDocument()
    expect(screen.queryByText(/the file system keeps/)).not.toBeInTheDocument()
    expect(screen.queryByText(/previous location/)).not.toBeInTheDocument()
  })

  it('says what the previous location still holds, and that agents change nothing meanwhile', async () => {
    renderSettings(
      inventoryContext({
        dataLocation: vi.fn(async () => ({
          database,
          directory: folder,
          storedAt: null,
          previous: {
            database: previous,
            files: ['inventory.sqlite3', 'inventory.sqlite3-wal'],
            storedAt: null,
          },
        })),
      }),
    )
    expect(
      await screen.findByText(
        paragraph(
          /^DevHQ’s previous location still holds an inventory: C:\\Users\\Ana Ruiz\\AppData\\Roaming\\com\.devhq\.desktop\\inventory\.sqlite3 \(inventory\.sqlite3, inventory\.sqlite3-wal\)\. DevHQ uses the file above and never opens that one\. Until you rename its folder, once you have checked this inventory, agents can read through the gate but change nothing/,
        ),
      ),
    ).toBeInTheDocument()
  })

  it('says when the previous location is only a packaged app’s copy', async () => {
    renderSettings(
      inventoryContext({
        dataLocation: vi.fn(async () => ({
          database,
          directory: folder,
          storedAt: null,
          previous: { database: previous, files: ['inventory.sqlite3'], storedAt: packaged },
        })),
      }),
    )
    expect(
      await screen.findByText(
        paragraph(
          /The system keeps it at .*LocalCache.*: a link, a junction or, when DevHQ is started from a packaged app, that app’s own copy of AppData leads there\. DevHQ never opens it\./,
        ),
      ),
    ).toBeInTheDocument()
    expect(screen.queryByText(/agents can read through the gate/)).not.toBeInTheDocument()
  })

  it('answers even when the inventory cannot be read', async () => {
    renderSettings(
      inventoryContext({
        dataLocation: located(),
        listBackups: vi.fn().mockResolvedValue(empty),
        snapshot: null,
        loadState: 'error',
        error: 'Inventory database error: file is not a database',
      }),
    )
    expect(await screen.findByText(database)).toBeInTheDocument()
    expect(await screen.findByText(`${folder}\\backups`)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Back up now' })).toBeEnabled()
  })

  it('reports a failed request instead of a path', async () => {
    renderSettings(
      inventoryContext({
        dataLocation: vi.fn().mockRejectedValue({ code: 'ipc', message: 'IPC unavailable' }),
      }),
    )
    expect(
      await screen.findByText(/^DevHQ could not say where its database file is\./),
    ).toHaveTextContent('DevHQ could not say where its database file is. IPC unavailable')
    expect(screen.queryByRole('button', { name: 'Copy path' })).not.toBeInTheDocument()
  })
})

const takenAt = '2026-09-30T11:58:12.345Z'
const backup: Backup = {
  name: 'inventory-20260930T115812.345Z.sqlite3',
  path: `${folder}\\backups\\inventory-20260930T115812.345Z.sqlite3`,
  storedAt: null,
  takenAt,
  sizeBytes: 2_097_152,
  quickCheck: 'ok',
  schemaVersion: 6,
  counts: {
    applications: 1,
    components: 2,
    resources: 1,
    observations: 1_204,
    incidents: 1,
    events: 1_310,
    httpChecks: 1,
  },
}
const empty: BackupFolder = { directory: `${folder}\\backups`, files: [] }
const withBackup: BackupFolder = {
  ...empty,
  files: [
    {
      name: backup.name,
      sizeBytes: backup.sizeBytes,
      modifiedAt: takenAt,
      partial: false,
      storedAt: null,
    },
  ],
}

/** A promise settled by hand, to look at the page while a backup is being made. */
function deferred<T>() {
  let settle!: { resolve: (value: T) => void; reject: (cause: unknown) => void }
  const promise = new Promise<T>((resolve, reject) => {
    settle = { resolve, reject }
  })
  return { promise, ...settle }
}

describe('Back up now', () => {
  it('says it is backing up, then when, how big, what it checked and what the copy holds', async () => {
    const user = userEvent.setup()
    const pending = deferred<Backup>()
    const backupInventory = vi.fn(() => pending.promise)
    const listBackups = vi.fn().mockResolvedValueOnce(empty).mockResolvedValue(withBackup)
    renderSettings(inventoryContext({ dataLocation: located(), backupInventory, listBackups }))
    expect(await screen.findByText('No files in the backups folder yet.')).toBeInTheDocument()

    const button = screen.getByRole('button', { name: 'Back up now' })
    await user.click(button)
    const status = screen.getByRole('status', { name: 'Backup' })
    expect(status).toHaveTextContent('Backing up…')
    // One at a time: the button waits for the backup in progress.
    expect(button).toBeDisabled()
    await user.click(button)
    expect(backupInventory).toHaveBeenCalledTimes(1)

    pending.resolve(backup)
    expect(
      await within(status).findByText(`Backed up at ${formatMoment(takenAt)} · 2 MB`),
    ).toBeInTheDocument()
    expect(status).toHaveTextContent(
      'Checked once written: SQLite’s quick check said “ok”, schema version 6. It holds 1 application, 2 components, 1 resource, 1,204 observations, 1 incident, 1,310 events and 1 HTTP check.',
    )
    expect(status).toHaveTextContent(backup.path)
    expect(button).toBeEnabled()
    // The folder is read again and now lists it.
    const files = await screen.findByRole('list', { name: 'Files in the backups folder' })
    expect(within(files).getByText(backup.name)).toBeInTheDocument()
    expect(listBackups).toHaveBeenCalledTimes(2)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('reports a failed backup, claims nothing and lets you try again', async () => {
    const user = userEvent.setup()
    const backupInventory = vi
      .fn()
      .mockRejectedValueOnce({
        code: 'backup_error',
        message:
          'Copying the inventory failed: database or disk is full. The incomplete copy was removed, so no backup was added.',
      })
      .mockResolvedValueOnce(backup)
    const listBackups = vi.fn().mockResolvedValue(empty)
    renderSettings(inventoryContext({ dataLocation: located(), backupInventory, listBackups }))
    await user.click(screen.getByRole('button', { name: 'Back up now' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The backup failed. Copying the inventory failed: database or disk is full. The incomplete copy was removed, so no backup was added.',
    )
    expect(screen.getByRole('status', { name: 'Backup' })).toBeEmptyDOMElement()
    expect(listBackups).toHaveBeenCalledTimes(2)

    await user.click(screen.getByRole('button', { name: 'Back up now' }))
    expect(
      await screen.findByText(`Backed up at ${formatMoment(takenAt)} · 2 MB`),
    ).toBeInTheDocument()
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('lists the backups folder as found, without vouching for any file in it', async () => {
    const files: BackupFolder['files'] = [
      {
        name: backup.name,
        sizeBytes: 2_097_152,
        modifiedAt: takenAt,
        partial: false,
        storedAt: null,
      },
      {
        name: 'inventory-20260929T080000.000Z.sqlite3.partial',
        sizeBytes: 655_360,
        modifiedAt: '2026-09-29T08:00:01Z',
        partial: true,
        storedAt: null,
      },
      {
        name: 'my-own-copy.sqlite3',
        sizeBytes: 900,
        modifiedAt: null,
        partial: false,
        storedAt: null,
      },
    ]
    renderSettings(
      inventoryContext({
        dataLocation: located(),
        listBackups: vi.fn().mockResolvedValue({ ...empty, files }),
      }),
    )
    const list = await screen.findByRole('list', { name: 'Files in the backups folder' })
    const items = within(list).getAllByRole('listitem')
    expect(items.map((item) => item.textContent)).toEqual([
      `${backup.name}${formatMoment(takenAt)} · ${formatBytes(2_097_152)}`,
      `inventory-20260929T080000.000Z.sqlite3.partial${formatMoment('2026-09-29T08:00:01Z')} · 640 KB` +
        'Incomplete: a backup was writing it or was interrupted. It is not a backup.',
      'my-own-copy.sqlite3Date unknown · 900 B',
    ])
    // Checked once, when made: nothing in the folder is presented as sound.
    expect(list).not.toHaveTextContent(/checked|verified|healthy|ok\b/i)
    expect(
      screen.getByText(
        'Files as found in the folder. DevHQ checked each of its backups once, when it made it, and has not checked any of these files since.',
      ),
    ).toBeInTheDocument()
  })

  it('says where the file system really keeps a backup, when it is not in the folder', async () => {
    const user = userEvent.setup()
    const kept = `${elsewhere}\\backups\\${backup.name}`
    const older = 'inventory-20260929T080000.000Z.sqlite3'
    const listBackups = vi.fn().mockResolvedValue({
      ...empty,
      files: [
        { ...withBackup.files[0]!, storedAt: kept },
        { ...withBackup.files[0]!, name: older, storedAt: null },
      ],
    })
    renderSettings(
      inventoryContext({
        dataLocation: located(),
        backupInventory: vi.fn().mockResolvedValue({ ...backup, storedAt: kept }),
        listBackups,
      }),
    )
    await user.click(await screen.findByRole('button', { name: 'Back up now' }))
    const status = screen.getByRole('status', { name: 'Backup' })
    expect(await within(status).findByText(kept)).toBeInTheDocument()
    expect(status).toHaveTextContent(`Kept there by the file system, not at ${backup.path}`)
    // Asked file by file: one is kept elsewhere, the other where it is listed.
    const items = within(
      await screen.findByRole('list', { name: 'Files in the backups folder' }),
    ).getAllByRole('listitem')
    expect(items[0]).toHaveTextContent(`Kept by the file system at ${kept}`)
    expect(items[1]).not.toHaveTextContent('Kept by the file system')
  })

  it('says when the folder cannot be read', async () => {
    renderSettings(
      inventoryContext({
        dataLocation: located(),
        listBackups: vi.fn().mockRejectedValue({
          code: 'backup_error',
          message: 'DevHQ could not read the backups folder: Access is denied.',
        }),
      }),
    )
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'DevHQ could not list the backups folder. DevHQ could not read the backups folder: Access is denied.',
    )
    expect(screen.getByRole('button', { name: 'Back up now' })).toBeEnabled()
  })

  it('drops the list it showed when reading the folder again fails', async () => {
    const user = userEvent.setup()
    const listBackups = vi
      .fn()
      .mockResolvedValueOnce({
        ...empty,
        files: [{ ...withBackup.files[0]!, name: 'older.sqlite3' }],
      })
      .mockRejectedValue({
        code: 'backup_error',
        message: 'DevHQ could not read the backups folder: Access is denied.',
      })
    renderSettings(
      inventoryContext({
        dataLocation: located(),
        backupInventory: vi.fn().mockResolvedValue(backup),
        listBackups,
      }),
    )
    expect(await screen.findByText('older.sqlite3')).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Back up now' }))
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'DevHQ could not list the backups folder. DevHQ could not read the backups folder: Access is denied.',
    )
    // The old list lacks the new backup, so it is not shown as the folder's contents.
    expect(screen.queryByText('older.sqlite3')).not.toBeInTheDocument()
    expect(
      screen.queryByRole('list', { name: 'Files in the backups folder' }),
    ).not.toBeInTheDocument()
    expect(listBackups).toHaveBeenCalledTimes(2)
  })

  it('warns that backups share the disk and the folder the uninstaller deletes on request', async () => {
    renderSettings(inventoryContext({ dataLocation: located() }))
    expect(
      screen.getByText(
        'These backups stay on the same disk as the inventory, inside DevHQ’s own data folder: a failing disk takes them along, and uninstalling DevHQ with “Delete the application data” ticked deletes the whole folder, backups included. Copy them somewhere else, such as another disk or a USB drive, to keep them.',
      ),
    ).toBeInTheDocument()
    await screen.findByText(database)
  })
})

describe('the agent gate in Settings', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  const gate = () => within(screen.getByRole('region', { name: 'Agent gate' }))

  it('starts off, says so, and gives the command that connects Claude Code once', async () => {
    const user = userEvent.setup()
    const writeText = vi.fn(async () => {})
    vi.stubGlobal('navigator', { clipboard: { writeText } })
    renderSettings(inventoryContext())
    expect(await gate().findByRole('radio', { name: /^Off/ })).toBeChecked()
    expect(gate().getByRole('radio', { name: /^Read only/ })).not.toBeChecked()
    expect(gate().getByText('Never opened: agents cannot read or change anything.')).toBeVisible()
    const command = 'claude mcp add --scope user devhq -- "/opt/devhq/devhq" --mcp'
    expect(gate().getByText(command)).toBeInTheDocument()
    await user.click(gate().getByRole('button', { name: 'Copy command' }))
    expect(writeText).toHaveBeenCalledWith(command)
    expect(gate().getByText('Command copied.')).toBeInTheDocument()
  })

  it('opens the gate as the person chooses and says when it changed', async () => {
    const user = userEvent.setup()
    const value = inventoryContext()
    renderSettings(value)
    await user.click(await gate().findByRole('radio', { name: /^Read only/ }))
    expect(value.setAgentAccess).toHaveBeenCalledWith('read')
    expect(gate().getByRole('radio', { name: /^Read only/ })).toBeChecked()
    expect(await gate().findByText(/^Changed .+ It applies at once/)).toBeInTheDocument()
    // Choosing what is already in force asks for nothing.
    await user.click(gate().getByRole('radio', { name: /^Read only/ }))
    expect(value.setAgentAccess).toHaveBeenCalledTimes(1)
  })

  it('says what each access grants, and that none of them approves each change', async () => {
    const user = userEvent.setup()
    const value = inventoryContext()
    renderSettings(value)
    const maintain = await gate().findByRole('radio', { name: /^Read and maintain/ })
    for (const grants of [
      'add applications and resources and edit them, with their components and references',
      'is refused if someone changed the system after the agent read it',
      'They can read local copies and record what they observed, such as a review of an application, tagged as reported by them and valid for 7 days at most.',
      'They cannot delete anything, record incidents or events, set up or run checks, or back up.',
    ])
      expect(maintain).toHaveAccessibleName(expect.stringContaining(grants))
    // Read and write is broad access, never presented as an approval of what is dangerous.
    expect(gate().getByRole('radio', { name: /^Read and write/ })).toHaveAccessibleName(
      expect.stringContaining('This is broad access: DevHQ does not ask you before any of it.'),
    )
    expect(
      gate().getByText(
        'What you choose here is not an approval of each change. It holds until you change it, for every agent session that opens this inventory: Claude Code, Codex or any other client.',
      ),
    ).toBeVisible()
    // A client's registration can only lower it, never raise it.
    expect(
      gate().getByText((_, element) =>
        element?.tagName === 'P'
          ? element.textContent ===
            'Where you register the gate for a client, you can give that client less: add --access read (or maintain) after --mcp and its sessions get at most that, whatever you choose here. It never gives a client more.'
          : false,
      ),
    ).toBeVisible()
    await user.click(maintain)
    expect(value.setAgentAccess).toHaveBeenCalledWith('maintain')
    expect(gate().getByRole('radio', { name: /^Read and maintain/ })).toBeChecked()
  })

  it('keeps the access in force when changing it fails', async () => {
    const user = userEvent.setup()
    const value = inventoryContext({
      setAgentAccess: vi.fn(async () => {
        throw { code: 'database_error', message: 'Inventory database error: locked' }
      }),
    })
    renderSettings(value)
    await user.click(await gate().findByRole('radio', { name: /^Read and write/ }))
    expect(await gate().findByRole('alert')).toHaveTextContent(
      'The access could not be changed. Inventory database error: locked',
    )
    expect(gate().getByRole('radio', { name: /^Off/ })).toBeChecked()
  })

  it('says when it cannot read the access, instead of showing it off', async () => {
    renderSettings(
      inventoryContext({
        agentAccess: vi.fn(async () => {
          throw { code: 'database_error', message: 'Inventory database error: disk I/O error' }
        }),
      }),
    )
    expect(await gate().findByRole('alert')).toHaveTextContent(
      'DevHQ could not read whether agents may use the gate. Inventory database error: disk I/O error',
    )
    expect(gate().queryByRole('radio')).not.toBeInTheDocument()
  })
})

describe('the GitHub token in Settings', () => {
  const section = () => within(screen.getByRole('region', { name: 'GitHub token' }))
  const invented =
    'github_pat_11AAAAAAA0invented0for0tests0only_0000000000000000000000000000000000000000000000'

  it('says no token is kept and how to make one that can change nothing', async () => {
    renderSettings(inventoryContext())
    expect(await section().findByText('No token is kept.')).toBeInTheDocument()
    expect(
      section().getByText(/read-only access to Metadata, Actions, Pull requests and Contents/),
    ).toBeInTheDocument()
    expect(section().getByText(/hands it to Windows Credential Manager/)).toBeInTheDocument()
    // Nothing reads it yet, and the section says so instead of promising it.
    expect(
      section().getByText(/once when it opens, when you press Read GitHub/),
    ).toBeInTheDocument()
    expect(section().getByRole('button', { name: 'Save token' })).toBeDisabled()
    expect(section().queryByRole('button', { name: 'Remove token' })).not.toBeInTheDocument()
  })

  it('hands the token over once, empties the field and only says that one is kept', async () => {
    const user = userEvent.setup()
    const value = inventoryContext()
    renderSettings(value)
    const field = await section().findByLabelText('Fine-grained token')
    expect(field).toHaveAttribute('type', 'password')
    expect(field).toHaveAttribute('autocomplete', 'off')
    await user.type(field, invented)
    await user.click(section().getByRole('button', { name: 'Save token' }))
    expect(value.saveGithubToken).toHaveBeenCalledWith(invented)
    expect(await section().findByText('Token saved.')).toBeInTheDocument()
    expect(
      section().getByText('A token is kept in Windows Credential Manager.'),
    ).toBeInTheDocument()
    expect(section().getByLabelText('Replace it with another fine-grained token')).toHaveValue('')
    expect(document.body.textContent).not.toContain(invented)
  })

  it('removes a kept token', async () => {
    const user = userEvent.setup()
    const value = inventoryContext({
      githubToken: vi.fn(async () => ({
        stored: true,
        store: 'windows_credential_manager' as const,
      })),
    })
    renderSettings(value)
    await user.click(await section().findByRole('button', { name: 'Remove token' }))
    expect(value.removeGithubToken).toHaveBeenCalledTimes(1)
    expect(await section().findByText('No token is kept.')).toBeInTheDocument()
    expect(section().getByText('Token removed.')).toBeInTheDocument()
  })

  it('keeps what was kept when DevHQ refuses a token, and says why', async () => {
    const user = userEvent.setup()
    const value = inventoryContext({
      githubToken: vi.fn(async () => ({
        stored: true,
        store: 'windows_credential_manager' as const,
      })),
      saveGithubToken: vi.fn(async () => {
        throw {
          code: 'invalid_token',
          message:
            'This is not a fine-grained token: a classic GitHub token reaches every repository the account can.',
        }
      }),
    })
    renderSettings(value)
    await user.type(
      await section().findByLabelText('Replace it with another fine-grained token'),
      'ghp_classic',
    )
    await user.click(section().getByRole('button', { name: 'Save token' }))
    expect(await section().findByRole('alert')).toHaveTextContent(
      'This is not a fine-grained token',
    )
    expect(
      section().getByText('A token is kept in Windows Credential Manager.'),
    ).toBeInTheDocument()
  })

  it('offers nothing to save where the system has no store DevHQ knows', async () => {
    renderSettings(
      inventoryContext({
        githubToken: vi.fn(async () => ({ stored: false, store: 'none' as const })),
      }),
    )
    expect(
      await section().findByText(
        'This system has no credential store DevHQ knows, so it keeps no token here.',
      ),
    ).toBeInTheDocument()
    expect(section().queryByRole('textbox')).not.toBeInTheDocument()
    expect(section().queryByRole('button', { name: 'Save token' })).not.toBeInTheDocument()
  })

  it('says when it cannot ask the store, instead of saying none is kept', async () => {
    renderSettings(
      inventoryContext({
        githubToken: vi.fn(async () => {
          throw {
            code: 'credential_store_error',
            message: "The system's credential store refused: Access is denied.",
          }
        }),
      }),
    )
    expect(await section().findByRole('alert')).toHaveTextContent(
      "DevHQ could not say whether a token is kept. The system's credential store refused: Access is denied.",
    )
    expect(section().queryByText('No token is kept.')).not.toBeInTheDocument()
  })
})

describe('the daily reading in Settings', () => {
  const section = () => within(screen.getByRole('region', { name: 'Daily reading' }))
  const settings = (reading: ReturnType<typeof dailyReading>) =>
    inventoryContext({ scheduledReading: vi.fn(async () => reading) })

  it('is off until turned on, and can be turned off again', async () => {
    const user = userEvent.setup()
    const value = inventoryContext()
    renderSettings(value)
    expect(
      await section().findByText('Off: DevHQ reads only while its window is open.'),
    ).toBeInTheDocument()
    expect(value.setScheduledReading).not.toHaveBeenCalled()
    await user.click(section().getByRole('button', { name: 'Turn on daily reading' }))
    expect(value.setScheduledReading).toHaveBeenLastCalledWith(true)
    expect(await section().findByText('On.')).toBeInTheDocument()
    expect(section().getByText('It has not run yet.')).toBeInTheDocument()
    expect(section().getByText('1 Oct 2026, 12:00')).toBeInTheDocument()
    await user.click(section().getByRole('button', { name: 'Turn off daily reading' }))
    expect(value.setScheduledReading).toHaveBeenLastCalledWith(false)
    expect(await section().findByText(/^Off:/)).toBeInTheDocument()
  })

  it('tells a run that failed from one that read everything', async () => {
    const ran = { lastRun: '2026-09-30T12:00:03' }
    const { unmount } = renderSettings(settings(dailyReading('on', { ...ran, lastResult: 0 })))
    expect(await section().findByText(/it ended without a failure/)).toBeInTheDocument()
    unmount()
    renderSettings(settings(dailyReading('on', { ...ran, lastResult: 1 })))
    expect(await section().findByText(/it did not read everything \(code 1\)/)).toBeInTheDocument()
    expect(section().queryByText(/without a failure/)).not.toBeInTheDocument()
  })

  it('never says it is on when the task is disabled or starts something else', async () => {
    const { unmount } = renderSettings(settings(dailyReading('disabled')))
    expect(await section().findByText(/^Not running: .* is disabled/)).toBeInTheDocument()
    expect(section().queryByText('On.')).not.toBeInTheDocument()
    expect(section().getByRole('button', { name: 'Turn on daily reading' })).toBeEnabled()
    unmount()
    renderSettings(
      settings(dailyReading('elsewhere', { starts: 'D:\\old\\devhq.exe --read-once' })),
    )
    expect(await section().findByText(/starts D:\\old\\devhq\.exe --read-once/)).toBeInTheDocument()
    expect(section().queryByText('On.')).not.toBeInTheDocument()
  })

  it('offers nothing where DevHQ knows no scheduler', async () => {
    renderSettings(settings(dailyReading('unsupported')))
    expect(await section().findByText(/^Not available here/)).toBeInTheDocument()
    expect(section().queryByRole('button')).not.toBeInTheDocument()
  })

  it('says why the scheduler refused, and keeps what it held', async () => {
    const user = userEvent.setup()
    const refuse = () =>
      vi.fn(async () => {
        throw {
          code: 'scheduler_error',
          message: "The system's task scheduler refused: Access is denied.",
        }
      })
    const { unmount } = renderSettings(inventoryContext({ setScheduledReading: refuse() }))
    await user.click(await section().findByRole('button', { name: 'Turn on daily reading' }))
    expect(await section().findByRole('alert')).toHaveTextContent('Access is denied.')
    expect(section().getByText(/^Off:/)).toBeInTheDocument()
    unmount()
    renderSettings(inventoryContext({ scheduledReading: refuse() }))
    expect(await section().findByRole('alert')).toHaveTextContent(
      'DevHQ could not say whether its daily reading is on.',
    )
    expect(section().queryByText(/^Off:/)).not.toBeInTheDocument()
  })
})
