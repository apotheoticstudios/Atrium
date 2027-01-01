import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Icon, type IconName } from '../icons'
import type { OpenRun } from '../history'
import { BESIDE, isOwn, type LaunchAction, type LaunchState } from '../launcher'
import type { Tool as Program, ToolOffer } from '../launcher'
import type { Person, TagNames } from '../people'
import { Menu, type MenuAt } from './Dialog'
import { people } from './dress'
import { failure } from './failure'
import { useDrag, land } from './drag'
import { useList, type Column } from './List'
import type { Note } from './Notice'
import { move } from './order'
import { search, type Chosen, type Open } from './Person'
import type { ProgramsShelf } from './programs'
import { Release } from './RunReport'
import { walk } from './select'
import { searchTags } from './Tags'
import { below, Tool } from './Toolbar'
import type { Desk } from '../requests'
import { ToolEdit } from './ToolEdit'
import { hint } from './Hint'
import { count, fileName, list, when } from './words'

export const PURGE = 'purge'
const MOST = 4
const purge = {
  ...{ id: PURGE, name: 'Purge mods', path: '', status: 'ready' as const },
  ...{ arguments: '', suggested: '' },
}

export type Waits = {
  status: string
  text: string
  /** Gives Tools a dot. */
  news?: string
  /** Nothing has to be done about it. */
  calm?: boolean
}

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
  { file: /^atrium.clothing/i, icon: 'clothing', use: 'New clothes for people' },
  { file: /^atrium.outfits/i, icon: 'outfits', use: 'Clothes that fit your body' },
  { file: /^atrium.looks/i, icon: 'looks', use: 'Shapes and skins for people' },
  { file: /^atrium.settings/i, icon: 'menus', use: 'The settings of all mods' },
  { file: /wrye/i, use: 'Merging changes' },
  { file: /synthesis/i, use: 'Patches' },
]
const about = (tool: Program) => known.find(({ file }) => file.test(fileName(tool.path)))
const uses = (tool: Program) => (tool.id === PURGE ? 'Undoes a deploy' : (about(tool)?.use ?? ''))

/** The drawing of a tool that Atrium knows, or its first letter. */
export function Mark({ tool }: { tool: Program }) {
  const icon = tool.id === PURGE ? 'purge' : about(tool)?.icon
  return icon ? <Icon name={icon} /> : <>{[...tool.name.trim()][0]?.toUpperCase()}</>
}

const first = (tools: Program[]) => [
  ...tools.filter((tool) => tool.id === PURGE),
  ...tools.filter((tool) => tool.id !== PURGE && tool.pinned),
  ...tools.filter((tool) => tool.id !== PURGE && !tool.pinned),
]
/** Purge comes first, then the pinned ones. */
export const sortTools = (tools: Program[], pinned: boolean) =>
  first([{ ...purge, pinned }, ...tools])

type Item = {
  tool: Program
  status: string
  lack?: string
  calm?: boolean
  last: number | undefined
}
/** How many people the search shows. */
const SOME = 8
const states = {
  ready: { label: 'Ready', title: 'The program is where it should be', className: 'muted' },
  missing: { label: 'Not found', title: 'The program was moved or deleted', className: 'cross' },
  undeployed: {
    label: 'Deploy first',
    title: 'Its mod is not in the game folder yet',
    className: 'muted',
  },
  unsupported: { label: 'Can’t run', title: 'It does not run on this PC', className: 'cross' },
}
const columns: Column<Item>[] = [
  { label: '', name: 'Move' },
  { label: 'Pin' },
  { label: '', name: 'Icon' },
  {
    label: 'Name',
    find: 'Search tools and people',
    ask: 'Tools or people',
    value: ({ tool }) => tool.name,
  },
  { label: 'Status', grow: true, value: ({ status }) => status },
  { label: 'Used for', grow: true, value: ({ tool }) => uses(tool) },
  { label: 'Last run', grow: true, value: ({ last }) => last },
  { label: '', name: 'Actions' },
]
/** The question whether to set up tools that came with mods. */
export function setUpNote(offers: ToolOffer[], setUp: () => void, close: () => void): Note {
  const names = offers.map(({ name }) => name.replace(' Behaviour Engine+', ''))
  const one = names.length === 1
  // The others have no setting for a folder.
  const folders = offers.some(({ kind }) => ['pandora', 'bodyslide', 'fnis'].includes(kind))
  const gives = ` and gives ${one ? 'it' : 'them'} the folders of this profile`
  return {
    kind: 'check',
    icon: one ? known.find(({ file }) => file.test(names[0]))?.icon : 'tools',
    title: `Set up ${one ? names[0] : count(names.length, 'tool')}?`,
    text: `Atrium adds ${one ? 'it' : list(names, 5)} to Tools${folders ? gives : ''}.`,
    actions: [
      { label: 'Set up', go: setUp },
      { label: 'Not now', go: close },
    ],
    close,
  }
}
const text = ({ tool }: Item) => tool.name + ' ' + uses(tool)

