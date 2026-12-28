import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon, type IconName } from '../icons'
import type { LaunchAction, LaunchState, Tool as Program } from '../launcher'
import { failure } from './failure'
import { useDrag, land } from './drag'
import { useList, type Column } from './List'
import { move } from './order'
import { Tool } from './Toolbar'
import { hint } from './Hint'
import { fileName, when } from './words'

export const PURGE = 'purge'
const MOST = 4
const purge: Program = { id: PURGE, name: 'Purge mods', path: '', status: 'ready' }

/** Common tools, by the name of their program. */
const known: { file: RegExp; icon?: IconName; use: string }[] = [
  { file: /pandora/i, icon: 'pandora', use: 'Animations' },
  { file: /fnis/i, icon: 'fnis', use: 'Animations' },
  { file: /nemesis/i, use: 'Animations' },
  { file: /bodyslide|outfitstudio/i, icon: 'bodyslide', use: 'Body and outfit shapes' },
  { file: /^(sse|tes5|x)edit|quickautoclean/i, icon: 'xedit', use: 'Editing plugins' },
  { file: /cathedral.assets|^cao\b/i, use: 'Smaller textures' },
  { file: /dyndolod/i, use: 'Distant scenery' },
  { file: /texgen/i, use: 'Textures for DynDOLOD' },
  { file: /xlodgen/i, use: 'Distant terrain' },
  { file: /^loot\b/i, use: 'Load order' },
  { file: /wrye/i, use: 'Merging changes' },
  { file: /synthesis/i, use: 'Patches' },
]
const about = (tool: Program) => known.find(({ file }) => file.test(fileName(tool.path)))
const uses = (tool: Program) => (tool.id === PURGE ? 'Undoing a deploy' : (about(tool)?.use ?? ''))

/** The drawing of a tool that Atrium knows, or its first letter. */
export function Mark({ tool }: { tool: Program }) {
  const icon = tool.id === PURGE ? 'purge' : about(tool)?.icon
  return icon ? <Icon name={icon} /> : <>{[...tool.name.trim()][0]?.toUpperCase()}</>
}

const first = (tools: Program[], pinned: string[]) => [
  ...tools.filter((tool) => tool.id === PURGE),
  ...tools.filter((tool) => tool.id !== PURGE && pinned.includes(tool.id)),
  ...tools.filter((tool) => tool.id !== PURGE && !pinned.includes(tool.id)),
]
/** Purge comes first, then the pinned ones. New ones come last. */
export function sortTools(tools: Program[], order: string[], pinned: string[]) {
  const place = (tool: Program) => {
    const at = order.indexOf(tool.id)
    return at < 0 ? order.length : at
  }
  return first([purge, ...[...tools].sort((a, b) => place(a) - place(b))], pinned)
}

type Item = { tool: Program; status: string; last: number | undefined }
const states = {
  ready: { label: 'Ready', title: 'The program is where it should be', className: 'muted' },
  missing: { label: 'Not found', title: 'The program was moved or deleted', className: 'cross' },
  unsupported: { label: 'Can’t run', title: 'It does not run on this PC', className: 'cross' },
}
const columns: Column<Item>[] = [
  { label: '', name: 'Move' },
  { label: 'Pin' },
  { label: '', name: 'Icon' },
  { label: 'Name', find: 'Search tools', value: ({ tool }) => tool.name },
  { label: 'Status', grow: true, value: ({ status }) => status },
  { label: 'Used for', grow: true, value: ({ tool }) => uses(tool) },
  { label: 'Last run', grow: true, value: ({ last }) => last },
  { label: '', name: 'Actions' },
]
const text = ({ tool }: Item) => tool.name + ' ' + uses(tool)

