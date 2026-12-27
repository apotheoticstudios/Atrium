import { useMemo, useEffect, useRef, useState, type ReactNode } from 'react'
import {
  ArrowRightLeft,
  Equal,
  Minus,
  Plus,
  Search,
  Undo2,
  FolderOpen,
  FolderSync,
  TriangleAlert,
} from 'lucide-react'
import type { Change, DeploymentPlan, DeploymentProps, Issue, ProfileRef } from '../deployment'
import type { Progress } from '../types'
import { failure } from './ConflictPanel'
import { Modal } from './Library'
import './priority.css'
import './ConflictExplorer.css'
import './Deployment.css'

type Kind = DeploymentPlan['kind']
type Operation = Change['operation']
type Counts = Record<Operation, number>
const operations = {
  add: { label: 'Add', icon: Plus },
  replace: { label: 'Replace', icon: ArrowRightLeft },
  remove: { label: 'Remove', icon: Minus },
  restore: { label: 'Restore', icon: Undo2 },
  unchanged: { label: 'Unchanged', icon: Equal },
}
const names = Object.keys(operations) as Operation[]

const fold = (s: string) => s.toLowerCase().replaceAll('\\', '/')
function countChanges(changes: Change[]) {
  const counts: Counts = { add: 0, replace: 0, remove: 0, restore: 0, unchanged: 0 }
  for (const { operation } of changes) counts[operation]++
  return counts
}

// Keeps the page light when a plan or list holds thousands of files.
function Paged<T>({
  items,
  size,
  label,
  children,
}: {
  items: T[]
  size: number
  label: string
  children: (rows: T[]) => ReactNode
}) {
  const [page, setPage] = useState(0)
  const last = Math.max(0, Math.ceil(items.length / size) - 1)
  const at = Math.min(page, last)
  const end = Math.min((at + 1) * size, items.length)
  // aria-disabled keeps focus on the button when it reaches the first or last page.
  const turn = (to: number, text: string) => (
    <button
      aria-label={text + ' ' + label}
      aria-disabled={to < 0 || to > last}
      onClick={() => setPage(Math.max(0, Math.min(to, last)))}
    >
      {text}
    </button>
  )
  return (
    <>
      {children(items.slice(at * size, end))}
      {last > 0 && (
        <div className="dp-pages">
          {turn(at - 1, 'Previous')}
          <span role="status">
            {(at * size + 1).toLocaleString()}–{end.toLocaleString()} of{' '}
            {items.length.toLocaleString()}
          </span>
          {turn(at + 1, 'Next')}
        </div>
      )}
    </>
  )
}

// Shown until the backend reports a stage of its own.
const progress = {
  refresh: 'Reloading deployment status…',
  choose: 'Waiting for you to choose a folder…',
  preview: 'Checking files…',
  resolve: 'Saving your choice…',
  apply: 'Applying changes. Keep Atrium open…',
  recover: 'Recovering files. Keep Atrium open…',
  forget: 'Clearing the old deployment…',
}
const same = (a: ProfileRef | null, b: ProfileRef | null) =>
  a?.id === b?.id && a?.revision === b?.revision
