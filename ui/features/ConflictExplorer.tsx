import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject,
} from 'react'
import { flushSync } from 'react-dom'
import {
  ArrowRightLeft,
  Ban,
  Check,
  Equal,
  File,
  Files,
  Layers2,
  Pin,
  Plus,
  Search,
  TriangleAlert,
  Undo2,
} from 'lucide-react'
import type {
  Blocker,
  ExplorerProps,
  FilePage,
  FileQuery,
  Filter,
  PreviewFile,
  Summary,
} from '../preview'
import type { Variant } from '../types'
import { bytes } from './format'
import './ConflictExplorer.css'

// Rows share one fixed height so only those near the viewport are rendered. Matches .cx-row.
const ROW = 52
const OVERSCAN = 10
const RENDERED = 36
// Load more files once the rendered rows are this close to the end of the loaded ones.
const SPARE = 40

type Names = Map<string, Variant>
type Entry = {
  file: PreviewFile
  kind: 'conflict' | 'identical' | 'single'
  name: string
  folder: string
  winner: string
  status: string
}
type Option = { id: Filter; label: string; icon?: typeof File; none: string }
type View = { query: string; source: Option; result: Option }
type Picked = { key: string } | { index: number }
/** What the backend answered, and to which question. */
type Loaded = FilePage & { summary: Summary; view: View; picked?: Picked }

const kinds = { conflict: Layers2, identical: Equal, single: File }
const operations = {
  add: {
    label: 'Add',
    icon: Plus,
    detail: 'The comparison folder has no file at this path, so it would be added.',
  },
  replace: {
    label: 'Replace',
    icon: ArrowRightLeft,
    detail: 'The comparison folder has different content at this path, so it would be replaced.',
  },
  unchanged: {
    label: 'Unchanged',
    icon: Equal,
    detail: 'The comparison folder already has this content, so nothing would change.',
  },
  blocked: {
    label: 'Blocked',
    icon: Ban,
    detail: 'This file cannot change until its blocker is resolved.',
  },
}
const planned = (id: keyof typeof operations): Option => ({
  id,
  label: operations[id].label,
  icon: operations[id].icon,
  none: 'The comparison found no files with this result.',
})
const sources: Option[] = [
  { id: 'all', label: 'All files', none: '' },
  {
    id: 'conflict',
    label: 'Conflicts',
    icon: kinds.conflict,
    none: 'No two mods supply different content for the same file.',
  },
  {
    id: 'identical',
    label: 'Identical',
    icon: kinds.identical,
    none: 'No mods share a file with identical content.',
  },
  {
    id: 'single',
    label: 'Single source',
    icon: kinds.single,
    none: 'Every file comes from more than one mod.',
  },
  {
    id: 'chosen',
    label: 'Your choices',
    icon: Pin,
    none: 'Every file follows the mod order. Select a conflict to choose its winner yourself.',
  },
]
const results: Option[] = [
  { id: 'all', label: 'Any result', none: '' },
  {
    id: 'changes',
    label: 'Changes',
    none: 'The comparison found no files to add or replace.',
  },
  planned('add'),
  planned('replace'),
  planned('unchanged'),
  planned('blocked'),
]
const everything: View = { query: '', source: sources[0], result: results[0] }
const viewKey = ({ query, source, result }: View) => [query, source.id, result.id].join('\n')

const fold = (s: string) => s.toLowerCase().replaceAll('\\', '/')
const title = (names: Names, id: string) => {
  const variant = names.get(id)
  return variant ? variant.name + ' ' + variant.version : 'Unknown mod ' + id.slice(0, 12)
}
// A blocker can name a file or one of the folders above it.
const covers = (blocker: Blocker, file: PreviewFile) =>
  (fold(file.path) + '/').startsWith(fold(blocker.path) + '/')

function describe(file: PreviewFile, names: Names): Entry {
  const { path, providers, winnerId } = file
  const chosen = file.reason === 'override'
  const others = providers.filter((p) => p.variantId !== winnerId)
  const rivals = others.length === 1 ? title(names, others[0].variantId) : others.length + ' mods'
  const cut = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  const entry = {
    file,
    name: path.slice(cut + 1),
    folder: path.slice(0, Math.max(cut, 0)),
    winner: title(names, winnerId),
  }
  if (providers.length < 2)
    return { ...entry, kind: 'single', status: chosen ? 'Your choice' : 'Only source' }
  if (providers.every((p) => p.digest === providers[0].digest))
    return {
      ...entry,
      kind: 'identical',
      status: chosen ? 'Your choice, identical copies' : `Identical in ${providers.length} mods`,
    }
  return {
    ...entry,
    kind: 'conflict',
    status: (chosen ? 'Your choice over ' : 'Wins over ') + rivals,
  }
}