export function Tools({
  tools,
  at,
  pinned,
  pin,
  sort,
  running,
  runs,
  run,
  purge,
  act,
}: {
  tools: Program[]
  /** The tool that the sidebar wants to show here. */
  at: string | undefined
  pinned: string[]
  pin: (ids: string[]) => void
  sort: (ids: string[]) => void
  running: string[]
  /** When each tool ran last in this profile. */
  runs: Record<string, number>
  run: (id: string) => void
  purge: { go: () => void; off: string | undefined; busy: boolean }
  act: (action: LaunchAction) => Promise<LaunchState | null>
}) {
  const table = useRef<HTMLDivElement>(null)
  const [error, setError] = useState('')
  const items = useMemo(
    () =>
      tools.map((tool): Item => {
        const busy = tool.id === PURGE ? purge.busy : running.includes(tool.id)
        const status = tool.id === PURGE ? '' : busy ? 'Running' : states[tool.status].label
        return { tool, status, last: runs[tool.id] }
      }),
    [tools, running, runs, purge.busy],
  )
  const list = useList('tools', columns, items, text)
  const byId = new Map(list.shown.map((item) => [item.tool.id, item]))
  // Sorting keeps the pinned ones on top.
  const shown = first(
    list.shown.map(({ tool }) => tool),
    pinned,
  ).map((tool) => byId.get(tool.id)!)
  const { landing, grip } = useDrag(table, tools.length, (from, to) => {
    // Purge stays the first.
    const order = move(
      tools.map(({ id }) => ({ variantId: id, enabled: true })),
      from,
      Math.max(1, to),
    )
    sort(order.map(({ variantId }) => variantId))
  })
  const pins = pinned.filter((id) => tools.some((tool) => tool.id === id))
  const full = pins.length >= MOST
  useEffect(() => {
    const row = at && table.current?.querySelector(`[data-id="${CSS.escape(at)}"]`)
    if (row) row.querySelector<HTMLElement>('.acts button:not(:disabled)')?.focus()
  }, [at])
  const attempt = (action: LaunchAction) => {
    setError('')
    act(action).catch((err) => setError(failure(err).message))
  }
  return (
    <>
      <div className="at-tools at-logbar" role="toolbar" aria-label="Tools">
        <div>
          <Tool className="primary" onClick={() => attempt({ type: 'addTool' })}>
            Add tool
          </Tool>
          {error && (
            <p className="at-fail t-small" role="alert">
              <Icon name="cross" />
              {error}
            </p>
          )}
        </div>
        <div>
          <span className="at-pinned t-small">
            Pinned <b>{pins.length}</b>/{MOST}
          </span>
        </div>
      </div>
      <div
        ref={table}
        role="table"
        aria-label="Tools"
        className={
          'at-sheet table at-mods at-toollist' + (list.sorted || list.query ? ' resorted' : '')
        }
        style={list.style}
      >
        {list.head}
        {shown.map(({ tool, status, last }, i) => {
          const own = tool.id === PURGE
          const on = pinned.includes(tool.id)
          const state = states[tool.status]
          const busy = own ? purge.busy : running.includes(tool.id)
          const before = i > 0 && pinned.includes(shown[i - 1].tool.id)
          return (
            <div
              key={tool.id}
              role="row"
              className={
                'at-mod' +
                (before && !on ? ' split' : '') +
                (busy ? ' busy' : '') +
                land(landing === 0 ? 1 : landing, i, tools.length)
              }
              data-i={i}
              data-id={tool.id}
            >
              <span role="cell" className="grip">
                {!own && (
                  <button
                    className="at-grip"
                    aria-label={'Move ' + tool.name}
                    {...hint('Drag, or press Alt with ↑ or ↓')}
                    {...grip}
                  >
                    <Icon name="grip" />
                  </button>
                )}
              </span>
              <span role="cell" className="pin">
                <button
                  className="at-pin"
                  aria-label={'Pin ' + tool.name}
                  aria-pressed={on}
                  disabled={full && !on}
                  {...hint(
                    on
                      ? 'Unpin'
                      : full
                        ? 'Four tools are pinned. Unpin one first.'
                        : 'Show above Launch',
                  )}
                  onClick={() => pin(on ? pins.filter((id) => id !== tool.id) : [...pins, tool.id])}
                >
                  <Icon name="pin" />
                </button>
              </span>
              <span role="cell">
                <span className="at-mark" aria-hidden="true">
                  <Mark tool={tool} />
                </span>
              </span>
              <span role="cell" className="name t-strong" data-hint={tool.path || undefined}>
                {tool.name}
              </span>
              <span role="cell" className="status t-small">
                {status && (
                  <span className={busy ? '' : state.className} data-hint={busy ? '' : state.title}>
                    {status}
                  </span>
                )}
              </span>
              <span role="cell" className="t-small muted" data-hint={uses(tool)}>
                {uses(tool)}
              </span>
              <span role="cell" className="last t-small muted">
                {last && when(last)}
              </span>
              <span role="cell" className="acts">
                {own ? (
                  <Tool
                    title="Take the mods out of the folder. Deploy puts them back."
                    off={purge.off}
                    disabled={busy}
                    onClick={purge.go}
                  >
                    Purge
                  </Tool>
                ) : (
                  <>
                    {tool.status === 'ready' && (
                      <Tool label={'Run ' + tool.name} disabled={busy} onClick={() => run(tool.id)}>
                        Run
                      </Tool>
                    )}
                    <Tool
                      label={'Remove ' + tool.name}
                      title="Take it off the list. The program stays on this PC."
                      disabled={busy}
                      onClick={() => attempt({ type: 'removeTool', id: tool.id })}
                    >
                      Remove
                    </Tool>
                  </>
                )}
              </span>
            </div>
          )
        })}
        {!shown.length && <p className="at-none t-small">No tools match.</p>}
      </div>
    </>
  )
}