const version = (p: ProfileRef) => `${p.name} · revision ${p.revision}`
const count = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? '' : 's'}`
const isCancelled = (err: unknown) => (err as { code?: string })?.code === 'CANCELLED'
// Takes keyboard and screen reader users to the result of what they just did.
const focus = (el: HTMLElement | null) => el?.focus()

function title({ kind, current, next }: DeploymentPlan) {
  if (kind === 'purge') return current ? 'Purge ' + current.name : 'Purge'
  if (!current) return 'Deploy ' + next!.name
  return (current.id === next!.id ? 'Update ' : 'Switch to ') + next!.name
}

export function Deployment({
  api,
  state,
  selected,
  dirty,
  onState,
  onBusy,
  reload,
}: DeploymentProps) {
  const [task, setTask] = useState<keyof typeof progress>()
  const [step, setStep] = useState<Progress>()
  const [cancelling, setCancelling] = useState(false)
  const [plan, setPlan] = useState<DeploymentPlan>()
  const [error, setError] = useState<{ text: string; stale: boolean; kind?: Kind }>()
  const [done, setDone] = useState('')
  const [asking, setAsking] = useState(false)
  // One issue, or all that offer the same action.
  const [choice, setChoice] = useState<Issue[]>()
  const [unknown, setUnknown] = useState(false)
  const pending = useRef(false)
  const origin = useRef<HTMLElement>(null)
  const { folder, missing, deployed, managed, released, recovery } = state
  const busy = !!task
  // Never offer to apply a preview of anything but the saved profile that is selected now.
  const review =
    plan &&
    !missing &&
    !recovery &&
    !unknown &&
    plan.folder === folder &&
    same(plan.current, deployed) &&
    (plan.kind === 'purge' || (!dirty && same(plan.next, selected)))
      ? plan
      : undefined
  useEffect(() => {
    if (plan && !review) {
      setPlan(undefined)
      setAsking(false)
      setChoice(undefined)
    }
  }, [plan, review])
  const hint = unknown
    ? 'Reload deployment status before continuing.'
    : missing
      ? 'Atrium cannot find the test folder it was using.'
      : recovery
        ? 'Recover the last deployment before you make changes.'
        : !folder
          ? 'Choose a test folder to start.'
          : !selected
            ? 'Create or select a profile first.'
            : dirty
              ? 'Save or discard your changes first. Only saved profiles are deployed.'
              : ''
  const ready = {
    deploy: !busy && !hint,
    purge: !busy && !unknown && !missing && !recovery && !!deployed,
  }

  useEffect(() => {
    const subscription = api.progress((next) => {
      // One that arrives late belongs to a task that has ended.
      if (!pending.current) return
      setStep(next)
      if (!next.cancellable) setCancelling(false)
    })
    return () => {
      void subscription.then((unlisten) => unlisten())
    }
  }, [api])
  // A disabled button loses focus. Give it back unless a result took it.
  useEffect(() => {
    if (!busy && document.activeElement === document.body) origin.current?.focus()
  }, [busy])

  function begin(next: keyof typeof progress) {
    setTask(next)
    setStep(undefined)
    setCancelling(false)
  }
  async function run(next: keyof typeof progress, work: () => Promise<void>, kind?: Kind) {
    if (pending.current) return
    pending.current = true
    origin.current = document.activeElement as HTMLElement
    begin(next)
    onBusy(true)
    setAsking(false)
    setChoice(undefined)
    setError(undefined)
    setDone('')
    try {
      await work()
    } catch (err) {
      setPlan(undefined)
      const code = (err as { code?: string })?.code
      let text = failure(err)
      try {
        const now = await api.status()
        onState(now)
        if (isCancelled(err)) return setDone(text)
        if (next === 'recover' && now.recovery) text = 'Recovery is not finished. ' + text
        // When the rollback failed too, files may have changed. Do not claim otherwise.
        if (
          next === 'apply' &&
          !now.recovery &&
          (code === 'STALE_PLAN' || code === 'STALE_PROFILE' || code === 'BLOCKED')
        )
          text = 'Nothing was applied. ' + text
      } catch {
        setUnknown(true)
        text += ' Atrium could not check the folder afterwards. Reload before you continue.'
      }
      setError({ text, stale: code === 'STALE_PROFILE', kind })
    } finally {
      pending.current = false
      setTask(undefined)
      onBusy(false)
    }
  }
  async function load(kind: Kind) {
    // A null target means purge, so a deploy without a profile must fail here instead.
    const target = kind === 'purge' ? null : { id: selected!.id, revision: selected!.revision }
    setPlan(undefined)
    const preview = await api.preview(target)
    const latest = await api.status()
    onState(latest)
    setPlan(preview)
  }
  const preview = (kind: Kind) => void run('preview', () => load(kind), kind)
  const refresh = () =>
    void run('refresh', async () => {
      const latest = await api.status()
      onState(latest)
      setUnknown(false)
      setDone('Deployment status reloaded.')
    })
  const choose = () =>
    void run('choose', async () => {
      const next = await api.choose()
      if (!next) return
      setPlan(undefined)
      onState(next)
    })
  const resolve = (issues: Issue[]) =>
    void run(
      'resolve',
      async () => {
        const [{ path, action }] = issues
        onState(await api.resolve(plan!.id, issues.length > 1 ? null : path, action!))
        begin('preview')
        await load(plan!.kind).catch((err) => {
          if (!isCancelled(err)) throw err
          throw { ...err, message: 'Your choice is saved. Preview again to continue.' }
        })
      },
      plan!.kind,
    )
  const cancel = () => {
    setCancelling(true)
    api.cancel().catch(() => setCancelling(false))
  }
  const apply = () =>
    void run(
      'apply',
      async () => {
        const next = await api.apply(plan!.id)
        onState(next)
        setPlan(undefined)
        if (next.recovery) throw new Error('Check the interrupted operation before continuing.')
        setDone(
          plan!.next
            ? plan!.next.name + ' is deployed.'
            : 'Purge finished. The folder has its original files back' +
                (next.released.length ? ', apart from the edits you kept.' : '.'),
        )
      },
      plan!.kind,
    )
  const recover = () =>
    void run('recover', async () => {
      const latest = await api.recover(recovery!.id)
      onState(latest)
      if (latest.recovery) throw new Error('The deployment still needs review.')
      setDone('Recovery finished. The folder is back to how it was before that deployment.')
    })
  const forget = () =>
    void run('forget', async () => {
      onState(await api.forget())
      setDone('Atrium stopped using that folder. Choose another one to deploy again.')
    })

  const changes = review?.changes ?? []
  const counts = useMemo(() => countChanges(changes), [changes])
  const totals = names
    .filter((name) => counts[name])
    .map((name) => operations[name].label + ' ' + counts[name].toLocaleString())
    .join(' · ')
  const writes = changes.length - counts.unchanged
  const many = !!choice && choice.length > 1
  const keep = choice?.[0].action === 'keep'
  const applyLabel = writes ? 'Apply ' + count(writes, 'change') : 'Apply'
  // Without file changes there can still be a new profile or a file to take over.
  const settled =
    !!review &&
    !review.blockers.length &&
    !writes &&
    same(review.current, review.next) &&
    changes.length === managed

  return (
    <div className="dp" aria-busy={busy}>
      <div className="intro">
        <div>
          <h1>Deployment</h1>
          <p>
            {hint || 'Copy a saved profile into a test folder. Purge puts the original files back.'}
          </p>
        </div>
        <div className="actions">
          <button disabled={!ready.purge} onClick={() => preview('purge')}>
            Preview purge
          </button>
          <button
            className={review ? undefined : 'primary'}
            disabled={!ready.deploy}
            onClick={() => preview('deploy')}
          >
            <FolderSync />
            {!deployed
              ? 'Preview deploy'
              : deployed.id === selected?.id
                ? 'Preview update'
                : 'Preview switch'}
          </button>
        </div>
      </div>
      {error && (
        <div className="priority-warning" role="alert" tabIndex={-1} ref={focus}>
          {error.text}
          {unknown ? (
            <button onClick={refresh} disabled={busy}>
              Reload status
            </button>
          ) : error.stale && reload ? (
            <button
              onClick={() => {
                setError(undefined)
                reload()
              }}
            >
              Reload
            </button>
          ) : (
            error.kind &&
            !missing &&
            !recovery && (
              <button disabled={!ready[error.kind]} onClick={() => preview(error.kind!)}>
                Preview again
              </button>
            )
          )}
        </div>
      )}
      {missing && (
        <section className="cx-blockers" aria-labelledby="dp-missing">
          <h2 id="dp-missing">
            <TriangleAlert /> The test folder is missing
          </h2>
          <p>
            It was moved, deleted or replaced. Put it back and reload the status to carry on. If it
            is gone for good, stop using it and choose another folder.
          </p>
          <div className="actions">
            <button disabled={busy} onClick={refresh}>
              Reload status
            </button>
            <button disabled={busy || unknown} onClick={() => setAsking(true)}>
              Stop using this folder…
            </button>
          </div>
        </section>
      )}
      {recovery && !missing && (
        <section className="cx-blockers" aria-labelledby="dp-recovery">
          <h2 id="dp-recovery">
            <TriangleAlert /> The last deployment stopped partway
          </h2>
          <p>
            Recovery restores files it can verify. If a file changed outside Atrium, save a copy of
            your edit elsewhere before restoring its expected contents and retrying.
          </p>
          <b>
            {recovery.review ? 'Recovery could not restore ' : 'The deployment was changing '}
            {count(recovery.paths.length, 'file')}:
          </b>
          <Paged
            items={recovery.paths}
            size={50}
            label={recovery.review ? 'files that need attention' : 'affected files'}
          >
            {(paths) => (
              <ul>
                {paths.map((path) => (
                  <li key={path}>
                    <code>{path}</code>
                  </li>
                ))}
              </ul>
            )}
          </Paged>
          <button className="primary" disabled={busy || unknown} onClick={() => setAsking(true)}>
            Recover…
          </button>
        </section>
      )}
      <div className={task && 'setting dp-task'}>
        <p role="status" id="dp-stage">
          {task &&
            (step ? step.stage + (step.cancellable ? '…' : '. Keep Atrium open…') : progress[task])}
        </p>
        {task && step && (
          <>
            {step.total > 0 && (
              <span className="dp-dim">
                {step.done.toLocaleString()} of {count(step.total, 'file')}
              </span>
            )}
            {step.cancellable && (
              <button disabled={cancelling} onClick={cancel}>
                {cancelling ? 'Cancelling…' : 'Cancel'}
              </button>
            )}
            <progress
              aria-labelledby="dp-stage"
              max={step.total || 1}
              value={step.total ? step.done : undefined}
            />
          </>
        )}
      </div>
      {done && (
        <p className="dp-done" tabIndex={-1} ref={focus}>
          {done}
        </p>
      )}
      <dl className="setting dp-facts">
        <div>
          <dt className="label">Test folder</dt>
          <dd>
            {folder ?? 'Not chosen'}
            <button
              className={folder ? undefined : 'primary'}
              disabled={busy || unknown || missing || !!deployed || !!recovery}
              onClick={choose}
            >
              <FolderOpen />
              {folder ? 'Change folder' : 'Choose folder'}
            </button>
            <small>
              {missing
                ? 'Put this folder back or stop using it first.'
                : deployed
                  ? 'Purge before you change folders.'
                  : 'Use a folder you can throw away. Do not choose your Skyrim folder.'}
            </small>
          </dd>
        </div>
        <div>
          <dt className="label">Selected profile</dt>
          <dd>
            {selected ? version(selected) : 'None'}
            {dirty && <small>Has unsaved changes</small>}
          </dd>
        </div>
        <div>
          <dt className="label">Deployed now</dt>
          <dd>
            {deployed ? version(deployed) : 'Nothing deployed'}
            {deployed && <small>{count(managed, 'file')} managed by Atrium</small>}
          </dd>
        </div>
      </dl>
      {released.length > 0 && (
        <details>
          <summary>{count(released.length, 'edit')} you kept</summary>
          <p>
            Atrium leaves these files alone. To manage one again, preview a profile that uses it.
          </p>
          <Paged items={released} size={50} label="kept files">
            {(paths) => (
              <ul>
                {paths.map((path) => (
                  <li key={path}>
                    <code>{path}</code>
                  </li>
                ))}
              </ul>
            )}
          </Paged>
        </details>
      )}
      {review && (
        <section key={review.id} aria-labelledby="dp-review">
          <div className="intro">
            <div>
              <h2 id="dp-review" tabIndex={-1} ref={focus}>
                Preview: {title(review)}
              </h2>
              <p>
                {settled
                  ? review.next
                    ? 'The folder already matches this profile.'
                    : 'Nothing to purge.'
                  : (task === 'apply' ? '' : 'Nothing has changed yet. ') +
                    (totals || 'No files need to change.')}
              </p>
            </div>
            <div className="actions">
              <button disabled={busy} onClick={() => setPlan(undefined)}>
                Close preview
              </button>
              {!settled && (
                <button
                  className="primary"
                  disabled={busy || !!review.blockers.length}
                  onClick={() => setAsking(true)}
                >
                  {task === 'apply' ? 'Applying…' : applyLabel + '…'}
                </button>
              )}
            </div>
          </div>
          {review.blockers.length > 0 && (
            <Blockers issues={review.blockers} busy={busy} resolve={setChoice} />
          )}
          {changes.length > 0 && <Changes changes={changes} counts={counts} />}
        </section>
      )}
      {choice && review && (
        <Modal close={() => setChoice(undefined)}>
          <h2 id="library-title">
            {keep ? 'Stop managing ' : 'Manage '}
            {many ? `these ${choice.length.toLocaleString()} paths` : 'this path'}
            {keep ? '?' : ' again?'}
          </h2>
          {!many && <code>{choice[0].path}</code>}
          <p>
            {many
              ? keep
                ? 'Purge will leave these paths alone. Atrium keeps any existing backups.'
                : 'The current files become the new originals. Purge will restore them after you deploy. Where a file is missing, Purge will remove the next copy you deploy.'
              : keep
                ? 'Purge will leave this path alone. Atrium keeps any existing backup.'
                : choice[0].actual
                  ? 'The current file becomes the new original. Purge will restore it after you deploy.'
                  : 'This file is missing. Purge will remove the next copy you deploy.'}
          </p>
          <p>This choice only updates the preview and file ownership.</p>
          <div className="actions">
            <button onClick={() => setChoice(undefined)}>Cancel</button>
            <button className="primary" onClick={() => resolve(choice)}>
              {many ? (keep ? 'Keep all' : 'Manage all') : keep ? 'Keep change' : 'Manage path'}
            </button>
          </div>
        </Modal>
      )}
      {asking && missing && (
        <Modal close={() => setAsking(false)}>
          <h2 id="library-title">Stop using this folder?</h2>
          <code>{folder}</code>
          <p>
            Atrium forgets what it deployed there and changes no files. If the folder comes back,
            purge cannot put its original files back. Their backups stay in the Atrium library.
          </p>
          <div className="actions">
            <button onClick={() => setAsking(false)}>Cancel</button>
            <button className="primary" onClick={forget}>
              Stop using folder
            </button>
          </div>
        </Modal>
      )}
      {asking && !missing && (recovery || review) && (
        <Modal close={() => setAsking(false)}>
          <h2 id="library-title">{recovery ? 'Recover this deployment?' : title(review!) + '?'}</h2>
          <p>
            {recovery
              ? 'Atrium will undo the interrupted changes in this folder:'
              : 'Atrium will change files in this folder. It backs up each file first.'}
          </p>
          <code>{folder}</code>
          {!recovery && <p>{totals}</p>}
          <div className="actions">
            <button onClick={() => setAsking(false)}>Cancel</button>
            <button className="primary" onClick={recovery ? recover : apply}>
              {recovery ? 'Recover' : applyLabel}
            </button>
          </div>
        </Modal>
      )}
    </div>
  )
}

function Blockers({
  issues,
  busy,
  resolve,
}: {
  issues: Issue[]
  busy: boolean
  resolve: (issues: Issue[]) => void
}) {
  const all = (['keep', 'reclaim'] as const)
    .map((action) => issues.filter((issue) => issue.action === action))
    .filter((group) => group.length > 1)
  return (
    <section className="cx-blockers" aria-labelledby="dp-blockers">
      <h2 id="dp-blockers">
        <TriangleAlert /> {count(issues.length, 'problem')} to resolve first
      </h2>
      <p>
        {issues.some((issue) => issue.action === 'keep')
          ? 'Keep an edit and Atrium leaves that file as it is and stops managing it. Or put the file back yourself, then preview again.'
          : 'Resolve these, then preview again.'}
      </p>
      {all.length > 0 && (
        <div className="actions">
          {all.map((group) => (
            <button key={group[0].action} disabled={busy} onClick={() => resolve(group)}>
              {group[0].action === 'keep'
                ? `Keep all ${count(group.length, 'edit')}…`
                : `Manage all ${group.length.toLocaleString()} again…`}
            </button>
          ))}
        </div>
      )}
      <Paged items={issues} size={20} label="blockers">
        {(shown) => (
          <ul>
            {shown.map((issue, i) => {
              const label =
                issue.action === 'reclaim'
                  ? 'Manage again'
                  : issue.actual
                    ? 'Keep my edit'
                    : 'Keep it deleted'
              return (
                <li key={i}>
                  <div>
                    <b>{issue.message}</b>
                    <code>{issue.path}</code>
                    {issue.expected && <small>Expected {issue.expected}</small>}
                    {issue.actual && <small>Found {issue.actual}</small>}
                  </div>
                  {issue.action && (
                    <button
                      disabled={busy}
                      aria-label={label + ': ' + issue.path}
                      onClick={() => resolve([issue])}
                    >
                      {label}
                    </button>
                  )}
                </li>
              )
            })}
          </ul>
        )}
      </Paged>
    </section>
  )
}

function Changes({ changes, counts }: { changes: Change[]; counts: Counts }) {
  const [filter, setFilter] = useState<'changes' | Operation>(
    counts.unchanged === changes.length ? 'unchanged' : 'changes',
  )
  const [query, setQuery] = useState('')
  const [full, setFull] = useState(false)
  const text = fold(query.trim())
  const visible = useMemo(
    () =>
      changes.filter(
        (c) =>
          (filter === 'changes' ? c.operation !== 'unchanged' : c.operation === filter) &&
          fold(c.path + '\n' + (c.source ?? '')).includes(text),
      ),
    [changes, filter, text],
  )
  const hash = (value: string | null) =>
    value === null ? 'No file' : <code>{full ? value : value.slice(0, 12)}</code>
  return (
    <>
      <div className="toolbar">
        <label className="search">
          <Search />
          <input
            type="search"
            value={query}
            placeholder="Search paths and sources…"
            aria-label="Search files in this preview"
            onChange={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <span className="dp-dim" role="status">
          {count(visible.length, 'file')} shown
        </span>
        <label className="dp-full">
          <input type="checkbox" checked={full} onChange={() => setFull(!full)} />
          Full hashes
        </label>
      </div>
      <div className="dp-filters" role="group" aria-label="Filter by change">
        {(['changes', ...names] as const).map((name) => (
          <button key={name} aria-pressed={name === filter} onClick={() => setFilter(name)}>
            {name === 'changes' ? 'All changes' : operations[name].label}{' '}
            <span>
              {(name === 'changes'
                ? changes.length - counts.unchanged
                : counts[name]
              ).toLocaleString()}
            </span>
          </button>
        ))}
      </div>
      {visible.length ? (
        <Paged key={filter + '\n' + text} items={visible} size={100} label="files">
          {(rows) => (
            <div className="table-frame">
              <table aria-label="Files in this preview">
                <thead>
                  <tr>
                    <th className="dp-change">Change</th>
                    <th>File</th>
                    <th className="dp-hash">SHA-256 before</th>
                    <th className="dp-hash">SHA-256 after</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map(({ path, operation, before, after, source }) => {
                    const { label, icon: Icon } = operations[operation]
                    return (
                      <tr key={path}>
                        <td>
                          <span className={'dp-op ' + operation}>
                            <Icon /> {label}
                          </span>
                        </td>
                        <td className="dp-file">
                          {path}
                          {source && <small>{source}</small>}
                        </td>
                        <td>{hash(before)}</td>
                        <td>{hash(after)}</td>
                      </tr>
                    )
                  })}
                </tbody>
              </table>
            </div>
          )}
        </Paged>
      ) : (
        <p className="dp-none">
          {text
            ? `No file here matches “${query.trim()}”.`
            : filter === 'changes'
              ? 'No files need to change.'
              : 'This preview has no files with this change.'}
        </p>
      )}
    </>
  )
}
