import { useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowUp,
  ArrowDown,
  ArrowRight,
  ChevronDown,
  FolderSearch,
  ListOrdered,
  Plus,
  RotateCcw,
  Split,
  Trash2,
  X,
} from 'lucide-react'
import type { Policy, Profile, Row, Variant } from '../types'
import type { Draft, PreviewApi, Report } from '../preview'
import { ConflictExplorer } from './ConflictExplorer'
import { withChoice } from './policy'
import { move } from './order'
import './priority.css'

type Props = {
  profile: Profile
  draft: Draft | null
  variants: Variant[]
  api: PreviewApi
  goToMods: () => void
  goToLibrary: () => void
  changeRows: (rows: Row[], notice: string) => void
  changePolicy: (policy: Policy, notice: string) => void
}

export const failure = (err: unknown) =>
  (err as { message?: string })?.message || 'Could not inspect this profile. Retry the preview.'

export function ConflictPanel(props: Props) {
  const { profile, draft, api, variants, changePolicy, goToMods, goToLibrary } = props
  const { rows, policy } = draft ?? profile
  const [report, setReport] = useState<Report>()
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(true)
  const [comparing, setComparing] = useState(false)
  const [retry, setRetry] = useState(0)
  const serial = useRef(0)
  const [editing, setEditing] = useState(false)
  const byId = new Map(variants.map((v) => [v.id, v]))
  const cycle = report?.cycle ?? []
  const comparison = !!report?.folder && !draft
  const target = { id: profile.id, revision: profile.revision }
  useEffect(() => {
    const ticket = ++serial.current
    setError('')
    setLoading(true)
    setComparing(false)
    void api
      .inspect({ target: { id: profile.id, revision: profile.revision }, draft })
      .then((next) => {
        if (ticket !== serial.current) return
        setReport(next)
        setError('')
        if (next.cycle.length) setEditing(true)
      })
      .catch((e) => {
        if (ticket === serial.current) {
          setError(failure(e))
          setReport(undefined)
        }
      })
      .finally(() => {
        if (ticket === serial.current) setLoading(false)
      })
    return () => {
      serial.current++
    }
  }, [api, profile, draft, retry])
  async function compare() {
    const ticket = ++serial.current
    setError('')
    setComparing(true)
    try {
      const next = await api.compare(target)
      if (next && ticket === serial.current) {
        setReport(next)
        setError('')
      }
    } catch (e) {
      if (ticket === serial.current) {
        setError(failure(e))
        setReport(undefined)
      }
    } finally {
      if (ticket === serial.current) setComparing(false)
    }
  }
  function override(key: string, id: string | null) {
    if (loading || comparing) return
    changePolicy(
      withChoice(policy, key, id),
      id === null ? 'Using file priority again' : 'File choice updated',
    )
  }
  if (!rows.length)
    return (
      <section className="empty">
        <Split />
        <h1>No mods to compare</h1>
        <p>Add mods to {profile.name} to see which files they share.</p>
        <button className="primary" onClick={goToLibrary}>
          <Plus />
          Add from library
        </button>
      </section>
    )
  const locked = loading || comparing
  return (
    <div className="conflict-panel">
      <div className="intro">
        <div>
          <h1>File conflicts</h1>
          <p>
            {profile.name} · {draft ? 'Unsaved draft' : 'Saved profile'}
          </p>
        </div>
        <div className="actions">
          <button onClick={goToMods}>
            <ListOrdered />
            Mod list
          </button>
          <button
            className="primary"
            onClick={() => void compare()}
            disabled={locked || !!draft || !!cycle.length}
          >
            <FolderSearch />
            {comparing ? 'Comparing…' : 'Compare folder'}
          </button>
        </div>
      </div>
      <div className="priority-bar">
        <button
          aria-expanded={editing}
          aria-controls="priority-editor"
          onClick={() => setEditing(!editing)}
        >
          <Split />
          Priority rules ({policy.rules.length})<ChevronDown />
        </button>
        <span>
          {draft
            ? 'Save changes before comparing a test folder.'
            : 'Compare a test Data folder without changing any files.'}
        </span>
      </div>
      {/* Reading an old list can fail while a new one is on its way. */}
      {error && !locked && (
        <div className="priority-warning" role="alert">
          {error}
          <button onClick={() => setRetry(retry + 1)}>Retry</button>
        </div>
      )}
      {!loading && cycle.length > 0 && (
        <div className="priority-warning" role="alert">
          <strong>Rule loop</strong>
          <span>{cycle.map((id) => byId.get(id)?.name).join(' → ')}</span>
          Remove a highlighted rule before saving.
        </div>
      )}
      <div id="priority-editor" hidden={!editing}>
        {editing && (
          <PriorityEditor
            {...props}
            rows={rows}
            policy={policy}
            report={report}
            locked={locked}
            override={override}
          />
        )}
      </div>
      {comparison && (
        <div className="comparison-path">
          <span>
            <strong>Read-only comparison</strong> · {report.folder}
          </span>
          <button disabled={locked} onClick={() => setRetry(retry + 1)}>
            <X />
            Close comparison
          </button>
        </div>
      )}
      {locked && (
        <p role="status">{comparing ? 'Checking file contents…' : 'Resolving file priority…'}</p>
      )}
      {report?.analysis && (
        <div aria-busy={locked}>
          <ConflictExplorer
            summary={report.analysis}
            api={api}
            onError={(e) => setError(failure(e))}
            manualOrder={policy.rules.length ? rows : undefined}
            variants={variants}
            onOverride={override}
            comparing={comparison}
          />
        </div>
      )}
    </div>
  )
}

