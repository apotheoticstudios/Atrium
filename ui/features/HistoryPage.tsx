import { memo, useCallback, useEffect, useState } from 'react'
import type { Event, OpenRun } from '../history'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { Profile, Target, Workspace } from '../types'
import { EventDetails } from './EventDetails'
import { failure } from './failure'
import { eventWords, signOf } from './history'
import { Sign } from './Mods'
import type { Note } from './Notice'
import { Tool } from './Toolbar'
import { count, hour } from './words'

/** What each filter shows. Everything without one is only under All. */
const views = {
  Profiles: ['profile'],
  Mods: ['import', 'remove', 'bring', 'capture'],
  Deploys: ['deploy', 'purge', 'recover', 'target', 'forget', 'resolve', 'settings'],
  Runs: ['game', 'tool', 'outside'],
}
type View = keyof typeof views
const PAGE = 200
const date = new Intl.DateTimeFormat('en-GB', { dateStyle: 'long' })
const dayOf = (time: number) => new Date(time).toDateString()

type Found = { events: Event[]; more: boolean }
/** Puts the newest events in front of the ones that are there already. */
function join(next: Found, old: Found): Found {
  const last = next.events.at(-1)
  const at = last ? old.events.findIndex((event) => event.id === last.id) : -1
  return at < 0 ? next : { events: [...next.events, ...old.events.slice(at + 1)], more: old.more }
}

