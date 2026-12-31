import { useEffect, useState, type KeyboardEvent, type ReactNode } from 'react'
import type { Event, FileChange, FileChanges, OpenRun, Past, Verdict } from '../history'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { Profile, Target } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { hint } from './Hint'
import { eventWords, isBad, isRun, signOf, verdicts, writes } from './history'
import { MakeMod } from './MakeMod'
import type { Note } from './Notice'
import { SaveReport } from './Report'
import { Changed, Release, RunReport } from './RunReport'
import { shortGame } from './skyrim'
import { Tool } from './Toolbar'
import { count, fileName, lasted, moment } from './words'

const kinds = { added: 'Added', changed: 'Changed', removed: 'Removed', moved: 'Moved' }
const MORE = 200

/** Everything about one event. */
export function EventDetails({
  first,
  desk,
  profile,
  profiles,
  save,
  tell,
  runs,
  refresh,
  close,
}: {
  first: Event
  desk: Desk
  profile: Profile
  profiles: Profile[]
  save: () => Promise<Target>
  tell: (note: Note) => void
  /** What runs now. */
  runs: OpenRun[]
  /** Reads the library again. */
  refresh: () => Promise<unknown>
  close: () => void
}) {
  // The history of a file leads to other events.
  const [event, setEvent] = useState(first)
  const [tab, setTab] = useState<'about' | 'report' | 'files'>(firstTab(first))
  const [making, setMaking] = useState(false)
  const [reporting, setReporting] = useState(false)
  const show = (event: Event) => {
    setEvent(event)
    setTab(firstTab(event))
  }
  const { title, state } = eventWords(event)
  const sign = signOf(event)
  const tabs = {
    about: { label: 'Overview', number: undefined },
    ...(hasReport(event) ? { report: { label: 'Report', number: undefined } } : {}),
    ...(event.files ? { files: { label: 'Files', number: event.files } } : {}),
  } as Record<typeof tab, { label: string; number?: number }>
  const keys = Object.keys(tabs) as (typeof tab)[]
  function onKeyDown(e: KeyboardEvent<HTMLElement>) {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    if (!step) return
    const at = (keys.indexOf(tab) + step + keys.length) % keys.length
    setTab(keys[at])
    ;(e.currentTarget.children[at] as HTMLElement).focus()
  }
  const own = profiles.find((p) => p.id === event.profileId)
  const running = runs.some(({ id }) => id === event.id)
  /** The profile of the event, or the open one if that is gone. */
  async function targetOf() {
    const mine = await save()
    return !own || own.id === profile.id ? mine : { id: own.id, revision: own.revision }
  }
  return (
    <Dialog
      title={title}
      beside={state && <span className={'state t-small ' + (sign ?? '')}>{state}</span>}
      className="at-details at-event"
      close={close}
    >
      {keys.length > 1 && (
        <div
          className="at-switch t-small"
          role="tablist"
          aria-label="About this"
          onKeyDown={onKeyDown}
        >
          {keys.map((key) => (
            <button
              key={key}
              role="tab"
              aria-selected={key === tab}
              tabIndex={key === tab ? 0 : -1}
              autoFocus={key === tab}
              onClick={() => setTab(key)}
            >
              {tabs[key].label}
              {tabs[key].number !== undefined && (
                <span>{tabs[key].number.toLocaleString('en-US')}</span>
              )}
            </button>
          ))}
        </div>
      )}
      <div
        // Starts at the top each time.
        key={event.id + tab}
        className={'body ' + tab}
        role="tabpanel"
        aria-label={tabs[tab].label}
        tabIndex={0}
      >
        {tab === 'about' && (
          <About key={event.id} {...{ desk, event }} profile={own?.name} changed={setEvent} />
        )}
        {tab === 'report' && <RunReport key={event.id} {...{ desk, event, show }} />}
        {tab === 'files' && <Files key={event.id} {...{ desk, event }} show={show} />}
      </div>
      <footer>
        {running && (
          <Release desk={desk} id={event.id} name={event.subject} className="at-btn t-strong" />
        )}
        {tab === 'report' && (
          <button
            className="at-btn t-strong"
            {...hint('For somebody who helps you. You see all of it first.')}
            onClick={() => setReporting(true)}
          >
            Save report
          </button>
        )}
        {tab === 'files' && writes(event) && (
          <button
            className="at-btn t-strong"
            {...hint('Copy them into the library, so that you can disable or undo them')}
            onClick={() => setMaking(true)}
          >
            Make a mod
          </button>
        )}
        <button className="at-btn t-strong primary done" onClick={close}>
          Done
        </button>
      </footer>
      {reporting && (
        <SaveReport {...{ desk, save }} run={event.id} close={() => setReporting(false)} />
      )}
      {making && (
        <MakeMod
          {...{ desk, event, refresh, tell }}
          profile={(own ?? profile).name}
          target={targetOf}
          close={(done) => {
            setMaking(false)
            if (done) close()
          }}
        />
      )}
    </Dialog>
  )
}
const hasReport = (event: Event) =>
  isRun(event) && (event.outcome === 'done' || event.outcome === 'stopped')