function PriorityEditor({
  rows,
  policy,
  variants,
  changePolicy,
  changeRows,
  report,
  locked,
  override,
}: Props & {
  rows: Row[]
  policy: Policy
  report?: Report
  locked: boolean
  override: (key: string, id: string | null) => void
}) {
  const byId = new Map(variants.map((v) => [v.id, v]))
  const mods = rows.map((row) => byId.get(row.variantId)!)
  const families = new Map(mods.map((mod, i) => [mod.modId, { mod, enabled: rows[i].enabled }]))
  const [first, setFirst] = useState('')
  const [last, setLast] = useState('')
  const before = families.has(first) ? first : mods[0]?.modId
  const after =
    last !== before && families.has(last) ? last : mods.find((v) => v.modId !== before)?.modId
  const duplicate = policy.rules.some((r) => r.before === before && r.after === after)
  const loop = report?.cycle.map((id) => byId.get(id)?.modId) ?? []
  const position = new Map(rows.map((r, i) => [r.variantId, i]))
  const choices = Object.entries(policy.overrides)
  const counts = useMemo(() => new Map(Object.entries(report?.analysis?.counts ?? {})), [report])
  return (
    <section className="priority-box">
      <div className="priority-intro">
        <b>Load rules</b>
        <small>
          Later mods win shared files. Rules follow version changes and pause while either mod is
          disabled. Individual file choices take precedence.
        </small>
      </div>
      {mods.length > 1 ? (
        <form
          className="priority-entry"
          onSubmit={(e) => {
            e.preventDefault()
            if (!after || duplicate || locked) return
            changePolicy(
              { ...policy, rules: [...policy.rules, { before, after }] },
              'Priority rule added',
            )
          }}
        >
          <select
            aria-label="Earlier mod"
            value={before}
            onChange={(e) => setFirst(e.target.value)}
          >
            {mods.map((m) => (
              <option key={m.id} value={m.modId}>
                {m.name}
              </option>
            ))}
          </select>
          <span>loads before</span>
          <select aria-label="Later mod" value={after} onChange={(e) => setLast(e.target.value)}>
            {mods
              .filter((m) => m.modId !== before)
              .map((m) => (
                <option key={m.id} value={m.modId}>
                  {m.name}
                </option>
              ))}
          </select>
          <button disabled={locked || duplicate}>
            <Plus />
            {duplicate ? 'Rule added' : 'Add rule'}
          </button>
        </form>
      ) : (
        <p>Add another mod to create a priority rule.</p>
      )}
      {policy.rules.map((rule, i) => {
        const from = families.get(rule.before)!
        const to = families.get(rule.after)!
        const problem = loop.some((id, n) => id === rule.before && loop[n + 1] === rule.after)
        const label = from.mod.name + ' before ' + to.mod.name
        return (
          <div
            key={rule.before + ':' + rule.after}
            className={'priority-row' + (problem ? ' loop' : '')}
          >
            <span>
              {from.mod.name} <ArrowRight aria-label="before" /> {to.mod.name}
            </span>
            {problem && <strong>Loop</strong>}
            {(!from.enabled || !to.enabled) && <small>Paused</small>}
            <button
              className="icon"
              disabled={locked}
              aria-label={'Remove rule ' + label}
              onClick={() =>
                changePolicy(
                  { ...policy, rules: policy.rules.filter((_, n) => n !== i) },
                  'Priority rule removed',
                )
              }
            >
              <Trash2 />
            </button>
          </div>
        )
      })}
      {choices.length > 0 && (
        <details>
          <summary>Individual file choices ({choices.length})</summary>
          <div className="priority-scroll">
            {choices.map(([key, id]) => (
              <div className="priority-row" key={key}>
                <span>
                  {key} · {byId.get(id)?.name}
                </span>
                <button
                  disabled={locked}
                  aria-label={'Clear choice for ' + key}
                  onClick={() => override(key, null)}
                >
                  <RotateCcw />
                  Reset
                </button>
              </div>
            ))}
          </div>
        </details>
      )}
      {!!report?.order.length && (
        <details open>
          <summary>Effective order · lowest to highest priority</summary>
          <small>Arrows change manual order. Counts exclude identical files.</small>
          <div className="priority-scroll">
            {report.order.map((row, i) => {
              const v = byId.get(row.variantId)!
              const at = position.get(row.variantId)!
              const stats = counts.get(row.variantId)
              const moveBy = (delta: number) =>
                changeRows(
                  move(rows, at, at + delta),
                  v.name + ' moved to manual position ' + (at + delta + 1),
                )
              return (
                <div key={v.id} className="priority-row">
                  <b>{i + 1}</b>
                  <span>
                    {v.name} · {v.version}
                  </span>
                  {stats && (
                    <small className="priority-stats" aria-label={'Conflicts for ' + v.name}>
                      <span>{stats.wins} won</span> · <span>{stats.losses} lost</span>
                    </small>
                  )}
                  <small>
                    {!row.enabled ? 'Disabled' : at !== i ? 'Rule adjusted' : 'Manual'} · #{at + 1}
                  </small>
                  <button
                    className="icon"
                    disabled={locked || at === 0}
                    aria-label={'Lower manual priority of ' + v.name}
                    onClick={() => moveBy(-1)}
                  >
                    <ArrowUp />
                  </button>
                  <button
                    className="icon"
                    disabled={locked || at === rows.length - 1}
                    aria-label={'Raise manual priority of ' + v.name}
                    onClick={() => moveBy(1)}
                  >
                    <ArrowDown />
                  </button>
                </div>
              )
            })}
          </div>
        </details>
      )}
    </section>
  )
}
