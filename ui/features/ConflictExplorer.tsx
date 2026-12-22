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
import type { Blocker, ExplorerProps, PreviewFile } from '../preview'
import type { Variant } from '../types'
import { bytes } from './format'
import './ConflictExplorer.css'

// Rows share one fixed height so only those near the viewport are rendered. Matches .cx-row.
const ROW = 52
const OVERSCAN = 10
const RENDERED = 36

type Names = Map<string, Variant>
type Entry = {
  file: PreviewFile
  kind: 'conflict' | 'identical' | 'single'
  name: string
  folder: string
  winner: string
  status: string
  text: string
}
type Filter = {
  label: string
  icon?: typeof File
  none: string
  test: (entry: Entry) => boolean
}
type View = { query: string; source: Filter; result: Filter }
type Picked = { key: string; jump?: boolean }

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
const planned = (operation: keyof typeof operations): Filter => ({
  label: operations[operation].label,
  icon: operations[operation].icon,
  none: 'The comparison found no files with this result.',
  test: (e) => e.file.operation === operation,
})
const sources: Filter[] = [
  { label: 'All files', none: '', test: () => true },
  {
    label: 'Conflicts',
    icon: kinds.conflict,
    none: 'No two mods supply different content for the same file.',
    test: (e) => e.kind === 'conflict',
  },
  {
    label: 'Identical',
    icon: kinds.identical,
    none: 'No mods share a file with identical content.',
    test: (e) => e.kind === 'identical',
  },
  {
    label: 'Single source',
    icon: kinds.single,
    none: 'Every file comes from more than one mod.',
    test: (e) => e.kind === 'single',
  },
  {
    label: 'Your choices',
    icon: Pin,
    none: 'Every file follows the mod order. Select a conflict to choose its winner yourself.',
    test: (e) => e.file.reason === 'override',
  },
]
const results: Filter[] = [
  { label: 'Any result', none: '', test: () => true },
  {
    label: 'Changes',
    none: 'The comparison found no files to add or replace.',
    test: (e) => e.file.operation === 'add' || e.file.operation === 'replace',
  },
  planned('add'),
  planned('replace'),
  planned('unchanged'),
  planned('blocked'),
]
const everything: View = { query: '', source: sources[0], result: results[0] }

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
    text: fold([path, ...providers.flatMap((p) => [p.path, title(names, p.variantId)])].join('\n')),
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
  entries,
  active,
  choose,
}: {
  label: string
  options: Filter[]
  entries: Entry[]
  active: Filter
  choose: (filter: Filter) => void
}) {
  const counts = useMemo(
    () => options.map((option) => entries.filter(option.test).length),
    [options, entries],
  )
  return (
    <div className="cx-filters" role="group" aria-label={label}>
      {options.map((option, i) => (
        <button
          key={option.label}
          className={counts[i] ? '' : 'none'}
          aria-pressed={option === active}
          onClick={() => choose(option)}
        >
          {option.icon && <option.icon />}
          {option.label} <span>{counts[i].toLocaleString()}</span>
        </button>
      ))}
    </div>
  )
}