function explain({ file, kind }: Entry, names: Names) {
  const { providers, reason, winnerId } = file
  const others = providers.filter((p) => p.variantId !== winnerId)
  const last = providers.at(-1)?.variantId
  const why =
    reason === 'override'
      ? 'You chose it for this file. ' +
        (last === undefined || last === winnerId
          ? 'The mod order gives the same result.'
          : `The mod order would use ${title(names, last)}.`)
      : providers.length < 2
        ? 'No other enabled mod provides this file.'
        : `It comes after ${others.length === 1 ? title(names, others[0].variantId) : `the other ${others.length} mods`} in the mod order, and later mods win.`
  return kind === 'identical'
    ? `${why} ${providers.length === 2 ? 'Both' : 'All ' + providers.length} copies are identical, so the content is the same either way.`
    : why
}

function Operation({ value }: { value: PreviewFile['operation'] }) {
  if (!value) return <span className="cx-operation">Not compared</span>
  const { label, icon: Icon } = operations[value]
  return (
    <span className={'cx-operation ' + value}>
      <Icon /> {label}
    </span>
  )
}

function Filters({
  label,
  options,
  totals,
  active,
  choose,
}: {
  label: string
  options: Option[]
  totals: Summary['totals']
  active: Option
  choose: (option: Option) => void
}) {
  return (
    <div className="cx-filters" role="group" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.id}
          className={totals[option.id] ? '' : 'none'}
          aria-pressed={option === active}
          onClick={() => choose(option)}
        >
          {option.icon && <option.icon />}
          {option.label} <span>{totals[option.id].toLocaleString()}</span>
        </button>
      ))}
    </div>
  )
}

function Blockers({ blockers, show }: { blockers: Blocker[]; show: (key: string) => void }) {
  const [limit, setLimit] = useState(5)
  return (
    <section className="cx-blockers" aria-labelledby="cx-blockers">
      <h2 id="cx-blockers">
        <TriangleAlert /> {blockers.length.toLocaleString()}{' '}
        {blockers.length === 1 ? 'blocker' : 'blockers'}
      </h2>
      <p>Resolve these before any files can change.</p>
      <ul>
        {blockers.slice(0, limit).map(({ code, path, message, file }, i) => (
          <li key={i}>
            <div>
              <b>{message}</b>
              {path && <code>{path}</code>}
              <small>{code}</small>
            </div>
            {file !== null && (
              <button aria-label={'Show file ' + path} onClick={() => show(file)}>
                Show file
              </button>
            )}
          </li>
        ))}
      </ul>
      {blockers.length > limit && (
        <button onClick={() => setLimit(limit + 50)}>
          Show more ({(blockers.length - limit).toLocaleString()} left)
        </button>
      )}
    </section>
  )
}

