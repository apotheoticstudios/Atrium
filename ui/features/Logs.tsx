import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../icons'
import {
  sources,
  type Level,
  type LogEntry,
  type LogPage,
  type LogsApi,
  type Source,
} from '../logs'
import { failure } from './failure'
import { More, Tool } from './Toolbar'
import { hint } from './Hint'
import { count, when } from './words'

const about: Record<Source, string> = {
  Atrium: 'Starting Atrium',
  Library: 'Importing and deleting mods',
  Profiles: 'Changing profiles, their mods and their plugins',
  Deploy: 'Deploying and purging',
  Tools: 'Starting Skyrim and tools',
}
const signs = {
  warning: { icon: 'warning', name: 'Warning', color: 'warning' },
  error: { icon: 'cross', name: 'Error', color: 'blocked' },
} as const

const clock = new Intl.DateTimeFormat('en-GB', { timeStyle: 'medium' })
const date = new Intl.DateTimeFormat('en-GB', { dateStyle: 'long' })
const dayOf = (time: number) => new Date(time).toDateString()

export type Line = LogEntry & { times: number }
/** Days with their lines, oldest first. A line that repeats the one before it only counts up. */
export function daysOf(entries: LogEntry[]) {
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
const profileOf = ({ profile, message }: LogEntry) =>
  profile && !message.includes(profile) ? profile : ''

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
export function Logs({ api }: { api: LogsApi }) {
  const [source, setSource] = useState<Source>()
  const [level, setLevel] = useState<Exclude<Level, 'info'>>()
  const [search, setSearch] = useState('')
  const text = search.trim()
  const key = [source, level, text].join('\n')
  const [page, setPage] = useState<LogPage & { key: string }>()
  const [rail, setRail] = useState<Partial<Record<Source, LogEntry[]>>>({})
  const [newest, setNewest] = useState<number>()
  const [error, setError] = useState('')
  const [end, setEnd] = useState(true)
  const [copied, setCopied] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  // How far the view is from the last line, and whether earlier lines were just added above it.
  const place = useRef({ left: 0, above: false })
  const fail = useCallback((err: unknown) => setError(failure(err).message), [])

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

  useEffect(() => {
    if (newest === undefined) return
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
  }, [api, newest, key, source, level, text, fail])

  async function earlier() {
    const { entries, next } = await api.page({ source, level, text, before: page!.next! })
    setPage((old) => {
      // Another view, or a second click.
      if (old?.key !== key || old.next !== page!.next) return old
      place.current = { left: below(box.current!), above: true }
      return { key, entries: [...old.entries, ...entries], next }
    })
  }

  // Stays on the newest line, unless the reader has scrolled up.
  const shown = page?.key
  useLayoutEffect(() => {
    place.current.left = 0
    setEnd(true)
  }, [shown])
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const { left, above } = place.current
    if (left < 8 || above) el.scrollTop = el.scrollHeight - el.clientHeight - left
    place.current = { left: below(el), above: false }
  }, [page])

  const days = useMemo(() => daysOf(page?.entries ?? []), [page])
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
          <button className="ln" aria-current={!source} onClick={() => setSource(undefined)}>
            <span>All</span>
          </button>
          {sources.map((name) => {
            const all = rail[name] ?? []
            const now = all.filter((entry) => dayOf(entry.time) === today)
            const worst = (['error', 'warning'] as const).find((l) =>
              now.some((e) => e.level === l),
            )
            return (
              <button
                key={name}
                className={'ln' + (now.length ? '' : ' quiet')}
                {...hint(about[name])}
                aria-current={source === name}
                onClick={() => setSource(name)}
              >
                <span>{name}</span>
                {worst && (
                  <b className={signs[worst].color} data-hint={signs[worst].name + ' today'}>
                    <Icon name={signs[worst].icon} />
                    <span className="sr">{signs[worst].name} today</span>
                  </b>
                )}
                {all.length > 0 && <i>{when(all[0].time)}</i>}
              </button>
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
            <Tool className="late" off="Atrium cannot save the log to a file yet">
              Save as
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
            {page?.next && (
              <button className="at-tool t-small" onClick={() => void earlier().catch(fail)}>
                Show earlier
              </button>
            )}
            {days.map(({ day, lines }) => (
              <section key={day}>
                <h3 className="t-path">{day === today ? 'Today' : date.format(lines[0].time)}</h3>
                {lines.map((line) => {
                  const sign = line.level === 'info' ? undefined : signs[line.level]
                  return (
                    <div key={line.id} className={'at-line t-path ' + line.level}>
                      <time dateTime={new Date(line.time).toISOString()}>
                        {clock.format(line.time)}
                      </time>
                      <span>{line.source}</span>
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
                        {line.times > 1 && <i>{count(line.times, 'time')}</i>}
                      </span>
                    </div>
                  )
                })}
              </section>
            ))}
          </div>
          {(error || (page && !days.length)) && (
            <div className="at-nolines t-body">
              <span role={error ? 'alert' : undefined}>
                {error || (level || text ? 'No lines match.' : 'Nothing happened here yet.')}
              </span>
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
    </div>
  )
}
