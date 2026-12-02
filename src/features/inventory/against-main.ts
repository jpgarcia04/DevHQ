import { counted } from '@/shared/count'
import type { AgainstMain } from './inventory-api'

const short = (commit: string | null) => commit?.slice(0, 12) ?? 'unknown'

/**
 * What the default branch on GitHub held that a copy's HEAD or an installed build did not, in the
 * past and saying what DevHQ cannot know: a count only of the commits it read, «at least» when the
 * branch may hold more, and, for a build that declared no commit, only that newer commits existed.
 */
export function againstMainText(against: AgainstMain, kind: 'localCopy' | 'installation') {
  const branch = `${against.branch || 'the default branch'} on GitHub`
  const commits = `${against.atLeast ? 'at least ' : ''}${counted(against.commits ?? 0, 'commit')}`
  const newest = short(against.newestCommit)
  if (kind === 'localCopy')
    switch (against.state) {
      case 'same':
        return `HEAD was ${newest}, the newest commit of ${branch}.`
      case 'behind':
        return `On GitHub, ${against.branch || 'the default branch'} had ${commits} that HEAD (${short(against.comparedCommit)}) did not have, up to ${newest}: they were waiting to be pulled.`
      default:
        return `HEAD (${short(against.comparedCommit)}) was not among the commits of ${branch} that DevHQ read: it may be older, on another branch or newer than that reading.`
    }
  switch (against.state) {
    case 'same':
      return `The file declared commit ${short(against.comparedCommit)}, the newest of ${branch}.`
    case 'behind':
      return `The file declared commit ${short(against.comparedCommit)}; ${branch} had ${commits} after it, up to ${newest}. They were not installed.`
    case 'newer_commits':
      return `The file declared no commit, and ${commits} of ${branch} were dated after the file was last modified, up to ${newest}. They may or may not be in the installed build.`
    case 'not_newer':
      return `The file declared no commit, and no commit of ${branch} was dated after the file was last modified.`
    default:
      return `DevHQ could not compare the installed build with ${branch}: the commit it declared was not among those DevHQ read.`
  }
}