const firstTab = (event: Event) => (hasReport(event) && isBad(event) ? 'report' : 'about')

function About({
  desk,
  event,
  profile,
  changed,
}: {
  desk: Desk
  event: Event
  profile: string | undefined
  changed: (event: Event) => void
}) {
  const [note, setNote] = useState(event.note ?? '')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const { more } = eventWords(event)
  const { started, ended, details } = event
  const text = (name: string) => String(details[name] ?? '')
  const unseen = details.verdict === 'unclear' && details.code === null
  const fact = (label: string, value: ReactNode) =>
    value && (
      <>
        <span className="label t-small">{label}</span>
        <span className="t-body">{value}</span>
      </>
    )
  async function keep(change: () => Promise<Event>) {
    setBusy(true)
    setError('')
    try {
      changed(await change())
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  return (
    <div className="at-form">
      {hasReport(event) && (
        <>
          <label className="label t-small" htmlFor="at-verdict">
            Result
          </label>
          <select
            id="at-verdict"
            className="t-body"
            {...hint(
              'This is a guess. Correct it if it is wrong, because Atrium compares later runs with good ones.',
            )}
            value={text('said')}
            disabled={busy}
            onChange={(e) => {
              const verdict = e.currentTarget.value || null
              void keep(() => desk.ask('setVerdict', { id: event.id, verdict }))
            }}
          >
            <option value="">{verdicts[details.verdict as Verdict]}</option>
            {Object.entries(verdicts)
              .filter(([key]) => key !== details.verdict)
              .map(([key, label]) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
          </select>
        </>
      )}
      {fact('End', unseen ? 'Atrium did not see how it ended.' : text('meaning'))}
      {!hasReport(event) && fact(event.failure ? 'Why' : 'Details', more)}
      {fact('Time', moment(started))}
      {fact(
        'Took',
        hasReport(event) ? more : ended && ended - started > 999 && lasted(ended - started),
      )}
      {isRun(event) && fact('Program', text('program'))}
      {event.kind === 'game' && fact('Version', shortGame(text('version')))}
      {event.kind !== 'profile' && fact('Profile', profile)}
      {fact('Folder', event.kind === 'deploy' && String(event.details.folder ?? ''))}
      <label className="label t-small" htmlFor="at-eventnote">
        Note
      </label>
      <div className="at-eventnote">
        <textarea
          id="at-eventnote"
          className="t-body"
          rows={3}
          maxLength={1000}
          {...hint('Atrium keeps entries with a note. It deletes the others after 180 days.')}
          value={note}
          disabled={busy}
          onChange={(e) => setNote(e.currentTarget.value)}
        />
        {note.trim() !== (event.note ?? '') && (
          <button
            className="at-btn t-strong"
            disabled={busy}
            onClick={() => void keep(() => desk.ask('setNote', { id: event.id, text: note }))}
          >
            Save note
          </button>
        )}
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
      </div>
    </div>
  )
}

const toTop = (el: HTMLElement | null) => {
  if (el) el.parentElement!.scrollTop = 0
}
/** The files that an event changed, and what else ever happened to one of them. */
function Files({ desk, event, show }: { desk: Desk; event: Event; show: (event: Event) => void }) {
  const [search, setSearch] = useState('')
  const [limit, setLimit] = useState(MORE)
  const [found, setFound] = useState<FileChanges>()
  const [error, setError] = useState('')
  const [one, setOne] = useState<FileChange>()
  const [past, setPast] = useState<Past[]>()
  const fail = (err: unknown) => setError(failure(err).message)
  useEffect(() => {
    let wanted = true
    const query = { id: event.id, search: search.trim() }
    void (async () => {
      const files: FileChange[] = []
      let total = 1
      // One answer has at most 1,000.
      while (wanted && files.length < Math.min(limit, total)) {
        const next = { offset: files.length, limit: Math.min(1000, limit - files.length) }
        const page = await desk.ask('eventFiles', { ...query, ...next })
        files.push(...page.files)
        total = page.files.length ? page.total : files.length
        if (!page.total) break
      }
      if (wanted) setFound({ files, total: Math.max(total, files.length) })
    })().catch((err) => wanted && fail(err))
    return () => {
      wanted = false
    }
  }, [desk, event.id, search, limit])
  useEffect(() => {
    if (!one) return
    let wanted = true
    setPast(undefined)
    desk.ask('fileHistory', { path: one.path }).then(
      (past) => wanted && setPast(past),
      (err) => wanted && fail(err),
    )
    return () => {
      wanted = false
    }
  }, [desk, one])
  const problem = error && (
    <p className="at-fail2 t-small" role="alert">
      {error}
    </p>
  )
  if (one)
    return (
      <>
        <div className="bar" ref={toTop}>
          <Tool onClick={() => setOne(undefined)}>Back</Tool>
          <b className="t-path">{one.path}</b>
        </div>
        {problem}
        {one.kind !== 'moved' && /\.(ini|toml|json|txt|ccc)$/i.test(one.path) && (
          <Changed desk={desk} id={event.id} path={one.path} />
        )}
        <ul className="at-facts past" aria-label="What happened to this file">
          {past?.map(({ change, event: other }) => {
            const { title } = eventWords(other)
            return (
              <li key={other.id}>
                <span className="t-small muted">{moment(other.started)}</span>
                <span className="t-small">{kinds[change.kind]}</span>
                {other.id === event.id ? (
                  <span className="t-body">{title}</span>
                ) : (
                  <button className="link t-body" data-hint={title} onClick={() => show(other)}>
                    {title}
                  </button>
                )}
                <span className="t-small muted" data-hint={change.source ?? undefined}>
                  {change.source}
                </span>
              </li>
            )
          })}
        </ul>
      </>
    )
  return (
    <>
      <div className="bar">
        <div className="at-find">
          <label>
            <Icon name="search" />
            <input
              className="t-small"
              type="search"
              placeholder="Search"
              aria-label="Search files"
              spellCheck={false}
              value={search}
              onChange={(e) => {
                setSearch(e.currentTarget.value)
                setLimit(MORE)
              }}
            />
          </label>
        </div>
      </div>
      {problem}
      <ul className="at-facts" aria-label="Files">
        {found?.files.map((change) => (
          <li key={change.path}>
            <span className="t-small">{kinds[change.kind]}</span>
            <button
              className="link t-path"
              data-hint={change.from ? `${change.path}, from ${change.from}` : change.path}
              onClick={() => setOne(change)}
            >
              <span>{change.path.slice(0, -fileName(change.path).length)}</span>
              <span>{fileName(change.path)}</span>
            </button>
            <span className="t-small muted" data-hint={change.source ?? undefined}>
              {change.source}
            </span>
            <span className="t-num muted">{change.bytes !== null && bytes(change.bytes)}</span>
          </li>
        ))}
        {found && !found.files.length && <li className="t-small muted">No files match.</li>}
      </ul>
      {found && found.total > found.files.length && (
        <Tool onClick={() => setLimit(limit + 1000)}>
          Show more of {count(found.total, 'file')}
        </Tool>
      )}
    </>
  )
}
