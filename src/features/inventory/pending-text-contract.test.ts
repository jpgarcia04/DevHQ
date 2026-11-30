/// <reference types="vite/client" />
// The window's side of the pending text contract; the native side is src-tauri/src/pending/text.rs.
// Both put the same fixtures in contract/pending-text/ into words, so the agent gate says what
// Overview says: changing a sentence on one side breaks a test until the other side and the
// fixtures agree again.
import { describe, expect, it } from 'vitest'
import { pendingTexts, readAgo, type PendingTextFacts } from './pending-text'

interface TextCase {
  about: string
  now: string
  entries: (PendingTextFacts & { says: string[]; read: string | null })[]
}

const cases = Object.entries(
  import.meta.glob<TextCase>('../../../contract/pending-text/*.json', {
    eager: true,
    import: 'default',
  }),
).map(([file, value]) => [file.replace(/^.*\/(.+)\.json$/, '$1'), value] as const)

describe('the pending text contract', () => {
  it('has cases', () => {
    expect(cases.length).toBeGreaterThan(0)
  })

  it.each(cases)('%s', (_, item) => {
    for (const entry of item.entries) {
      expect(pendingTexts(entry)).toEqual(entry.says)
      expect(entry.reading ? readAgo(entry.reading.observedAt, item.now) : null).toBe(entry.read)
    }
  })
})
