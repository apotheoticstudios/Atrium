import { useSyncExternalStore } from 'react'
import type { Progress } from './types'

/** Which windows wait for something else that Atrium does, and how far that is if it says so. */
export type Waiting = [titles: string[], what: Progress | null]
let now: Waiting = [[], null]
const all = new Set<() => void>()

/** The desktop says this again and again while one waits, and once when none does any more. */
export function hear(next: Waiting) {
  now = next
  for (const tell of all) tell()
}
void window.__TAURI__?.event.listen<Waiting>('request-waiting', (e) => hear(e.payload))
const follow = (tell: () => void) => {
  all.add(tell)
  return () => void all.delete(tell)
}

/** What a window says while it waits, and how far that is in percent. It goes on by itself. */
export function useWaiting(title: string) {
  const [titles, what] = useSyncExternalStore(follow, () => now)
  if (!titles.includes(title)) return
  if (!what) return { text: 'Waiting until Atrium is done with something else', at: undefined }
  const { stage, done, total } = what
  const at = total ? (done / total) * 100 : undefined
  const count = (n: number) => n.toLocaleString('en-US')
  // Others count bytes.
  const far =
    stage === 'Building outfits' ? `${count(done)} of ${count(total)}` : `${Math.floor(at ?? 0)}%`
  return { text: `Waiting: ${stage}${total ? `, ${far}` : ''}`, at }
}
