import { useEffect, useState } from 'react'
import { PageHeader } from '@/components/page-header'
import { Button } from '@/components/ui/button'
import { AgentGate } from './agent-gate'
import { Backups } from './backups'
import { GithubTokenSettings } from './github-token'
import { useCopy } from './copy'
import { inventoryError, type DataLocation, type PreviousLocation } from './inventory-api'
import { useInventory } from './inventory-context'
import { DailyReading } from './daily-reading'
import { ThisComputer } from './this-computer'

function FileName({ children }: { children: string }) {
  return <span className="whitespace-nowrap font-mono">{children}</span>
}

/**
 * What DevHQ's previous location, in AppData, still holds. DevHQ never opens it. While it holds an
 * inventory of the person's, two files look like theirs, so agents change neither until the person
 * renames that folder; seen only through a packaged app's redirection, it is that app's copy.
 */
function PreviousInventory({ previous }: { previous: PreviousLocation }) {
  return (
    <p className="mt-3 rounded-md border border-amber-400/20 bg-amber-300/5 px-3 py-2 text-xs leading-6 text-amber-200">
      DevHQ’s previous location still holds an inventory:{' '}
      <span className="break-all font-mono text-[11px]">{previous.database}</span> (
      {previous.files.join(', ')}).{' '}
      {previous.storedAt ? (
        <>
          The system keeps it at{' '}
          <span className="break-all font-mono text-[11px]">{previous.storedAt}</span>: a link, a
          junction or, when DevHQ is started from a packaged app, that app’s own copy of AppData
          leads there. DevHQ never opens it.
        </>
      ) : (
        <>
          DevHQ uses the file above and never opens that one. Until you rename its folder, once you
          have checked this inventory, agents can read through the gate but change nothing (README
          «Trasladar el inventario fuera de AppData»).
        </>
      )}
    </p>
  )
}

/**
 * The inventory's file on this device and how to back it up. It asks the native process only
 * where the file is and what its backups folder holds, so it still answers when the inventory
 * cannot be read: then above all.
 */
function DatabaseFile() {
  const { dataLocation } = useInventory()
  const [location, setLocation] = useState<DataLocation | null>(null)
  const [error, setError] = useState<string | null>(null)
  const { copied, copy } = useCopy()
  useEffect(() => {
    let current = true
    dataLocation().then(
      (value) => current && setLocation(value),
      (cause) => current && setError(inventoryError(cause)),
    )
    return () => {
      current = false
    }
  }, [dataLocation])
  return (
    <section className="panel max-w-3xl p-6" aria-labelledby="database-file-heading">
      <h2 id="database-file-heading" className="section-heading">
        Database file
      </h2>
      {location ? (
        <>
          {/* Where the file really is: the path that File Explorer and other programs open. */}
          <p className="mt-4 select-all break-all rounded-md border bg-background/40 px-3 py-2 font-mono text-[11px] text-foreground/90">
            {location.storedAt ?? location.database}
          </p>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <Button
              size="sm"
              variant="outline"
              onClick={() => void copy(location.storedAt ?? location.database)}
            >
              Copy path
            </Button>
            <p role="status" className="text-[11px] text-muted-foreground">
              {copied && (
                <span key={copied.at} className="fade-in">
                  {copied.ok
                    ? 'Path copied.'
                    : 'The path could not be copied: select it and copy it.'}
                </span>
              )}
            </p>
          </div>
          {location.storedAt && (
            <p className="mt-3 rounded-md border border-amber-400/20 bg-amber-300/5 px-3 py-2 text-xs leading-6 text-amber-200">
              DevHQ asked for{' '}
              <span className="break-all font-mono text-[11px]">{location.database}</span>, but the
              file system keeps the file at the path above. A link or a junction can do that, and so
              does Windows for a file in AppData when DevHQ is started from a packaged app, such as
              the Claude or Codex desktop app. A DevHQ started another way may see another inventory
              there, so agents can read this one but not change it. Back up, copy and restore at the
              path above.
            </p>
          )}
          {location.previous && <PreviousInventory previous={location.previous} />}
        </>
      ) : error ? (
        <p role="alert" className="mt-4 text-xs text-rose-300">
          DevHQ could not say where its database file is. {error}
        </p>
      ) : (
        <p role="status" className="mt-4 text-xs text-muted-foreground">
          Locating the database file…
        </p>
      )}
      <Backups />
      {/* SQLite pairs a database with the -journal, -wal and -shm beside it by name alone, and the
          latest committed changes may be only in them: no step here ever loses one or leaves one
          beside another file. */}
      <div className="mt-6 border-t pt-5">
        <h3 className="text-[13px] font-semibold">By hand</h3>
        <p className="mt-2 text-xs leading-6 text-muted-foreground">
          With DevHQ closed, a copy of the database file is a complete backup when neither{' '}
          <FileName>inventory.sqlite3-wal</FileName> nor{' '}
          <FileName>inventory.sqlite3-journal</FileName> is beside it. While DevHQ is open, its
          latest changes can still be in <FileName>inventory.sqlite3-wal</FileName>, which a plain
          copy would miss; DevHQ folds them into the file when it closes.
        </p>
        <p className="mt-3 text-xs leading-6 text-muted-foreground">
          To restore a backup, close DevHQ, then move <FileName>inventory.sqlite3</FileName> and, if
          they are there, <FileName>inventory.sqlite3-wal</FileName>,{' '}
          <FileName>inventory.sqlite3-shm</FileName> and{' '}
          <FileName>inventory.sqlite3-journal</FileName> together into a new, empty folder outside
          the database file’s folder, overwriting nothing. Keep them: they hold everything written
          after the backup. Then copy the backup in as <FileName>inventory.sqlite3</FileName>, with
          nothing of the replaced file left beside it, since SQLite would apply that file’s log or
          journal to the backup.
        </p>
        <p className="mt-3 text-xs leading-6 text-muted-foreground">
          Restoring is not recovering. If <FileName>inventory.sqlite3-journal</FileName> or{' '}
          <FileName>inventory.sqlite3-wal</FileName> is still there with DevHQ closed, a write may
          have been cut short: the file is not complete on its own, and the latest committed changes
          may be only in them. Copy them with the file and its{' '}
          <FileName>inventory.sqlite3-shm</FileName>, together and under their names, and put no
          backup in their place on the guess that it holds the same. Opening DevHQ recovers an
          inventory in its own schema once a recovered copy proves it current; one in an older
          schema it leaves as it is, and says what to check first.
        </p>
      </div>
    </section>
  )
}

