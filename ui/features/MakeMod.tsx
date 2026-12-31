import { useEffect, useState, type FormEvent } from 'react'
import type { Event, Past } from '../history'
import type { Desk } from '../requests'
import type { Target } from '../types'
import { Bar, Dialog } from './Dialog'
import { failure } from './failure'
import { writes } from './history'
import type { Note } from './Notice'
import { useTask } from './task'
import { count } from './words'

/** What Skyrim has in its Data folder. */
const inData =
  /^(data|textures|meshes|scripts|skse|interface|sound|music|seq|strings|shadersfx|grass|lodsettings|video|dyndolod|nemesis_engine|source|[^/]+\.(es[mpl]|bsa))$/i
/** Atrium's own names for the places that are not in the folder of Skyrim. */
const elsewhere = /^(documents|appdata|tool|output)\//i
// shortcut: looks at the first 20,000 files, raise it if a tool writes to more places than that
const MOST = 20_000

export type Place = { from: string | null; files: number }
/** The folders that can stand for Data, the fullest one first. */
export function placesOf(paths: string[]) {
  const found = new Map<string, Place>()
  for (const path of paths) {
    let from: string | null = null
    if (elsewhere.test(path)) {
      const parts = path.split('/')
      const at = parts.findIndex((part, i) => i > 0 && inData.test(part))
      if (at < 0 || !/^(tool|output)$/i.test(parts[0])) continue
      from = parts.slice(0, at).join('/')
    }
    const key = from?.toLowerCase() ?? ''
    const place = found.get(key) ?? { from, files: 0 }
    place.files += 1
    found.set(key, place)
  }
  return [...found.values()].sort((a, b) => b.files - a.files)
}

/** The paths of the files that an event left behind. */
async function pathsOf(desk: Desk, id: number, wanted = () => true) {
  const paths: string[] = []
  for (let total = 1; wanted() && paths.length < Math.min(total, MOST);) {
    const page = await desk.ask('eventFiles', { id, search: '', offset: paths.length, limit: 1000 })
    if (!page.files.length) break
    // Those that are gone still count for the next page.
    paths.push(...page.files.map(({ kind, path }) => (kind === 'removed' ? '' : path)))
    total = page.total
  }
  return paths.filter(Boolean)
}

/** The library takes none of these into a mod. */
const clutter = /(\.(log|tmp|bak|dmp|ess)|thumbs\.db)$/i
/** What wrote these files, with those of each. Undefined if a mod cannot have all of them. */
export async function writersOf(desk: Desk, files: string[]) {
  if (files.some((path) => clutter.test(path))) return
  const left = new Map(files.map((path) => [path.toLowerCase(), path]))
  const writer = async (path: string) => {
    const [last] = await desk.ask('fileHistory', { path }).catch((): Past[] => [])
    return last && last.change.kind !== 'removed' && writes(last.event) ? last.event : undefined
  }
  let looked = false
  const found: { event: Event; files: string[] }[] = []
  for (const [key, path] of left) {
    let event = await writer(path)
    if (!event && !looked) {
      // By itself Atrium only looks at its start and before a run.
      looked = true
      await desk.ask('lookOutside').catch(() => null)
      event = await writer(path)
    }
    if (!event) return
    const own = (await pathsOf(desk, event.id)).filter((path) => left.has(path.toLowerCase()))
    for (const path of own) left.delete(path.toLowerCase())
    if (left.has(key)) return
    found.push({ event, files: own })
  }
  return found
}

/** A name that no mod has yet, since a new version takes the place of the last one. */
export function freeName(
  { kind, subject }: Pick<Event, 'kind' | 'subject'>,
  mods: { name: string }[],
) {
  const name = kind === 'outside' ? 'Changed files' : subject + ' output'
  const taken = new Set(mods.map((mod) => mod.name.toLowerCase()))
  for (let n = 1; ; n++) {
    const free = n > 1 ? `${name} ${n}` : name
    if (!taken.has(free.toLowerCase())) return free
  }
}

/** Turns what a run wrote into a mod of the library. */
export function MakeMod({
  desk,
  event,
  target,
  profile,
  refresh,
  tell,
  close,
}: {
  desk: Desk
  event: Event
  target: () => Promise<Target>
  /** The profile that gets the mod. */
  profile: string
  refresh: () => Promise<unknown>
  tell: (note: Note) => void
  close: (done: boolean) => void
}) {
  const task = useTask(desk)
  const [name, setName] = useState(event.subject + ' output')
  const [places, setPlaces] = useState<Place[]>()
  const [chosen, setChosen] = useState(0)
  const [error, setError] = useState('')
  useEffect(() => {
    let wanted = true
    pathsOf(desk, event.id, () => wanted)
      .then((paths) => wanted && setPlaces(placesOf(paths)))
      .catch((err) => wanted && setError(failure(err).message))
    return () => {
      wanted = false
    }
  }, [desk, event.id])
  async function go(e: FormEvent) {
    e.preventDefault()
    setError('')
    const capture = { event: event.id, name: name.trim(), from: places![chosen].from }
    try {
      await task.run(async () =>
        desk.ask('capture', {
          capture: { ...capture, files: null },
          target: await target(),
        }),
      )
      await refresh()
      tell({ kind: 'check', title: 'Added ' + capture.name, text: `It is active in ${profile}.` })
      close(true)
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED') setError(message)
    }
  }
  const { progress } = task
  const place = (from: string | null) => from ?? 'Folder of Skyrim'
  return (
    <Dialog title="Make a mod" className="at-prof" locked={!!progress} close={() => close(false)}>
      <form noValidate onSubmit={(e) => void go(e)}>
        {progress ? (
          <Bar {...progress} />
        ) : (
          <div className="at-form at-name">
            <label className="t-small" htmlFor="at-makename">
              Name
            </label>
            <input
              id="at-makename"
              className="t-body"
              autoFocus
              maxLength={120}
              spellCheck={false}
              value={name}
              onChange={(e) => setName(e.currentTarget.value)}
            />
            <label className="t-small" htmlFor="at-makefrom">
              From
            </label>
            {places && places.length > 0 ? (
              <select
                id="at-makefrom"
                className="t-body"
                value={chosen}
                onChange={(e) => setChosen(Number(e.currentTarget.value))}
              >
                {places.map(({ from, files }, i) => (
                  <option key={i} value={i}>
                    {place(from)}, {count(files, 'file')}
                  </option>
                ))}
              </select>
            ) : (
              <span className="t-body muted">
                {places ? 'Nothing here belongs to Skyrim' : 'Looking at the files'}
              </span>
            )}
          </div>
        )}
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={progress && (task.stopping || !progress.cancellable)}
            onClick={progress ? task.stop : () => close(false)}
          >
            Cancel
          </button>
          {!progress && (
            <button className="at-btn t-strong primary" disabled={!name.trim() || !places?.length}>
              Make
            </button>
          )}
        </footer>
      </form>
    </Dialog>
  )
}