/** Everything that Atrium, Skyrim and tools did, the newest first. */
export function History({
  desk,
  profile,
  profiles,
  at,
  news,
  ...actions
}: {
  desk: Desk
  profile: Profile
  profiles: Profile[]
  /** The filter to begin with, or the number of an event to open. */
  at: string | undefined
  /** Another value means that something happened. */
  news: unknown
  /** Saves the open profile. */
  save: () => Promise<Target>
  load: (workspace: Workspace) => void
  tell: (note: Note) => void
  runs: OpenRun[]
  refresh: () => Promise<unknown>
}) {
  const start = at && at in views ? (at as View) : undefined
  const [view, setView] = useState<View | undefined>(start)
  const [mine, setMine] = useState(!!start)
  const [search, setSearch] = useState('')
  const only = mine ? profile.id : undefined
  const text = search.trim()
  const key = [view, only, text].join('\n')
  const [found, setFound] = useState<Found & { key: string }>()
  const [error, setError] = useState('')
  const [tries, setTries] = useState(0)
  const [open, setOpen] = useState<Event>()
  const { save } = actions
  const wanted = Number(at)
  useEffect(() => {
    if (wanted)
      desk.ask('event', { id: wanted }).then(setOpen, (err) => setError(failure(err).message))
  }, [desk, wanted])
  const read = useCallback(
    async (before?: number) => {
      const kinds = view && views[view]
      const query = { kinds, profileId: only, search: text, before, limit: PAGE }
      const events = await desk.ask('events', { query })
      return { events, more: events.length === PAGE }
    },
    [desk, view, only, text],
  )
  useEffect(() => {
    let wanted = true
    setError('')
    // What is still on its way to the library belongs here too.
    void save()
      .catch(() => {})
      .then(() => read())
      .then(
        (next) =>
          wanted && setFound((old) => ({ key, ...(old?.key === key ? join(next, old) : next) })),
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [read, key, news, tries, save])
  async function earlier() {
    try {
      const next = await read(found!.events.at(-1)!.id)
      setFound((now) =>
        now === found ? { ...next, key, events: [...found!.events, ...next.events] } : now,
      )
    } catch (err) {
      setError(failure(err).message)
    }
  }
  const show = useCallback((event: Event) => setOpen(event), [])

  const days: { day: string; events: Event[] }[] = []
  for (const event of found?.events ?? []) {
    const day = dayOf(event.started)
    if (days.at(-1)?.day === day) days.at(-1)!.events.push(event)
    else days.push({ day, events: [event] })
  }
  const today = dayOf(Date.now())
  const waiting = found?.key !== key
  const narrowed = !!view || mine || !!text
  return (
    <>
      <div className="at-tools at-logbar" role="toolbar" aria-label="History">
        <div>
          <Tool pressed={!view} onClick={() => setView(undefined)}>
            All
          </Tool>
          {(Object.keys(views) as View[]).map((name) => (
            <Tool key={name} pressed={view === name} onClick={() => setView(name)}>
              {name}
            </Tool>
          ))}
          {(profiles.length > 1 || mine) && (
            <>
              <hr />
              <Tool
                title="Leaves out other profiles, and what belongs to none"
                pressed={mine}
                onClick={() => setMine(!mine)}
              >
                Only {profile.name}
              </Tool>
            </>
          )}
        </div>
      </div>
      <div
        role="table"
        aria-label="What happened"
        aria-busy={waiting && !error}
        className="at-sheet table at-mods at-history"
        onKeyDown={(e) => {
          const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
          const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('.what > button')]
          const from = rows.indexOf(e.target as HTMLElement)
          if (!step || from < 0) return
          e.preventDefault()
          rows[from + step]?.focus()
        }}
      >
        <div role="row" className="at-mod-head t-small">
          <span role="columnheader">Time</span>
          <span role="columnheader" aria-label="Result" />
          <span role="columnheader">
            <div className="at-find">
              <span>What</span>
              <label>
                <Icon name="search" />
                <input
                  className="t-small"
                  type="search"
                  placeholder="Search"
                  aria-label="Search names, failures and notes"
                  spellCheck={false}
                  value={search}
                  onChange={(e) => setSearch(e.currentTarget.value)}
                />
              </label>
            </div>
          </span>
          <span role="columnheader">Files</span>
        </div>
        {!error &&
          days.map(({ day, events }) => (
            <section key={day} role="rowgroup" aria-label={day === today ? 'Today' : day}>
              <h3 className="t-small">{day === today ? 'Today' : date.format(new Date(day))}</h3>
              {events.map((event) => (
                <Row key={event.id} event={event} show={show} />
              ))}
            </section>
          ))}
        {!error && !waiting && found.more && (
          <button className="at-tool t-small" onClick={() => void earlier()}>
            Show earlier
          </button>
        )}
        {error ? (
          <div className="at-none t-small" role="alert">
            <p>{error}</p>
            <button className="at-btn t-strong" onClick={() => setTries(tries + 1)}>
              Try again
            </button>
          </div>
        ) : (
          !days.length && (
            <p className="at-none t-small">
              {waiting ? 'Reading' : narrowed ? 'Nothing matches.' : 'Nothing is recorded yet.'}
            </p>
          )
        )}
      </div>
      {open && (
        <EventDetails
          first={open}
          {...{ desk, profile, profiles, ...actions }}
          changed={(event) => {
            // It can be further down than what is read again.
            const events = found!.events.map((old) => (old.id === event?.id ? event : old))
            setFound({ ...found!, events })
            setTries(tries + 1)
          }}
          close={() => setOpen(undefined)}
        />
      )}
    </>
  )
}

const Row = memo(function Row({ event, show }: { event: Event; show: (event: Event) => void }) {
  const { title, state, more } = eventWords(event)
  const sign = signOf(event)
  const rest = [state, more].filter(Boolean).join('. ')
  return (
    <div role="row" className="at-mod" onClick={() => show(event)}>
      <time role="cell" className="t-num muted" dateTime={new Date(event.started).toISOString()}>
        {hour(event.started)}
      </time>
      <span role="cell" className={'sign ' + (sign ?? '')}>
        {sign && <Icon name={sign} />}
      </span>
      <span role="cell" className="what">
        <button className="t-strong" data-hint={title}>
          {title}
        </button>
        {rest && (
          <span className={'t-small ' + (sign ?? 'muted')} data-hint={rest}>
            {rest}
          </span>
        )}
        {event.note && <Sign name="note" text={event.note} />}
      </span>
      <span role="cell" className="t-num muted" aria-label={count(event.files, 'file')}>
        {event.files > 0 && event.files.toLocaleString('en-US')}
      </span>
    </div>
  )
})