function Blockers({
  blockers,
  files,
  show,
}: {
  blockers: Blocker[]
  files: PreviewFile[]
  show: (file: PreviewFile) => void
}) {
  const [limit, setLimit] = useState(5)
  const byPath = useMemo(() => new Map(files.map((f) => [fold(f.path), f])), [files])
  return (
    <section className="cx-blockers" aria-labelledby="cx-blockers">
      <h2 id="cx-blockers">
        <TriangleAlert /> {blockers.length.toLocaleString()}{' '}
        {blockers.length === 1 ? 'blocker' : 'blockers'}
      </h2>
      <p>Resolve these before any files can change.</p>
      <ul>
        {blockers.slice(0, limit).map((blocker, i) => {
          const file = byPath.get(fold(blocker.path))
          return (
            <li key={i}>
              <div>
                <b>{blocker.message}</b>
                {blocker.path && <code>{blocker.path}</code>}
                <small>{blocker.code}</small>
              </div>
              {file && (
                <button aria-label={'Show file ' + file.path} onClick={() => show(file)}>
                  Show file
                </button>
              )}
            </li>
          )
        })}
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
  entries,
  index,
  picked,
  pick,
  comparing,
}: {
  entries: Entry[]
  index: number
  picked: Picked | undefined
  pick: (next: Picked) => void
  comparing: boolean
}) {
  const id = useId()
  const list = useRef<HTMLDivElement>(null)
  const [first, setFirst] = useState(0)
  // Follow the user's own selection only, so a refresh never moves the list under them.
  useLayoutEffect(() => {
    const el = list.current!
    if (!picked || index < 0) return
    const y = index * ROW
    if (y < el.scrollTop) el.scrollTop = y
    else if (y + ROW > el.scrollTop + el.clientHeight) el.scrollTop = y + ROW - el.clientHeight
    setFirst(Math.floor(el.scrollTop / ROW))
  }, [picked])
  const start = Math.max(0, Math.min(first, entries.length - 1) - OVERSCAN)
  const rows = entries.slice(start, start + RENDERED)
  function navigate(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return
    const to = {
      ArrowUp: index - 1,
      ArrowDown: index + 1,
      PageUp: index - 10,
      PageDown: index + 10,
      Home: 0,
      End: entries.length - 1,
    }[e.key]
    if (to === undefined) return
    e.preventDefault()
    pick({ key: entries[Math.max(0, Math.min(to, entries.length - 1))].file.key })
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
        aria-activedescendant={rows[index - start] ? id + index : undefined}
        onKeyDown={navigate}
        onScroll={(e) => setFirst(Math.floor(e.currentTarget.scrollTop / ROW))}
      >
        <div role="presentation" style={{ height: entries.length * ROW, paddingTop: start * ROW }}>
          {rows.map((entry, i) => {
            const chosen = entry.file.reason === 'override'
            const Icon = chosen ? Pin : kinds[entry.kind]
            return (
              <div
                key={entry.file.key}
                id={id + (start + i)}
                className="cx-row"
                role="option"
                aria-selected={start + i === index}
                aria-posinset={start + i + 1}
                aria-setsize={entries.length}
                title={entry.file.path}
                onClick={() => pick({ key: entry.file.key })}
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
                {comparing && <Operation value={entry.file.operation} />}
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
  analysis,
  variants,
  onOverride,
  comparing,
  manualOrder,
}: ExplorerProps) {
  const { files, blockers } = analysis
  const [view, setView] = useState(everything)
  const [picked, pick] = useState<Picked>()
  const search = useRef<HTMLInputElement>(null)
  const panel = useRef<HTMLElement>(null)
  const names = useMemo(() => new Map(variants.map((v) => [v.id, v])), [variants])
  const entries = useMemo(() => files.map((file) => describe(file, names)), [files, names])
  const query = view.query.trim()
  const result = comparing ? view.result : results[0]
  const visible = useMemo(
    () =>
      entries.filter((e) => view.source.test(e) && result.test(e) && e.text.includes(fold(query))),
    [entries, view.source, result, query],
  )
  const selected = entries.find((e) => e.file.key === picked?.key) ?? visible[0]
  const index = visible.indexOf(selected)
  const bySource = view.source !== sources[0]
  const byResult = result !== results[0]
  const narrowed = !!query || bySource || byResult
  useEffect(() => {
    if (picked?.jump) panel.current?.focus()
  }, [picked])
  function showAll() {
    setView(everything)
    search.current?.focus()
  }
  return (
    <div className="cx">
      {blockers.length > 0 && (
        <Blockers
          blockers={blockers}
          files={files}
          show={(file) => {
            setView(everything)
            pick({ key: file.key, jump: true })
          }}
        />
      )}
      {!files.length ? (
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
                ? `${visible.length.toLocaleString()} of ${entries.length.toLocaleString()} files`
                : `${entries.length.toLocaleString()} ${entries.length === 1 ? 'file' : 'files'}`}
            </span>
            {narrowed && <button onClick={showAll}>Clear</button>}
            {comparing && (
              <span className="cx-preview">Comparison only. Atrium has not changed any files.</span>
            )}
          </div>
          <Filters
            label="Filter by source"
            options={sources}
            entries={entries}
            active={view.source}
            choose={(source) => setView({ ...view, source })}
          />
          {comparing && (
            <Filters
              label="Filter by comparison result"
              options={results}
              entries={entries}
              active={result}
              choose={(next) => setView({ ...view, result: next })}
            />
          )}
          <div className="cx-panes">
            {visible.length ? (
              <FileList
                // A new filter starts from the top, or from the selected file if it still matches.
                key={[query, view.source.label, result.label].join('\n')}
                entries={visible}
                index={index}
                picked={picked}
                pick={pick}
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
                      : view.source.none || result.none}
                </p>
                <button onClick={showAll}>Show all files</button>
              </div>
            )}
            {selected && (
              <Details
                panel={panel}
                entry={selected}
                manualOrder={manualOrder}
                names={names}
                comparing={comparing}
                blockers={blockers}
                choose={(variantId) => {
                  // Hold this file in place even if the change moves it out of the filter.
                  pick({ key: selected.file.key })
                  onOverride(selected.file.key, variantId)
                }}
                showAll={index < 0 ? showAll : undefined}
              />
            )}
          </div>
        </>
      )}
    </div>
  )
}
