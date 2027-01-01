import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { formatDateTime } from '@/shared/time'
import { inventoryError, type ScheduledReading } from './inventory-api'
import { useInventory } from './inventory-context'

/** The scheduler's local time, which has no offset, as an instant: `Date` reads it as local. */
const instant = (local: string) => new Date(local).toISOString()

/**
 * Turns on and off the one thing DevHQ does with its window closed: a task of Windows' scheduler
 * that reads once a day what the window reads when it opens, and ends. The scheduler is asked each
 * time, so what this says is what it holds, also when the person changed the task there.
 */
export function DailyReading() {
  const { scheduledReading, setScheduledReading } = useInventory()
  const [reading, setReading] = useState<ScheduledReading | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    let current = true
    scheduledReading().then(
      (value) => current && setReading(value),
      (cause) => current && setLoadError(inventoryError(cause)),
    )
    return () => {
      current = false
    }
  }, [scheduledReading])

  const set = async (on: boolean) => {
    if (busy) return
    setBusy(true)
    setError(null)
    try {
      setReading(await setScheduledReading(on))
      setLoadError(null)
    } catch (cause) {
      // What the scheduler held stays as it was.
      setError(inventoryError(cause))
    } finally {
      setBusy(false)
    }
  }

  const supported = reading && reading.state !== 'unsupported'
  return (
    <section className="panel max-w-3xl p-6" aria-labelledby="daily-reading-heading">
      <h2 id="daily-reading-heading" className="section-heading">
        Daily reading
      </h2>
      <p className="mt-4 text-xs leading-6 text-muted-foreground">
        DevHQ reads this computer’s local copies and installations, and your repositories on GitHub,
        when its window opens. Turn this on to have Windows start the same reading once a day, at
        noon or as soon as it can after, while you are logged on: it reads once, without a window,
        and ends. It checks no HTTP address, warns of nothing and does not read while a window is
        open. Agents cannot turn it on.
      </p>
      <div className="mt-4 text-xs leading-6">
        {loadError ? (
          <p role="alert" className="text-rose-300">
            DevHQ could not say whether its daily reading is on. {loadError}
          </p>
        ) : !reading ? (
          <p role="status" className="text-muted-foreground">
            Asking the system’s task scheduler…
          </p>
        ) : (
          <>
            <p
              role="status"
              className={
                reading.state === 'disabled' || reading.state === 'elsewhere'
                  ? 'break-words text-amber-200'
                  : 'text-foreground/90'
              }
            >
              {reading.state === 'on' && 'On.'}
              {reading.state === 'off' && 'Off: DevHQ reads only while its window is open.'}
              {reading.state === 'unsupported' &&
                'Not available here: DevHQ schedules this reading only on Windows.'}
              {reading.state === 'disabled' &&
                `Not running: the task «${reading.task}» is disabled in Windows’ Task Scheduler.`}
              {reading.state === 'elsewhere' &&
                `Not this DevHQ’s reading: the task «${reading.task}» starts ${reading.starts}. Turn it on again to have it start this one.`}
            </p>
            {reading.lastRun && reading.state !== 'elsewhere' && (
              <p className={reading.lastResult === 0 ? 'text-muted-foreground' : 'text-amber-200'}>
                Last run{' '}
                <time dateTime={instant(reading.lastRun)}>
                  {formatDateTime(instant(reading.lastRun))}
                </time>
                {reading.lastResult === 0
                  ? ': it ended without a failure.'
                  : `: it did not read everything (code ${reading.lastResult}). Each reading keeps its own date.`}
              </p>
            )}
            {reading.state === 'on' && !reading.lastRun && (
              <p className="text-muted-foreground">It has not run yet.</p>
            )}
            {reading.state === 'on' && reading.nextRun && (
              <p className="text-muted-foreground">
                Next run{' '}
                <time dateTime={instant(reading.nextRun)}>
                  {formatDateTime(instant(reading.nextRun))}
                </time>
                .
              </p>
            )}
          </>
        )}
      </div>
      {(supported || loadError) && (
        <div className="mt-4 flex flex-wrap gap-3">
          {reading?.state !== 'on' && (
            <Button size="sm" disabled={busy} onClick={() => void set(true)}>
              Turn on daily reading
            </Button>
          )}
          {reading?.state !== 'off' && (
            <Button size="sm" variant="outline" disabled={busy} onClick={() => void set(false)}>
              Turn off daily reading
            </Button>
          )}
        </div>
      )}
      {error && (
        <p role="alert" className="mt-3 text-xs break-words text-rose-300">
          {error}
        </p>
      )}
    </section>
  )
}