function FileList({
  page,
  start,
  setFirst,
  index,
  picked,
  pick,
  names,
  comparing,
}: {
  page: FilePage
  /** The first row to render. */
  start: number
  setFirst: (row: number) => void
  /** Undefined until the backend has said where the picked file is, and -1 if it is not here. */
  index: number | undefined
  picked: Picked | undefined
  pick: (next: Picked) => void
  names: Names
  comparing: boolean
}) {
  const { total, offset, files } = page
  const id = useId()
  const list = useRef<HTMLDivElement>(null)
  const followed = useRef<Picked | undefined | null>(null)
  // Follow the user's own selection only, so a refresh never moves the list under them.
  useLayoutEffect(() => {
    if (picked === followed.current || index === undefined) return
    followed.current = picked
    const el = list.current!
    if (picked && index >= 0) {
      const y = index * ROW
      if (y < el.scrollTop) el.scrollTop = y
      else if (y + ROW > el.scrollTop + el.clientHeight) el.scrollTop = y + ROW - el.clientHeight
    }
    setFirst(Math.floor(el.scrollTop / ROW))
  }, [picked, index])
  const end = Math.min(start + RENDERED, total)
  function navigate(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const from = index ?? -1
    const to = {
      ArrowUp: from - 1,
      ArrowDown: from + 1,
      PageUp: from - 10,
      PageDown: from + 10,
      Home: 0,
      End: total - 1,
    }[e.key]
    if (to === undefined) return
    e.preventDefault()
    const row = Math.max(0, Math.min(to, total - 1))
    const file = files[row - offset]
    pick(file ? { key: file.key } : { index: row })
  }
  return (
    <div className="cx-files">
      <div className="cx-head" aria-hidden="true">
        <span className="cx-text">File</span>
        <span className="cx-text cx-winner">Winner</span>
        {comparing && <span>Result</span>}
      </div>
      <div
        ref={list}
        className="cx-list"
        role="listbox"
        aria-label="Files"
        tabIndex={0}
        aria-activedescendant={
          index !== undefined && index >= start && index < end ? id + index : undefined
        }
        onKeyDown={navigate}
        onScroll={(e) => setFirst(Math.floor(e.currentTarget.scrollTop / ROW))}
      >
        <div role="presentation" style={{ height: total * ROW, paddingTop: start * ROW }}>
          {Array.from({ length: end - start }, (_, i) => {
            const row = start + i
            const file = files[row - offset]
            const option = {
              id: id + row,
              className: 'cx-row',
              role: 'option',
              'aria-selected': row === index,
              'aria-posinset': row + 1,
              'aria-setsize': total,
            }
            // Scrolled faster than the files arrive.
            if (!file) return <div key={row} {...option} aria-label="Loading…" />
            const entry = describe(file, names)
            const chosen = file.reason === 'override'
            const Icon = chosen ? Pin : kinds[entry.kind]
            return (
              <div
                key={file.key}
                {...option}
                title={file.path}
                onClick={() => pick({ key: file.key })}
              >
                <span className={'cx-kind ' + (chosen ? 'chosen' : entry.kind)}>
                  <Icon />
                </span>
                <span className="cx-text">
                  <b>{entry.name}</b> <small>{entry.folder || 'Top level'}</small>
                </span>{' '}
                <span className="cx-text cx-winner">
                  <span>{entry.winner}</span> <small>{entry.status}</small>
                </span>{' '}
                {comparing && <Operation value={file.operation} />}
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}

function Details({
  panel,
  entry,
  manualOrder,
  names,
  comparing,
  blockers,
  choose,
  showAll,
}: {
  panel: RefObject<HTMLElement | null>
  entry: Entry
  manualOrder?: ExplorerProps['manualOrder']
  names: Names
  comparing: boolean
  blockers: Blocker[]
  choose: (variantId: string | null) => void
  showAll?: () => void
}) {
  const { file } = entry
  const { providers, winnerId, operation, beforeDigest } = file
  const ids = new Set(providers.map((p) => p.variantId))
  const manual = manualOrder?.filter((row) => ids.has(row.variantId)).at(-1)?.variantId
  const effective = providers.at(-1)?.variantId
  const winning = providers.find((p) => p.variantId === winnerId)?.digest
  return (
    <section
      ref={panel}
      className="cx-details"
      tabIndex={-1}
      aria-label={'Details for ' + file.path}
    >
      {showAll && (
        <div className="cx-note">
          This file is outside the current filters.{' '}
          <button onClick={showAll}>Show all files</button>
        </div>
      )}
      <h2>{entry.name}</h2>
      <code>{file.path}</code>
      <div className="cx-why">
        <p>
          <b>{entry.winner} wins.</b> {explain(entry, names)}
        </p>
        {manual && effective && manual !== effective && (
          <p>
            Priority rules put {title(names, effective)} last. Manual order alone would select{' '}
            {title(names, manual)}.
          </p>
        )}
        {file.reason === 'override' && (
          <button
            onClick={() => {
              // This button is about to disappear, so keep focus in the panel.
              panel.current?.focus()
              choose(null)
            }}
          >
            <Undo2 /> Use mod order
          </button>
        )}
      </div>
      {comparing && (
        <div className="cx-result">
          <h3>
            Comparison <Operation value={operation} />
          </h3>
          <p>
            {operation ? operations[operation].detail : 'This file has no comparison result yet.'}
          </p>
          {blockers
            .filter((b) => covers(b, file))
            .map((b, i) => (
              <p key={i} className="cx-blocked">
                {b.message}
              </p>
            ))}
          <dl>
            <dt>In folder</dt>
            <dd>
              {beforeDigest ? (
                <code>{beforeDigest}</code>
              ) : operation === 'add' ? (
                'No file'
              ) : (
                'Not available'
              )}
            </dd>
            <dt>Winner</dt>
            <dd>{winning ? <code>{winning}</code> : 'Not available'}</dd>
          </dl>
        </div>
      )}
      <h3>
        {providers.length === 1 ? 'Provided by' : `${providers.length} providers in mod order`}
        {providers.length > 1 && <small>Later mods win</small>}
      </h3>
      <ol>
        {providers.map((p, i) => {
          const variant = names.get(p.variantId)
          const name = title(names, p.variantId)
          const wins = p.variantId === winnerId
          return (
            <li key={p.variantId} className={wins ? 'wins' : ''}>
              <span className="cx-order">{i + 1}</span>
              <div>
                <b>{name}</b>
                <small>
                  {variant?.author && variant.author + ' · '}
                  {bytes(p.bytes)}
                  {!wins && (
                    <>
                      {' · '}
                      <span className={p.digest === winning ? '' : 'cx-differs'}>
                        {p.digest === winning ? 'Same content as winner' : 'Different content'}
                      </span>
                    </>
                  )}
                  {comparing && p.digest === beforeDigest && ' · Matches the folder'}
                </small>
                {p.path !== file.path && <small>Packed as {p.path}</small>}
                <code title={'SHA-256 ' + p.digest}>
                  {comparing ? p.digest : p.digest.slice(0, 12)}
                </code>
              </div>
              {providers.length > 1 && (
                // Stays focusable once it wins, so choosing by keyboard keeps its place.
                <button
                  aria-label={(wins ? 'Winner: ' : 'Use this file from ') + name}
                  aria-disabled={wins}
                  onClick={() => {
                    if (!wins) choose(p.variantId)
                  }}
                >
                  {wins ? (
                    <>
                      <Check /> Winner
                    </>
                  ) : (
                    'Use this file'
                  )}
                </button>
              )}
            </li>
          )
        })}
      </ol>
    </section>
  )
}

export function ConflictExplorer({
  summary,
  api,
  variants,
  onOverride,
  onError,
  comparing,
  manualOrder,
}: ExplorerProps) {
  const { blockers, totals } = summary
  const [view, setView] = useState(everything)
  const [picked, pick] = useState<Picked>()
  const [first, setFirst] = useState(0)
  const [page, setPage] = useState<Loaded>()
  const running = useRef<Promise<void>>(Promise.resolve())
  const last = useRef<PreviewFile>(undefined)
  const jump = useRef(false)
  const search = useRef<HTMLInputElement>(null)
  const panel = useRef<HTMLElement>(null)
  const names = useMemo(() => new Map(variants.map((v) => [v.id, v])), [variants])
  const wanted = useMemo<View>(
    () => ({ ...view, query: view.query.trim(), result: comparing ? view.result : results[0] }),
    [view, comparing],
  )
  // The rows on screen stay until the answer for the wanted ones is here.
  const { total, view: shown } = page ?? { total: 0, view: wanted }
  const { query, source, result } = shown
  const at =
    page && picked && 'key' in picked ? page.files.findIndex((f) => f.key === picked.key) : -1
  const answered =
    !!page && viewKey(shown) === viewKey(wanted) && (at >= 0 || page.picked === picked)
  // The details also stay, until the file that was picked is known.
  let selected = answered ? undefined : last.current
  selected ??= at < 0 ? page?.selected?.file : page!.files[at]
  useEffect(() => {
    last.current = selected
  })
  let index: number | undefined
  if (picked && 'index' in picked) index = picked.index
  else if (at >= 0) index = page!.offset + at
  else if (answered) index = page!.selected?.index ?? -1
  const start = Math.max(0, Math.min(first, total - 1) - OVERSCAN)
  const covered =
    !!page &&
    Math.max(0, start - SPARE) >= page.offset &&
    Math.min(start + RENDERED + SPARE, total) <= page.offset + page.files.length
  const current = page?.summary === summary && answered && covered
  useEffect(() => {
    if (current) return
    let latest = true
    const question: FileQuery = {
      text: wanted.query,
      filters: [wanted.source.id, wanted.result.id],
      selected: picked ?? null,
      // A new view or selection says which rows to show. Anything else keeps the place.
      around: answered ? first : null,
    }
    // One request at a time, and none for a question that has been replaced meanwhile.
    running.current = running.current.then(async () => {
      if (!latest) return
      try {
        const answer = await api.files(summary.id, question)
        // From now on the selection is this file, wherever a refresh puts it.
        const file = picked && 'index' in picked && answer.selected?.file
        const kept = file ? { key: file.key } : picked
        // Used even if the question has changed since, or a held arrow key would outrun the rows.
        // The next question in line has to know this answer, so do not wait for React to render.
        flushSync(() => {
          pick((now) => (now === picked ? kept : now))
          setPage({ ...answer, summary, view: wanted, picked: kept })
        })
      } catch (e) {
        if (latest) onError(e)
      }
    })
    return () => {
      latest = false
    }
  }, [api, summary, wanted, picked, page, current])
  const bySource = source !== sources[0]
  const byResult = result !== results[0]
  const narrowed = !!query || bySource || byResult
  useEffect(() => {
    if (!jump.current || !answered) return
    jump.current = false
    panel.current?.focus()
  })
  function showAll() {
    setView(everything)
    search.current?.focus()
  }
  return (
    <div className="cx">
      {blockers.length > 0 && (
        <Blockers
          blockers={blockers}
          show={(key) => {
            setView(everything)
            pick({ key })
            jump.current = true
          }}
        />
      )}
      {!totals.all ? (
        <div className="empty">
          <Files />
          <h2>No files to show</h2>
          <p>
            Enable a mod in this profile’s mod list. Its files appear here, along with any
            conflicts.
          </p>
        </div>
      ) : (
        <>
          <div className="toolbar">
            <label className="search">
              <Search />
              <input
                ref={search}
                type="search"
                value={view.query}
                placeholder="Search paths and mods…"
                aria-label="Search files by path or mod"
                onChange={(e) => setView({ ...view, query: e.currentTarget.value })}
              />
            </label>
            <span className="cx-count" role="status">
              {narrowed
                ? `${total.toLocaleString()} of ${totals.all.toLocaleString()} files`
                : `${totals.all.toLocaleString()} ${totals.all === 1 ? 'file' : 'files'}`}
            </span>
            {narrowed && <button onClick={showAll}>Clear</button>}
            {comparing && (
              <span className="cx-preview">Comparison only. Atrium has not changed any files.</span>
            )}
          </div>
          <Filters
            label="Filter by source"
            options={sources}
            totals={totals}
            active={view.source}
            choose={(source) => setView({ ...view, source })}
          />
          {comparing && (
            <Filters
              label="Filter by comparison result"
              options={results}
              totals={totals}
              active={view.result}
              choose={(next) => setView({ ...view, result: next })}
            />
          )}
          {page && (
            <div className="cx-panes">
              {total ? (
                <FileList
                  // A new filter starts from the top, or from the selected file if it still matches.
                  key={viewKey(shown)}
                  page={page}
                  start={start}
                  setFirst={setFirst}
                  index={index}
                  picked={picked}
                  pick={pick}
                  names={names}
                  comparing={comparing}
                />
              ) : (
                <div className="empty">
                  <h2>No matching files</h2>
                  <p>
                    {query
                      ? `No path or mod name contains “${query}”${bySource || byResult ? ' with these filters' : ''}.`
                      : bySource && byResult
                        ? 'No file matches both filters.'
                        : source.none || result.none}
                  </p>
                  <button onClick={showAll}>Show all files</button>
                </div>
              )}
              {selected && (
                <Details
                  panel={panel}
                  entry={describe(selected, names)}
                  manualOrder={manualOrder}
                  names={names}
                  comparing={comparing}
                  blockers={blockers}
                  choose={(variantId) => {
                    // These rows are older than the result, so they could name a disabled version.
                    if (page.summary !== summary) return
                    // Hold this file in place even if the change moves it out of the filter.
                    pick({ key: selected.key })
                    onOverride(selected.key, variantId)
                  }}
                  showAll={index === -1 ? showAll : undefined}
                />
              )}
            </div>
          )}
        </>
      )}
    </div>
  )
}