export function RealSettingsPage() {
  return (
    <div className="page-stack">
      <PageHeader
        eyebrow="Local inventory"
        title="Settings"
        description="Your data is stored locally on this device."
      />
      <DatabaseFile />
      <ThisComputer />
      <DailyReading />
      <AgentGate />
      <GithubTokenSettings />
      <section className="panel max-w-3xl p-6">
        <h2 className="section-heading">Data source</h2>
        <p className="mt-4 text-xs leading-6 text-muted-foreground">
          Applications, components, resources, references, observations, incidents, events and
          readings of local copies are stored in SQLite in the operating system’s DevHQ application
          data directory. The demo is a separate, fixed example and is never imported automatically.
        </p>
        <p className="mt-3 text-xs leading-6 text-muted-foreground">
          Records come from three sources, always labelled: manual entries you type, HTTP checks
          that DevHQ runs when you press Run check or, if you turn supervision on, on a schedule
          while DevHQ is open, and entries an agent reports when you ask it to act through the agent
          gate, tagged with the name its client gives itself. There is no background service, retry,
          event collection or automation execution. Incidents and events are entries by you or by an
          agent. An observation vouches for a result only until its validity ends; after that it is
          shown as expired, whatever its source.
        </p>
        <p className="mt-3 text-xs leading-6 text-muted-foreground">
          Readings of local copies are DevHQ’s own evidence too, but not health: when you press
          Read, or an agent asks, DevHQ reads a declared copy on this computer with libgit2 in a
          process of its own that cannot start programs, and keeps what the copy held at that
          moment. It never runs Git, hooks or anything the repository names, and never writes to it.
        </p>
      </section>
      <section className="panel max-w-3xl p-6">
        <h2 className="section-heading">HTTP checks</h2>
        <p className="mt-4 text-xs leading-6 text-muted-foreground">
          Each application or resource can have one check: a single GET sent by DevHQ’s native
          process, never by this window, straight to the URL without a proxy. Certificates are
          verified by the operating system, at most 5 redirects are followed and recorded, and the
          whole request gives up after at most 10 seconds. No credentials, custom headers or body
          are sent. Only the status, timing, redirects and error are stored, never the response body
          or headers.
        </p>
        <p className="mt-3 text-xs leading-6 text-muted-foreground">
          If the checked system fails (DNS, refused connection, TLS, timeout or an unexpected
          status), that is evidence and is recorded as Unhealthy. If DevHQ fails (invalid or missing
          configuration, database), you see an error and nothing is recorded.
        </p>
        <p className="mt-3 text-xs leading-6 text-muted-foreground">
          Supervision runs a check every 5 to 60 minutes, only while this window is open: closing
          DevHQ stops it, and no check runs in the background or with the app closed. A check never
          runs twice at once and failures are not retried; the next run comes one interval after the
          last one ended. When DevHQ opens again, an overdue check runs once, not once per missed
          interval. Each result must stay valid for longer than the interval, so supervised evidence
          does not lapse between runs. Pausing lets a run in progress finish; removing a check
          cancels it and records nothing.
        </p>
      </section>
    </div>
  )
}
