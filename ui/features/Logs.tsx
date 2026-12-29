import {
  Fragment,
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import type { Event } from '../history'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { Target } from '../types'
import {
  sources,
  type Cursor,
  type FileEntry,
  type FileQuery,
  type FileSource,
  type Level,
  type LogEntry,
  type LogPage,
  type LogsApi,
  type Source,
} from '../logs'
import { Menu, type MenuAt } from './Dialog'
import { failure } from './failure'
import { eventWords } from './history'
import { below as under, More, Tool } from './Toolbar'
import { hint } from './Hint'
import { SaveReport } from './Report'
import { count, moment, when } from './words'

const about: Record<Source, string> = {
  Atrium: 'Starting Atrium',
  Library: 'Importing and deleting mods',
  Profiles: 'Changing profiles, their mods and their plugins',
  Deploy: 'Deploying and purging',
  Tools: 'Starting Skyrim and tools',
}
/** The logs that others write, and the technical one of Atrium. */
const files = {
  LOOT: { from: ['loot'], about: 'Sorting plugins', none: 'LOOT has not sorted yet.' },
  Details: {
    from: ['atrium', 'tools'],
    about: 'Every step of Atrium, with the codes of its failures',
    none: 'Nothing happened here yet.',
  },
  SKSE: {
    from: ['skse'],
    about: 'SKSE and its plugins',
    none: 'SKSE writes its logs when Skyrim starts.',
  },
  Papyrus: {
    from: ['papyrus'],
    about: 'The scripts of Skyrim and of mods',
    none: 'Skyrim only writes this log if bEnableLogging is 1 under [Papyrus] in Skyrim.ini.',
  },
  'Crash logs': {
    from: ['crash'],
    about: 'What Skyrim did when it crashed',
    none: 'No crash logs. The mod Crash Logger writes them.',
  },
} satisfies Record<string, { from: FileSource[]; about: string; none: string }>
type View = Source | keyof typeof files
const others = Object.keys(files) as (keyof typeof files)[]
const isFile = (view: View | undefined): view is keyof typeof files => !!view && view in files
/** Everything but the technical log, because that repeats what the lines of Atrium say. */
const mixed = others.flatMap((name) => (name === 'Details' ? [] : files[name].from))
/** Events that have a report or files. */
const RECORDED = ['game', 'tool', 'outside', 'deploy', 'purge', 'recover']
/** Lines of one answer, and how many **Show earlier** can get. */
const FEW = 1000
const MOST = 5000
const LOOK = 2000
const rails = others.map((name): FileQuery => ({ sources: files[name].from, limit: 200 }))

const signs = {
  warning: { icon: 'warning', name: 'Warning', color: 'warning' },
  error: { icon: 'cross', name: 'Error', color: 'blocked' },
} as const

const clock = new Intl.DateTimeFormat('en-GB', { timeStyle: 'medium' })
const date = new Intl.DateTimeFormat('en-GB', { dateStyle: 'long' })
const dayOf = (time: number) => new Date(time).toDateString()

/** A line of any log. Those of files have the name of theirs, and some have no time. */
export type Entry = Omit<LogEntry, 'source'> & { source: string; file?: string; exact?: boolean }
export type Line = Entry & { times: number }
/** Days with their lines, oldest first. A line that repeats the one before it only counts up. */
export function daysOf(entries: Entry[]) {
  const days: { day: string; lines: Line[] }[] = []
  for (const entry of [...entries].reverse()) {
    const day = dayOf(entry.time)
    if (days.at(-1)?.day !== day) days.push({ day, lines: [] })
    const { lines } = days.at(-1)!
    const last = lines.at(-1)
    const again =
      last &&
      last.message === entry.message &&
      last.source === entry.source &&
      last.file === entry.file &&
      last.profile === entry.profile
    if (again) lines[lines.length - 1] = { ...entry, times: last.times + 1 }
    else lines.push({ ...entry, times: 1 })
  }
  return days
}
/** Puts the newest page in front of the lines that are there already. */
export function joined(page: LogPage, old: LogPage): LogPage {
  const at = page.entries.findIndex((entry) => entry.id === old.entries[0]?.id)
  if (at < 0) return page
  return { entries: [...page.entries.slice(0, at), ...old.entries], next: old.next }
}
/** The profile, unless the message names it already. */
const profileOf = ({ profile, message }: Entry) =>
  profile && !message.includes(profile) ? profile : ''

let serial = 0
const nameOf = ({ source, file }: FileEntry) =>
  source === 'skse' ? file.replace(/\.log$/i, '') : { ...NAMES, skse: '' }[source]
const NAMES = {
  ...{ atrium: 'Atrium', loot: 'LOOT', tools: 'Tools' },
  ...{ papyrus: 'Papyrus', crash: 'Crash' },
}
const lineOf = (entry: FileEntry): Entry => ({
  id: --serial,
  time: entry.time,
  level: entry.level === 'debug' ? 'info' : entry.level,
  source: nameOf(entry),
  message: entry.message,
  profile: null,
  file: entry.file,
  exact: entry.exact,
})
/**
 * Mixes the lines of Atrium with those of files, newest first. Where one of the two has earlier
 * lines that are not here yet, nothing before that shows up, because it would look complete.
 */
export function mix(
  page: Pick<LogPage, 'next'> & { entries: Entry[] },
  own: Entry[],
  more: boolean,
) {
  const from = Math.max(
    page.next ? page.entries.at(-1)!.time : -Infinity,
    more ? own[0].time : -Infinity,
  )
  return [...page.entries]
    .reverse()
    .concat(own)
    .filter(({ time }) => time >= from)
    .sort((a, b) => a.time - b.time)
    .reverse()
}
/** Reads the newest lines of files, and what they get from then on. They tell of no change. */
function useFollowed(api: LogsApi, queries: FileQuery[], off: boolean, fail: (e: unknown) => void) {
  const [now, setNow] = useState<{ key: string; all: Entry[][] }>()
  const key = JSON.stringify(queries)
  useEffect(() => {
    if (off) return
    const queries = JSON.parse(key) as FileQuery[]
    let timer: ReturnType<typeof setTimeout> | undefined
    let wanted = true
    let all: Entry[][] | undefined
    let cursors: Cursor[] = []
    const look = async () => {
      const answers = await Promise.all(queries.map((query, i) => api.files(query, cursors[i])))
      if (!wanted) return
      cursors = answers.map(({ cursor }) => cursor)
      if (!all || answers.some(({ entries }) => entries.length)) {
        all = answers.map(({ entries }, i) =>
          [...(all?.[i] ?? []), ...entries.map(lineOf)].slice(-queries[i].limit),
        )
        setNow({ key, all })
      }
      timer = setTimeout(() => void look().catch(fail), LOOK)
    }
    void look().catch((err) => wanted && fail(err))
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [api, key, off, fail])
  return now
}

/** How far the view is from the last line. */
const below = (el: HTMLElement) => el.scrollHeight - el.clientHeight - el.scrollTop

/** Marks what was searched for. */
function Found({ in: message, text }: { in: string; text: string }) {
  // A path that is too long for a line breaks after a slash.
  const whole = (part: string) =>
    part.split(/(?<=[\\/])(?=\S)/).map((piece, i) => (
      <Fragment key={i}>
        {i > 0 && <wbr />}
        {piece}
      </Fragment>
    ))
  if (!text) return whole(message)
  const parts = message.split(new RegExp(`(${text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')})`, 'iu'))
  return parts.map((part, i) => (
    <Fragment key={i}>{i % 2 ? <mark>{part}</mark> : whole(part)}</Fragment>
  ))
}

/** What Atrium did, like a terminal: the newest line is at the bottom. */
export function Logs({
  api,
  desk,
  reaches,
  save,
  show,
}: {
  api: LogsApi
  desk?: Desk
  /** Whether a deploy goes to Skyrim itself. */
  reaches?: boolean
  /** Saves the profile, which the report is about. */
  save: () => Promise<Target>
  /** Opens what is known about an event. */
  show: (event: Event) => void
}) {
  const [view, setView] = useState<View>()
  const [level, setLevel] = useState<Exclude<Level, 'info'>>()
  const [search, setSearch] = useState('')
  const text = search.trim()
  const key = [view, level, text].join('\n')
  const source = isFile(view) ? undefined : view
  const onlyFile = isFile(view)
  const [reporting, setReporting] = useState(false)
  const [events, setEvents] = useState<{ at: MenuAt; all: Event[] }>()
  /** How many lines of files, for the view with this key. */
  const [most, setMost] = useState({ key: '', limit: FEW })
  const limit = most.key === key ? most.limit : FEW
  const [page, setPage] = useState<LogPage & { key: string }>()
  const [rail, setRail] = useState<Partial<Record<View, Entry[]>>>({})
  const [newest, setNewest] = useState<number>()
  const [error, setError] = useState('')
  const [end, setEnd] = useState(true)
  const [copied, setCopied] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  // How far the view is from the last line, and which one that is.
  const place = useRef({ left: 0, last: 0 })
  const fail = useCallback((err: unknown) => setError(failure(err).message), [])
  /** Whether the profile has this log on. It is missing if the profile has no Skyrim.ini. */
  const [papyrus, setPapyrus] = useState<{ on?: boolean }>()
  useEffect(() => {
    if (view !== 'Papyrus' || !desk) return
    let wanted = true
    save()
      .then((target) => desk.ask('iniSettings', { target }))
      .then((files) => {
        const own = files.find(([name]) => name === 'Skyrim.ini')?.[1]
        const on = own?.some(
          ({ section, key, value }) =>
            (section + key).toLowerCase() === 'papyrusbenablelogging' && value?.trim() === '1',
        )
        if (wanted) setPapyrus({ on })
      }, fail)
    return () => {
      wanted = false
    }
  }, [view, desk])
  async function turnOn() {
    const setting = { section: 'Papyrus', key: 'bEnableLogging', value: '1' }
    const changes = [{ file: 'Skyrim.ini', ...setting }]
    await desk!.ask('setIni', { target: await save(), changes })
    setPapyrus({ on: true })
  }

  // The desktop tells of every line. It stops after a failure, because every failure adds a line
  // itself.
  useEffect(() => {
    if (error) return
    let timer: ReturnType<typeof setTimeout> | undefined
    let last = 0
    let wanted = true
    const show = () => {
      timer = undefined
      setNewest(last)
    }
    const sub = api.added((id) => {
      last = Math.max(last, id)
      // Many lines at once show up together.
      if (wanted) timer ??= setTimeout(show, 50)
    })
    void sub
      .then(() => api.page({}))
      .then(({ entries }) => {
        last = Math.max(last, entries[0]?.id ?? 0)
        if (wanted) show()
      })
      .catch(fail)
    return () => {
      wanted = false
      clearTimeout(timer)
      void sub.then((stop) => stop())
    }
  }, [api, error, fail])

  useEffect(() => {
    if (!newest) return
    let wanted = true
    void Promise.all(
      sources.map(async (s) => [s, (await api.page({ source: s })).entries] as const),
    )
      .then((all) => wanted && setRail(Object.fromEntries(all)))
      .catch(fail)
    return () => {
      wanted = false
    }
  }, [api, newest, fail])

  const fromFiles = isFile(view) ? files[view].from : view ? [] : mixed
  const inFiles = useFollowed(
    api,
    [{ sources: fromFiles, levels: level && [level], search: text, limit }],
    !!error || !fromFiles.length,
    fail,
  )
  const inRail = useFollowed(api, rails, !!error, fail)

  useEffect(() => {
    if (newest === undefined) return
    if (onlyFile) return setPage({ entries: [], next: null, key })
    let wanted = true
    void api
      .page({ source, level, text })
      .then((next) => {
        if (!wanted) return
        setPage((old) => ({ ...(old?.key === key ? joined(next, old) : next), key }))
      })
      .catch(fail)
    return () => {
      wanted = false
    }
  }, [api, newest, key, source, onlyFile, level, text, fail])

  /** Of this view. While more of it is on its way, what is here stays. */
  const own = useMemo(() => {
    const [query] = inFiles ? (JSON.parse(inFiles.key) as FileQuery[]) : []
    const same =
      fromFiles.length &&
      query?.sources.join() === fromFiles.join() &&
      query.levels?.[0] === level &&
      query.search === text
    return same
      ? { lines: inFiles!.all[0], more: inFiles!.all[0].length >= query.limit }
      : undefined
  }, [inFiles, fromFiles.join(), level, text])
  const waiting = page?.key !== key || (fromFiles.length > 0 && !own)
  const canMore = !!own?.more && limit < MOST
  async function earlier() {
    if (canMore) setMost({ key, limit: MOST })
    if (!page?.next) return
    const { entries, next } = await api.page({ source, level, text, before: page.next })
    setPage((old) =>
      // Another view, or a second click.
      old?.key !== key || old.next !== page.next
        ? old
        : { key, entries: [...old.entries, ...entries], next },
    )
  }

  // The lines of the last view stay until the new ones are there.
  const kept = useRef<Entry[]>([])
  const lines = useMemo(
    () => (waiting ? kept.current : mix(page!, own?.lines ?? [], canMore)),
    [waiting, page, own, canMore],
  )
  kept.current = lines
  const days = useMemo(() => daysOf(lines), [lines])

  // Stays on the newest line, unless the reader has scrolled up.
  const shown = waiting ? undefined : key
  useLayoutEffect(() => {
    if (!shown) return
    place.current.left = 0
    setEnd(true)
  }, [shown])
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const { left, last } = place.current
    const id = lines[0]?.id ?? 0
    // With the same last line, others were added above.
    if (left < 8 || id === last) el.scrollTop = el.scrollHeight - el.clientHeight - left
    place.current = { left: below(el), last: id }
  }, [days, shown])

  // In a narrower window the lines get higher, which moves the newest one out of view.
  useEffect(() => {
    const stay = () => {
      const el = box.current
      if (el && place.current.left < 8) el.scrollTop = el.scrollHeight
    }
    addEventListener('resize', stay)
    return () => removeEventListener('resize', stay)
  }, [])

  const today = dayOf(Date.now())
  const copy = () => {
    const lines = days.flatMap(({ lines }) =>
      lines.map((line) => {
        const stamp = new Date(line.time).toLocaleString('sv-SE')
        const more = [profileOf(line), line.times > 1 ? count(line.times, 'time') : '']
        return [stamp, line.source, line.message, ...more].filter(Boolean).join('  ')
      }),
    )
    void navigator.clipboard.writeText(lines.join('\n')).then(() => {
      setCopied(true)
      setTimeout(() => setCopied(false), 2000)
    })
  }
  return (
    <div className="at-logs">
      <nav className="at-librail at-lograil" aria-label="Log sources">
        <div className="scroll">
          <button className="ln" aria-current={!view} onClick={() => setView(undefined)}>
            <span>All</span>
          </button>
          {[...sources, ...others].map((name) => {
            const at = isFile(name) ? others.indexOf(name) : -1
            const all = (at < 0 ? rail[name] : inRail?.all[at]) ?? []
            const now = all.filter((entry) => dayOf(entry.time) === today)
            const worst = (['error', 'warning'] as const).find((l) =>
              now.some((e) => e.level === l),
            )
            const last = Math.max(...all.map((entry) => entry.time))
            return (
              <Fragment key={name}>
                {name === 'SKSE' && <h3 className="t-small">Game</h3>}
                <button
                  className={'ln' + (now.length ? '' : ' quiet')}
                  {...hint(isFile(name) ? files[name].about : about[name])}
                  aria-current={view === name}
                  onClick={() => setView(name)}
                >
                  <span>{name}</span>
                  {worst && (
                    <b className={signs[worst].color} data-hint={signs[worst].name + ' today'}>
                      <Icon name={signs[worst].icon} />
                      <span className="sr">{signs[worst].name} today</span>
                    </b>
                  )}
                  {all.length > 0 && <i>{when(last)}</i>}
                </button>
              </Fragment>
            )
          })}
        </div>
      </nav>
      <div>
        <div className="at-tools at-logbar" role="toolbar" aria-label="Logs">
          <div>
            <Tool pressed={!level} onClick={() => setLevel(undefined)}>
              All
            </Tool>
            {(['warning', 'error'] as const).map((l) => (
              <Tool
                key={l}
                title={signs[l].name + 's'}
                label={signs[l].name + 's'}
                pressed={level === l}
                onClick={() => setLevel(l)}
              >
                <span className={signs[l].color}>
                  <Icon name={signs[l].icon} />
                </span>
              </Tool>
            ))}
          </div>
          <div>
            <Tool title="Copy the lines shown" disabled={!days.length} onClick={copy}>
              {copied ? 'Copied' : 'Copy'}
            </Tool>
            <Tool
              title="The last runs and deploys, with their report, files and note"
              off={desk ? undefined : 'Open the desktop app to see them'}
              onClick={(e) => {
                if (events) return setEvents(undefined)
                const at = under(e)
                const query = { kinds: RECORDED, limit: 30 }
                desk!.ask('events', { query }).then((all) => setEvents({ at, all }), fail)
              }}
            >
              Runs
            </Tool>
            <Tool
              className="late"
              title="For somebody who helps you"
              off={desk ? undefined : 'Open the desktop app to save a report'}
              onClick={() => setReporting(true)}
            >
              Save report
            </Tool>
            <Tool className="late" off="Atrium cannot open the folder of the log yet">
              Open folder
            </Tool>
            <More />
          </div>
        </div>
        <section className="at-log" aria-label="Log">
          <div className="at-log-head t-small">
            <span>Time</span>
            <span>Source</span>
            <div className="at-find">
              <span>Message</span>
              <label>
                <Icon name="search" />
                <input
                  className="t-small"
                  type="search"
                  placeholder="Search"
                  aria-label="Search the log"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </label>
            </div>
          </div>
          <div
            ref={box}
            className="at-lines"
            role="log"
            aria-live="off"
            aria-label="Log lines"
            tabIndex={0}
            onScroll={(e) => {
              place.current.left = below(e.currentTarget)
              setEnd(place.current.left < 8)
            }}
          >
            {!waiting && (page!.next || canMore) && (
              <button className="at-tool t-small" onClick={() => void earlier().catch(fail)}>
                Show earlier
              </button>
            )}
            {days.map(({ day, lines }) => (
              <section key={day}>
                <h3 className="t-path">{day === today ? 'Today' : date.format(lines[0].time)}</h3>
                {lines.map((line) => (
                  <Row key={line.id} line={line} times={line.times} text={text} />
                ))}
              </section>
            ))}
          </div>
          {(error || (!waiting && !days.length)) && (
            <div className="at-nolines t-body">
              <span role={error ? 'alert' : undefined}>
                {error ||
                  (level || text
                    ? 'No lines match.'
                    : view === 'Papyrus' && papyrus?.on
                      ? reaches
                        ? 'It is on. Skyrim writes this log from its next start.'
                        : 'It is on in this profile, but Atrium does not give its INI files to Skyrim yet.'
                      : isFile(view)
                        ? files[view].none
                        : 'Nothing happened here yet.')}
              </span>
              {view === 'Papyrus' && papyrus && !papyrus.on && !error && !level && !text && (
                <button
                  className="at-btn t-strong"
                  disabled={papyrus.on === undefined}
                  {...hint(
                    papyrus.on === undefined
                      ? 'This profile has no Skyrim.ini. Import it under Profiles first.'
                      : undefined,
                  )}
                  onClick={() => void turnOn().catch(fail)}
                >
                  Turn on
                </button>
              )}
              {error ? (
                <button className="at-btn t-strong" onClick={() => setError('')}>
                  Try again
                </button>
              ) : (
                (level || text) && (
                  <button
                    className="at-btn t-strong"
                    onClick={() => {
                      setLevel(undefined)
                      setSearch('')
                    }}
                  >
                    Show all lines
                  </button>
                )
              )}
            </div>
          )}
          {!end && days.length > 0 && (
            <button
              className="at-latest t-strong"
              onClick={() => {
                box.current!.scrollTop = box.current!.scrollHeight
                box.current!.focus()
              }}
            >
              Latest
            </button>
          )}
        </section>
      </div>
      {events && (
        <Menu
          at={events.at}
          id="at-runs"
          label="Runs"
          items={
            events.all.length
              ? events.all.map((event) => {
                  const { title, state } = eventWords(event)
                  return {
                    label: [title, state].filter(Boolean).join(', '),
                    hint: moment(event.started),
                    go: () => show(event),
                  }
                })
              : [{ label: 'Nothing is recorded yet', disabled: true, go: () => {} }]
          }
          close={() => setEvents(undefined)}
        />
      )}
      {reporting && <SaveReport desk={desk!} save={save} close={() => setReporting(false)} />}
    </div>
  )
}

/** Files can have thousands of them, so only new ones are drawn. */
const Row = memo(
  function Row({ line, times, text }: { line: Line; times: number; text: string }) {
    const sign = line.level === 'info' ? undefined : signs[line.level]
    return (
      <div className={'at-line t-path ' + line.level}>
        <time dateTime={new Date(line.time).toISOString()}>
          {line.exact !== false && clock.format(line.time)}
        </time>
        <span data-hint={line.source}>{line.source}</span>
        <span>
          {sign && (
            <b data-hint={sign.name}>
              <Icon name={sign.icon} />
              <span className="sr">{sign.name}</span>
            </b>
          )}
        </span>
        <span>
          <Found in={line.message} text={text} />
          {profileOf(line) && (
            <i>
              <Found in={profileOf(line)} text={text} />
            </i>
          )}
          {times > 1 && <i>{count(times, 'time')}</i>}
        </span>
      </div>
    )
  },
  (old, now) => old.line.id === now.line.id && old.times === now.times && old.text === now.text,
)
