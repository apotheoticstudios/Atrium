import { useEffect, useState, type ReactNode } from 'react'
import type { Cause, Event, RunReport as Report, TextChange } from '../history'
import type { Desk } from '../requests'
import { failure } from './failure'
import { hint } from './Hint'
import { differences, eventWords } from './history'
import { Copy } from './ModDetails'
import { Differences } from './Restore'
import { Tool } from './Toolbar'
import { count, fileName, moment } from './words'

const certain: Record<Cause['certainty'], [label: string, title: string]> = {
  proved: ['Certain', 'A log says so itself'],
  strong: ['Likely', 'It happened there'],
  hint: ['Maybe', 'It was in use at that moment, which is often innocent'],
}
const FEW = 10

/** What a run left behind, and why it may have gone wrong. */
export function RunReport({
  desk,
  event,
  show,
}: {
  desk: Desk
  event: Event
  show: (event: Event) => void
}) {
  const [report, setReport] = useState<Report>()
  const [error, setError] = useState('')
  const [log, setLog] = useState<{ file: string; text?: string }>()
  useEffect(() => {
    let wanted = true
    desk.ask('runReport', { id: event.id }).then(
      (report) => wanted && setReport(report),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [desk, event])
  async function read(file: string) {
    setError('')
    setLog({ file })
    try {
      const text = await desk.ask('runText', { id: event.id, file })
      setLog((now) => now && { file, text })
    } catch (err) {
      setLog(undefined)
      setError(failure(err).message)
    }
  }
  const problem = error && (
    <p className="at-fail2 t-small" role="alert">
      {error}
    </p>
  )
  if (log)
    return (
      <>
        <div className="bar">
          <Tool onClick={() => setLog(undefined)}>Back</Tool>
          <b className="t-path">{fileName(log.file)}</b>
          {log.text && <Copy text={log.text} title="Copy the whole log" />}
        </div>
        <pre className="t-path" tabIndex={0} aria-label="Crash log" aria-busy={!log.text}>
          {log.text}
        </pre>
      </>
    )
  if (!report) return problem || <p className="t-small muted">Reading</p>
  const { causes, findings, same, lastGood, since, between } = report
  const reports = findings.filter(({ kind }) => kind === 'crash' || kind === 'freeze')
  const said = findings
    .filter(({ kind }) => kind === 'log')
    .sort((a, b) => Number(b.data.level === 'error') - Number(a.data.level === 'error'))
  const link = (event: Event, text: string) => (
    <button className="link t-body" onClick={() => show(event)}>
      {text}
    </button>
  )
  return (
    <>
      {problem}
      {(causes.length > 0 || reports.length > 0) && (
        <section aria-label="Likely causes">
          <h3 className="t-small">
            Likely causes
            {reports.map(({ file }) => (
              <Tool key={file} title={fileName(file)} onClick={() => void read(file)}>
                Show crash log
              </Tool>
            ))}
          </h3>
          <Long
            items={causes}
            row={(cause, i) => {
              const [label, title] = certain[cause.certainty]
              const more = [
                cause.source,
                cause.changed && 'new since the last good run',
                cause.old && 'the last good run had this too',
              ].filter(Boolean)
              return (
                <li key={i}>
                  <span className="t-small muted" data-hint={title}>
                    {label}
                  </span>
                  <span className="t-body">
                    {cause.text}
                    {more.length > 0 && <i className="t-small muted">{more.join(', ')}</i>}
                  </span>
                </li>
              )
            }}
          />
          {!causes.length && <p className="t-small muted">The log names no mod.</p>}
        </section>
      )}
      {same.length > 0 && (
        <section aria-label="Same crash before">
          <h3 className="t-small">Same crash before</h3>
          <Long
            items={same}
            row={(event) => (
              <li key={event.id} className="wide">
                {link(event, moment(event.started))}
              </li>
            )}
          />
        </section>
      )}
      {lastGood && (
        <section aria-label="Since the last good run">
          <h3 className="t-small">
            Since the last good run
            <Tool onClick={() => show(lastGood)}>{moment(lastGood.started)}</Tool>
          </h3>
          {since && (
            <Differences lines={differences(since)} empty="The profile is still the same." />
          )}
          <Long
            items={between}
            row={(event) => (
              <li key={event.id}>
                <span className="t-small muted">{moment(event.started)}</span>
                {link(event, eventWords(event).title)}
              </li>
            )}
          />
        </section>
      )}
      {said.length > 0 && (
        <section aria-label="From the logs">
          <h3 className="t-small">From the logs</h3>
          <Long
            items={said}
            row={({ file, data }, i) => (
              <li key={i}>
                <span className="t-small muted" data-hint={file}>
                  {fileName(file)}
                </span>
                <span className="t-body" data-hint={data.sample}>
                  {data.text}
                  <i className="t-small muted">
                    {[data.source, data.count! > 1 && count(data.count!, 'time')]
                      .filter(Boolean)
                      .join(', ')}
                  </i>
                </span>
              </li>
            )}
          />
        </section>
      )}
      {!causes.length && !findings.length && !lastGood && !problem && (
        <p className="t-small muted">Nothing stands out.</p>
      )}
    </>
  )
}

/** The first ones, and the others when asked. */
export function Long<T>({ items, row }: { items: T[]; row: (item: T, i: number) => ReactNode }) {
  const [all, setAll] = useState(false)
  if (!items.length) return null
  return (
    <>
      <ul className="at-facts">{(all ? items : items.slice(0, FEW)).map(row)}</ul>
      {!all && items.length > FEW && (
        <Tool onClick={() => setAll(true)}>Show all {items.length.toLocaleString('en-US')}</Tool>
      )}
    </>
  )
}

const MOST_LINES = 300

/** What an event changed in a file with settings. Shows nothing where Atrium did not keep both. */
export function Changed({ desk, id, path }: { desk: Desk; id: number; path: string }) {
  const [change, setChange] = useState<TextChange>()
  useEffect(() => {
    let wanted = true
    setChange(undefined)
    desk.ask('textChange', { id, path }).then(
      (change) => wanted && setChange(change),
      () => undefined,
    )
    return () => {
      wanted = false
    }
  }, [desk, id, path])
  if (!change) return null
  const { settings, lines } = change
  if (settings.length)
    return (
      <ul className="at-facts set" aria-label="Changed settings">
        {settings.map(({ section, key, before, after }, i) => (
          <li key={i}>
            <span className="t-path" data-hint={section && `[${section}]`}>
              {key}
            </span>
            <span className="t-path">
              <span className="muted">{before ?? 'Not set'}</span> → {after ?? 'Not set'}
            </span>
          </li>
        ))}
      </ul>
    )
  return (
    <div className="lines t-path" role="group" aria-label="Changed lines">
      {lines.slice(0, MOST_LINES).map(({ after, text }, i) => (
        <p key={i} className={after === null ? 'muted' : ''}>
          {after === null ? '−' : '+'} {text}
        </p>
      ))}
      {lines.length > MOST_LINES && (
        <p className="muted">{count(lines.length - MOST_LINES, 'more line')}</p>
      )}
    </div>
  )
}

/** Ends the waiting for a program. It goes on by itself. */
export function Release({
  desk,
  id,
  name,
  className = 'at-tool t-small',
}: {
  desk: Desk
  id: number
  name: string
  className?: string
}) {
  return (
    <button
      className={className}
      {...hint(`Atrium no longer waits for ${name}, which goes on by itself`)}
      onClick={() => void desk.release(id)}
    >
      Stop waiting
    </button>
  )
}
