import { cn } from '@/shared/utils'
import { againstMainText } from './against-main'
import type { AgainstMain } from './inventory-api'
import { useInventory } from './inventory-context'
import { readAgo } from './pending-text'

/** The comparison with the default branch on GitHub, with when GitHub was read. */
export function AgainstMainLine({
  against,
  kind,
}: {
  against: AgainstMain | null
  kind: 'localCopy' | 'installation'
}) {
  const { snapshot, now } = useInventory()
  if (!against) return null
  const read = snapshot?.githubRepositories.find(
    (each) => each.latest?.id === against.githubReadingId,
  )?.latest
  const ahead = against.state === 'behind' || against.state === 'newer_commits'
  return (
    <p className={cn('text-[11px]', ahead ? 'text-amber-200/90' : 'text-muted-foreground')}>
      {againstMainText(against, kind)}
      {read ? ` GitHub was read ${readAgo(read.observedAt, now)}.` : ''}
    </p>
  )
}