export function Tools({
  tools,
  offers,
  programs,
  at,
  pinPurge,
  sort,
  running,
  held,
  live,
  desk,
  runs,
  show,
  run,
  purge,
  act,
  waits,
  everybody,
  tags,
  look,
}: {
  tools: Program[]
  /** What the mods of the profile have besides. */
  offers: ToolOffer[]
  /** Those with a folder of their own. */
  programs: ProgramsShelf
  /** The tool that the sidebar wants to show here. */
  at: string | undefined
  pinPurge: (on: boolean) => void
  sort: (ids: string[]) => Promise<unknown>
  /** The tools that start or run. */
  running: string[]
  /** Why none can start now. */
  held: string | undefined
  /** The programs that run, by their names. */
  live: OpenRun[]
  desk: Desk | undefined
  /** When each tool ran last in this profile. */
  runs: Record<string, number>
  /** Opens everything about the last run of a tool, from where its files can become a mod. */
  show: ((tool: Program) => void) | undefined
  run: (id: string) => void
  purge: { go: () => void; off: string | undefined; busy: boolean }
  act: (action: LaunchAction) => Promise<LaunchState | null>
  /** What waits in the windows of `BESIDE`, by the kind of the tool. */
  waits: Partial<Record<string, Waits>>
  /** Whom the search finds too. Nobody before a program has looked. */
  everybody: Person[]
  tags: TagNames
  look: Open
}) {
  const table = useRef<HTMLDivElement>(null)
  const [error, setError] = useState('')
  const [edited, setEdited] = useState<string | null>(null)
  const [menu, setMenu] = useState<MenuAt>()
  const closeMenu = useCallback(() => setMenu(undefined), [])
  const open = (tool: Program) => live.find(({ game, subject }) => !game && subject === tool.name)
  const items = useMemo(
    () =>
      tools.map((tool): Item => {
        const live = open(tool)
        const lack = ['missing', 'undeployed'].includes(tool.status)
          ? undefined
          : (waits[tool.kind ?? ''] ?? programs.lackOf(tool.id))
        const status =
          tool.id === PURGE
            ? ''
            : live
              ? live.hung
                ? 'Not responding'
                : 'Running'
              : (lack?.status ?? states[tool.status].label)
        const calm = !!lack && 'calm' in lack && lack.calm
        return { tool, status, lack: live ? undefined : lack?.text, calm, last: runs[tool.id] }
      }),
    [tools, live, runs, programs, waits],
  )
  const rows = useList('tools', columns, items, text)
  const byId = new Map(rows.shown.map((item) => [item.tool.id, item]))
  // Sorting keeps the pinned ones on top.
  const shown = first(rows.shown.map(({ tool }) => tool)).map((tool) => byId.get(tool.id)!)
  const { landing, grip } = useDrag(table, tools.length, (from, to) => {
    // Purge stays the first.
    const order = move(
      tools.map(({ id }) => ({ variantId: id, enabled: true })),
      from,
      Math.max(1, to),
    )
    const ids = order.map(({ variantId }) => variantId).filter((id) => id !== PURGE)
    void attempt(() => sort(ids))
  })
  // One letter is in nearly every name.
  const found: Chosen[] =
    rows.query.length > 1
      ? [...searchTags(everybody, tags, rows.query), ...search(everybody, rows.query)]
      : []
  const pins = tools.filter((tool) => tool.pinned).length
  const full = pins >= MOST
  const editing = tools.find((tool) => tool.id === edited)
  useEffect(() => {
    const row = at && table.current?.querySelector(`[data-id="${CSS.escape(at)}"]`)
    if (row) row.querySelector<HTMLElement>('.acts button:not(:disabled)')?.focus()
  }, [at])
  async function attempt(work: () => Promise<unknown>) {
    setError('')
    try {
      await work()
    } catch (err) {
      setError(failure(err).message)
    }
  }
  const extra = offers.length + programs.offers.length > 0
  const adder = () => table.current?.previousElementSibling?.querySelector('button')
  async function add() {
    const next = await act({ type: 'addTool' })
    // A program can be in the list once.
    if (next && next.tools.length < tools.length) setError('This program is in the list already.')
  }
  return (
    <>
      <div className="at-tools at-logbar" role="toolbar" aria-label="Tools">
        <div>
          <Tool
            className="primary"
            menu={extra ? !!menu : undefined}
            onClick={(e) => (extra ? setMenu(menu ? undefined : below(e)) : void attempt(add))}
          >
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
            Pinned <b>{pins}</b>/{MOST}
          </span>
        </div>
      </div>
      <div
        ref={table}
        role="table"
        aria-label="Tools"
        className={
          'at-sheet table at-mods at-toollist' + (rows.sorted || rows.query ? ' resorted' : '')
        }
        style={rows.style}
        onKeyDown={(e) =>
          walk(e, (button, line) => {
            const cell = '.' + button.closest('[role=cell]')!.classList[0]
            const place = button.matches(':last-child') ? ':last-child' : ':first-child'
            return line.querySelector(`${cell} button${place}:not(:disabled)`)
          })
        }
      >
        {rows.head}
        {shown.map(({ tool, status, lack, calm, last }, i) => {
          const own = tool.id === PURGE
          const on = tool.pinned
          const state = states[tool.status]
          const busy = own ? purge.busy : running.includes(tool.id)
          const runs = !!open(tool)
          const before = i > 0 && shown[i - 1].tool.pinned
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
                  onClick={() =>
                    own
                      ? pinPurge(!on)
                      : void attempt(() => act({ type: 'pinTool', id: tool.id, pinned: !on }))
                  }
                >
                  <Icon name="pin" />
                </button>
              </span>
              <span role="cell">
                <span className="at-mark" aria-hidden="true">
                  <Mark tool={tool} />
                </span>
              </span>
              <span
                role="cell"
                className="name t-strong"
                data-hint={[uses(tool), tool.path].filter(Boolean).join('\n')}
              >
                {tool.name}
              </span>
              <span role="cell" className="status t-small">
                {status && (
                  <span
                    className={runs ? '' : calm ? 'muted' : lack ? 'warning' : state.className}
                    data-hint={runs ? '' : (lack ?? state.title)}
                  >
                    {status}
                  </span>
                )}
              </span>
              <span role="cell" className="t-small muted" data-hint={uses(tool)}>
                {uses(tool)}
              </span>
              <span role="cell" className="last t-small muted">
                {last && show ? (
                  <button
                    className="at-link t-small"
                    aria-label={`Last run of ${tool.name}: ${when(last)}`}
                    {...hint('What it wrote, and how it ended')}
                    onClick={() => show(tool)}
                  >
                    {when(last)}
                  </button>
                ) : (
                  last && when(last)
                )}
              </span>
              <span role="cell" className="acts">
                {own ? (
                  <Tool
                    title="Take the mods out of the folder. Deploy puts them back."
                    off={held ?? purge.off}
                    disabled={busy}
                    onClick={purge.go}
                  >
                    Purge
                  </Tool>
                ) : (
                  <>
                    {desk && open(tool) ? (
                      <Release desk={desk} id={open(tool)!.id} name={tool.name} />
                    ) : tool.status === 'missing' ? (
                      <Tool
                        label={'Find ' + tool.name}
                        title="Choose where the program is now"
                        onClick={() => void attempt(() => act({ type: 'findTool', id: tool.id }))}
                      >
                        Find
                      </Tool>
                    ) : (
                      tool.status === 'ready' && (
                        <Tool
                          label={'Run ' + tool.name}
                          off={isOwn(tool) ? undefined : held}
                          disabled={busy}
                          onClick={() => run(tool.id)}
                        >
                          Run
                        </Tool>
                      )
                    )}
                    <Tool
                      label={'Edit ' + tool.name}
                      disabled={busy}
                      onClick={() => setEdited(tool.id)}
                    >
                      Edit
                    </Tool>
                  </>
                )}
              </span>
            </div>
          )
        })}
        {found.slice(0, SOME).map((who) => (
          <div
            key={who.name + (who.tags ?? '')}
            role="row"
            aria-label={who.name}
            className="at-mod"
          >
            <span role="cell" />
            <span role="cell" />
            <span role="cell">
              <span className="at-mark" aria-hidden="true">
                <Icon name="person" />
              </span>
            </span>
            <span role="cell" className="name t-strong">
              {who.name}
            </span>
            <span role="cell" className="status t-small muted">
              {(who.tags ? 'Tag, ' : '') + people(who.size!)}
            </span>
            <span role="cell" />
            <span role="cell" />
            <span role="cell" className="acts">
              {(['clothing', 'looks'] as const).map((kind) => {
                const go = look(kind, undefined, who)
                const label = { clothing: 'Clothes', looks: 'Looks' }[kind]
                return (
                  go && (
                    <Tool key={kind} label={`${label} of ${who.name}`} onClick={go}>
                      {label}
                    </Tool>
                  )
                )
              })}
            </span>
          </div>
        ))}
        {found.length > SOME && (
          <p className="more t-small muted" role="status">
            {count(found.length - SOME, 'more name')}. Type more to find them.
          </p>
        )}
        {!shown.length && !found.length && (
          <p className="at-none t-small">No tools or people match.</p>
        )}
      </div>
      {menu && (
        <Menu
          at={menu}
          label="Add tool"
          items={[
            ...offers.map(({ kind, name }) => ({
              label: name,
              title: kind in BESIDE ? 'It came with Atrium' : 'One of your mods has it',
              go: () => void attempt(() => act({ type: 'setUpTools', kinds: [kind] })),
            })),
            ...programs.offers.map((offer) => ({
              label: offer.from ? 'Update ' + offer.name : offer.name,
              title: 'Your library has it',
              go: () => void programs.setUp(offer),
            })),
            null,
            { label: 'Other program', go: () => void attempt(add) },
          ]}
          close={closeMenu}
        />
      )}
      {editing && (
        <ToolEdit
          key={editing.id}
          tool={editing}
          act={act}
          remove={async () => {
            await programs.remove(editing)
            // Its own button is gone.
            requestAnimationFrame(() => adder()?.focus())
          }}
          close={() => setEdited(null)}
        />
      )}
    </>
  )
}
