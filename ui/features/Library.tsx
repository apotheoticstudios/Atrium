import { useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Icon } from '../icons'
import type { Action, LibraryApi, Profile, Variant, Workspace } from '../types'
import { Confirm, Dialog, Menu, menuAt, type Item, type MenuAt } from './Dialog'
import { failure } from './failure'
import { bytes, nexusPage } from './format'
import { useList, type Column } from './List'
import { Copy } from './ModDetails'
import type { Shown } from './Mods'
import { judge } from './pairs'
import { useSelect } from './select'
import { Tool } from './Toolbar'
import { count, list as listed } from './words'

/** All versions of one mod, the newest first. */
export type Family = {
  id: string
  name: string
  author: string
  category: string
  versions: Variant[]
  /** The version in each profile that has the mod. */
  used: Map<string, Variant>
}

export function families(variants: Variant[], profiles: Profile[]): Family[] {
  const all = new Map<string, Family>()
  const byId = new Map(variants.map((v) => [v.id, v]))
  for (const v of variants) {
    const own = all.get(v.modId)
    if (own) own.versions.push(v)
    else {
      const { modId: id, name, author, category } = v
      all.set(id, { id, name, author, category, versions: [v], used: new Map() })
    }
  }
  for (const profile of profiles) {
    for (const row of profile.rows) {
      const v = byId.get(row.variantId)!
      all.get(v.modId)!.used.set(profile.id, v)
    }
  }
  return [...all.values()].sort((a, b) => a.name.localeCompare(b.name))
}

/** The library keeps the ZIP and its files. Files that several mods have only count once there. */
const space = (versions: Variant[]) =>
  versions.reduce((sum, { archive: a }) => sum + (a ? a.bytes + a.expandedBytes : 0), 0)
const inUse = (mod: Family) => new Set(mod.used.values())
/** Older versions that no profile has, of a mod that is in use. */
const spare = (mod: Family) => {
  const used = inUse(mod)
  return used.size ? mod.versions.slice(1).filter((v) => !used.has(v)) : []
}
const unused = (mods: Family[]) => mods.flatMap((m) => (m.used.size ? spare(m) : m.versions))
const nowhere = 'No category'
const category = (mod: Family) => mod.category || nowhere

const columns: Column<Family>[] = [
  { label: 'Name', value: (mod) => mod.name, home: true },
  { label: 'Version', grow: true, value: (mod) => mod.versions[0].version },
  {
    label: 'Size',
    tip: 'Sort by size. All versions together, with their ZIP files',
    grow: true,
    value: (mod) => space(mod.versions),
  },
]
const text = (mod: Family) => `${mod.name} ${mod.author} ${mod.category}`

type View = 'all' | 'free' | 'old' | `c:${string}`
const views: Record<
  'all' | 'free' | 'old',
  { label: string; title?: string; has: (mod: Family) => boolean }
> = {
  all: { label: 'All', has: () => true },
  free: {
    label: 'Not used',
    title: 'Mods that no profile has',
    has: (mod) => !mod.used.size,
  },
  old: {
    label: 'Older versions',
    title: 'Mods with an older version that no profile uses',
    has: (mod) => spare(mod).length > 0,
  },
}

/** Gives mods to profiles, or takes them out with null. Without a version, it is the newest. */
export type Assign = (
  profileIds: string[],
  modIds: string[],
  version?: string | null,
) => Promise<void>

export function Library({
  api,
  offer,
  assign,
  perform,
  onGone,
  data,
  profile,
  conflicts,
  plugins,
}: Shown & {
  api: LibraryApi
  offer: () => void
  assign: Assign
  perform: (...actions: Action[]) => Promise<Workspace>
  /** Versions that are not in the library any more. */
  onGone: (ids: string[]) => void
}) {
  const table = useRef<HTMLDivElement>(null)
  const panel = useRef<HTMLElement>(null)
  const [wanted, setView] = useState<View>('all')
  const [open, setOpen] = useState(false)
  const [menu, setMenu] = useState<{ at: MenuAt; label: string; items: (Item | null)[] } | null>(
    null,
  )
  const [deleting, setDeleting] = useState<{ title: string; versions: Variant[] } | null>(null)
  const [tidying, setTidying] = useState(false)
  // What is on screen can be ahead of what is saved.
  const profiles = useMemo(
    () => data.profiles.map((p) => (p.id === profile.id ? profile : p)),
    [data.profiles, profile],
  )
  const mods = useMemo(() => families(data.variants, profiles), [data.variants, profiles])
  const categories = useMemo(() => {
    const found = new Map<string, number>()
    for (const mod of mods) found.set(category(mod), (found.get(category(mod)) ?? 0) + 1)
    return [...found].sort(
      ([a, n], [b, m]) =>
        Number(a === nowhere) - Number(b === nowhere) || m - n || a.localeCompare(b),
    )
  }, [mods])
  const matches = (view: View) => (mod: Family) =>
    view.startsWith('c:') ? category(mod) === view.slice(2) : views[view as 'all'].has(mod)
  // The last mod of a filter can be gone.
  const view = mods.some(matches(wanted)) ? wanted : 'all'
  const items = useMemo(() => mods.filter(matches(view)), [mods, view])
  const list = useList('library', columns, items, text)
  const visible = list.shown.map((mod) => mod.id)
  const { chosen, pick, focus, onKeyDown, start } = useSelect(table, visible, true)
  const own = list.shown.filter((mod) => chosen.has(mod.id))
  const free = unused(mods)
  const [total, wasted] = [space(data.variants), space(free)]

  async function erase(versions: Variant[]) {
    const gone: string[] = []
    let error = ''
    try {
      // A mod that just left a profile is only free once that is saved.
      await perform()
      for (const { id } of versions) {
        await api.remove(id)
        gone.push(id)
      }
    } catch (err) {
      error = failure(err).message
    }
    if (gone.length) {
      onGone(gone)
      await perform({ type: 'load' }).catch((err) => (error ||= failure(err).message))
    }
    return error
  }
  const users = (mods: Family[]) =>
    profiles.filter((p) => mods.some((mod) => mod.used.has(p.id))).map((p) => p.name)
  const usedBy = (mods: Family[]) => {
    const busy = mods.filter((mod) => mod.used.size)
    if (!busy.length) return undefined
    if (mods.length === 1) return 'Used in ' + listed(users(mods), 6)
    return `${count(busy.length, 'mod')} ${busy.length === 1 ? 'is' : 'are'} still in a profile`
  }
  const askDelete = (mods: Family[]) =>
    setDeleting({
      title: `Delete ${mods.length === 1 ? mods[0].name : count(mods.length, 'mod')}?`,
      versions: mods.flatMap((mod) => mod.versions),
    })
  const ids = (mods: Family[]) => mods.map((mod) => mod.id)
  /** Keeps the version where a profile has one already. */
  const toggle = (id: string, mods: Family[]) => {
    const missing = mods.filter((mod) => !mod.used.has(id))
    void (missing.length ? assign([id], ids(missing)) : assign([id], ids(mods), null))
  }

  const line = (key: View, label: string, n: number, title?: string) => (
    <button
      key={key}
      className="ln"
      title={title}
      aria-current={key === view}
      onClick={() => {
        setView(key)
        setOpen(false)
        table.current?.scrollTo?.(0, 0)
      }}
    >
      <span>{label}</span>
      <i>{n.toLocaleString('en-US')}</i>
    </button>
  )
  function keys(e: KeyboardEvent<HTMLElement>) {
    if (e.key === 'Enter' && (e.target as HTMLElement).dataset.id) {
      setOpen(true)
      requestAnimationFrame(() =>
        panel.current?.querySelector<HTMLElement>('.in button:not(:disabled)')?.focus(),
      )
    } else if (e.key === 'Delete' && own.length && !usedBy(own)) askDelete(own)
    else if (e.key === 'Escape' && open) setOpen(false)
    else return onKeyDown(e)
    e.preventDefault()
  }
  const only = own.length === 1 ? own[0] : undefined
  const page = only && pageOf(only)
  return (
    <div className={'at-lib' + (open && own.length ? ' open' : '')}>
      <div className="cols">
        <nav className="at-librail" aria-label="Library">
          <button className="at-tool t-small primary import" onClick={offer}>
            Import…
          </button>
          <label className="find">
            <Icon name="search" />
            <input
              className="t-small"
              type="search"
              placeholder="Search"
              aria-label="Search the library"
              spellCheck={false}
              onChange={(e) => list.setQuery(e.currentTarget.value)}
            />
          </label>
          <div className="scroll">
            <div className="views">
              <button className="ln" disabled title="Atrium cannot watch a folder yet">
                <span>Downloads</span>
              </button>
              {(Object.keys(views) as (keyof typeof views)[]).map((key) => {
                const { label, title, has } = views[key]
                const n = mods.filter(has).length
                return (n > 0 || key === 'all') && line(key, label, n, title)
              })}
            </div>
            {mods.length > 0 && (
              <>
                <h3 className="t-small">Category</h3>
                <div className="cats">
                  {categories.map(([name, n]) => line(`c:${name}`, name, n))}
                </div>
              </>
            )}
          </div>
          {mods.length > 0 && (
            <div className="store">
              <div className={'bar' + (wasted ? '' : ' full')}>
                <i
                  style={{
                    width: 100 - (wasted ? Math.max(3, (wasted / total) * 100) : 0) + '%',
                  }}
                />
              </div>
              <span className="total t-small">{bytes(total)}</span>
              {free.length > 0 && (
                <>
                  <span className="free t-small muted">{bytes(wasted)} not used</span>
                  <button className="at-btn t-strong tidy" onClick={() => setTidying(true)}>
                    Clean up…
                  </button>
                </>
              )}
            </div>
          )}
        </nav>
        <div
          ref={table}
          role="grid"
          aria-label="Library"
          aria-multiselectable
          className="at-sheet table at-mods at-library"
          style={list.style}
          onKeyDown={keys}
          onClick={(e) => {
            const id = (e.target as Element).closest<HTMLElement>('[data-id]')?.dataset.id
            if (!id) return
            pick(id, e)
            setOpen(true)
          }}
          onContextMenu={(e) => {
            const row = (e.target as Element).closest<HTMLElement>('[data-id]')
            if (!row) return
            e.preventDefault()
            const id = row.dataset.id!
            if (!chosen.has(id)) pick(id)
            const about = chosen.has(id) ? own : mods.filter((mod) => mod.id === id)
            const page = about.length === 1 ? pageOf(about[0]) : undefined
            const full = about.every((mod) => mod.used.has(profile.id))
            const used = usedBy(about)
            setMenu({
              at: menuAt(e, row, row),
              label: about.length === 1 ? about[0].name : count(about.length, 'mod'),
              items: [
                {
                  label: 'Copy Nexus link',
                  title: page ?? 'No page is known.',
                  disabled: !page,
                  go: () => void navigator.clipboard.writeText(page!),
                },
                null,
                {
                  label: full ? 'Remove from profile' : 'Add to profile',
                  title: profile.name,
                  go: () => toggle(profile.id, about),
                },
                { label: 'Delete…', disabled: !!used, title: used, go: () => askDelete(about) },
              ],
            })
          }}
        >
          {list.head}
          {list.shown.map((mod) => (
            <div
              key={mod.id}
              role="row"
              className="at-mod"
              aria-selected={chosen.has(mod.id)}
              tabIndex={mod.id === start ? 0 : -1}
              data-id={mod.id}
            >
              <span role="gridcell" className="name t-strong" title={mod.name}>
                {mod.name}
              </span>
              <span
                role="gridcell"
                className="more t-small muted"
                title={mod.versions.map((v) => v.version).join('\n')}
              >
                <span>{mod.versions[0].version}</span>
                {mod.versions.length > 1 && <i>+{mod.versions.length - 1}</i>}
              </span>
              <span role="gridcell" className="t-small muted">
                {bytes(space(mod.versions))}
              </span>
            </div>
          ))}
          {!list.shown.length && (
            <p className="at-none t-small">
              {mods.length ? 'No mods match.' : 'Import a ZIP file, or drop it here.'}
            </p>
          )}
        </div>
        <section
          ref={panel}
          className={'at-sheet at-libinfo' + (own.length ? '' : ' none')}
          aria-label={only?.name ?? (own.length ? count(own.length, 'mod') : 'Selected mod')}
          onKeyDown={(e) => {
            if (e.key !== 'Escape' || !open) return
            setOpen(false)
            if (start) focus(start)
          }}
        >
          {own.length > 0 && (
            <>
              <div className="in">
                <h2 className="t-title">{only?.name ?? count(own.length, 'mod')}</h2>
                <p className="t-small muted">
                  {only
                    ? [only.author, only.category].filter(Boolean).join(', ')
                    : bytes(space(own.flatMap((mod) => mod.versions)))}
                </p>
                <h3 className="t-small">Profiles</h3>
                {profiles.map(({ id, name }) => {
                  const having = own.filter((mod) => mod.used.has(id)).length
                  const full = having === own.length
                  const version = only?.used.get(id)
                  return (
                    <div key={id} className="p">
                      <span className="t-body" title={name}>
                        {name}
                      </span>
                      {only && version && only.versions.length > 1 ? (
                        <button
                          className={
                            'at-tool t-small ver' + (version === only.versions[0] ? '' : ' warning')
                          }
                          title={'Change the version in ' + name}
                          aria-label={`Version in ${name}: ${version.version}`}
                          aria-haspopup="menu"
                          onClick={(e) =>
                            setMenu({
                              at: { anchor: e.currentTarget },
                              label: 'Version in ' + name,
                              items: only.versions.map((v) => ({
                                label: v.version,
                                checked: v === version,
                                go: () => void (v !== version && assign([id], [only.id], v.id)),
                              })),
                            })
                          }
                        >
                          {version.version}
                        </button>
                      ) : (
                        <span className="t-small muted">
                          {only
                            ? version?.version
                            : having > 0 && !full && `${having} of ${own.length}`}
                        </span>
                      )}
                      <button
                        className={(full ? 'at-state' : 'at-use') + ' t-small'}
                        role="switch"
                        aria-checked={full}
                        aria-label={name}
                        title={(full ? 'Remove from ' : 'Add to ') + name}
                        onClick={() => toggle(id, own)}
                      >
                        {full ? 'Added' : 'Add'}
                      </button>
                    </div>
                  )
                })}
                {only && (
                  <>
                    <h3 className="t-small">{only.versions.length > 1 ? 'Versions' : 'Version'}</h3>
                    {only.versions.map((v) => {
                      const having = profiles.filter((p) => only.used.get(p.id) === v)
                      return (
                        <div key={v.id} className="v">
                          <span className="t-strong" title={v.archive?.filename}>
                            {v.version}
                          </span>
                          <span className="t-small muted">{bytes(space([v]))}</span>
                          {only.versions.length > 1 && (
                            <Tool
                              label={'Delete version ' + v.version}
                              off={
                                having.length
                                  ? 'Used in ' +
                                    listed(
                                      having.map((p) => p.name),
                                      6,
                                    )
                                  : undefined
                              }
                              onClick={() =>
                                setDeleting({
                                  title: `Delete ${only.name} ${v.version}?`,
                                  versions: [v],
                                })
                              }
                            >
                              Delete…
                            </Tool>
                          )}
                        </div>
                      )
                    })}
                    <Here mod={only} {...{ profile, plugins, conflicts }} />
                  </>
                )}
              </div>
              <div className="ft">
                {page && <Copy text={page} label="Copy Nexus link" className="at-btn t-strong" />}
                <button
                  className="at-btn t-strong quiet del"
                  disabled={!!usedBy(own)}
                  title={usedBy(own)}
                  onClick={() => askDelete(own)}
                >
                  Delete…
                </button>
              </div>
              <button
                className="close"
                aria-label="Close"
                title="Close"
                onClick={() => {
                  setOpen(false)
                  if (start) focus(start)
                }}
              >
                <Icon name="cross" />
              </button>
            </>
          )}
        </section>
      </div>
      {menu && <Menu {...menu} id="at-libmenu" close={() => setMenu(null)} />}
      {deleting && (
        <Delete {...deleting} erase={erase} close={() => setDeleting(null)}>
          This frees {bytes(space(deleting.versions))}. To use{' '}
          {deleting.versions.length > 1 ? 'them' : 'it'} again, you have to import{' '}
          {deleting.versions.length > 1 ? 'them' : 'it'} again.
        </Delete>
      )}
      {tidying && <CleanUp mods={mods} erase={erase} close={() => setTidying(false)} />}
    </div>
  )
}

const pageOf = (mod: Family) =>
  mod.versions.map((v) => v.archive && nexusPage(v.archive.filename)).find((page) => page)

/** What the mod does in the open profile. */
function Here({
  mod,
  profile,
  plugins,
  conflicts,
}: { mod: Family } & Pick<Shown, 'profile' | 'plugins' | 'conflicts'>) {
  const version = mod.used.get(profile.id)
  if (!version) return null
  const names = (plugins ?? []).filter((p) => p.variantId === version.id).map((p) => p.name)
  const pairs = conflicts.pairs.filter((pair) => pair.mods.includes(version))
  const { winner } = judge(profile.policy)
  const left = pairs.filter((pair) => winner(pair) < 0).length
  if (!names.length && !pairs.length) return null
  return (
    <>
      <h3 className="t-small">In {profile.name}</h3>
      {names.map((name) => (
        <p key={name} className="t-body">
          {name}
        </p>
      ))}
      {pairs.length > 0 && (
        <p className={'t-body' + (left ? ' warn' : '')}>
          {count(pairs.length, 'conflict')}
          {left > 0 && `, ${left} unresolved`}
        </p>
      )}
    </>
  )
}

/** Deletes versions and says why if one of them has to stay. */
type Erase = (versions: Variant[]) => Promise<string>
function useErase(erase: Erase, close: () => void) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function go(versions: Variant[]) {
    setBusy(true)
    const error = await erase(versions)
    setBusy(false)
    setError(error)
    if (!error) close()
  }
  return { busy, error, go }
}

function Delete({
  title,
  versions,
  erase,
  close,
  children,
}: {
  title: string
  versions: Variant[]
  erase: Erase
  close: () => void
  children: ReactNode
}) {
  const { busy, error, go } = useErase(erase, close)
  return (
    <Confirm
      title={title}
      action="Delete"
      busy={busy}
      error={error}
      close={close}
      go={() => void go(versions)}
    >
      {children}
    </Confirm>
  )
}

function CleanUp({ mods, erase, close }: { mods: Family[]; erase: Erase; close: () => void }) {
  const { busy, error, go } = useErase(erase, close)
  const groups = [
    { label: 'Older versions', versions: mods.flatMap(spare) },
    {
      label: 'In no profile',
      versions: mods.filter((mod) => !mod.used.size).flatMap((mod) => mod.versions),
    },
  ].filter(({ versions }) => versions.length)
  const [on, setOn] = useState(() => new Set(mods.flatMap(spare).map((v) => v.id)))
  const chosen = groups.flatMap(({ versions }) => versions).filter((v) => on.has(v.id))
  return (
    <Dialog title="Clean up" className="at-prof at-clean" locked={busy} close={close}>
      <div className="list">
        {groups.map(({ label, versions }) => [
          <h3 key={label} className="t-small">
            {label}
          </h3>,
          ...[...versions]
            .sort((a, b) => space([b]) - space([a]))
            .map((v) => (
              <button
                key={v.id}
                className="pickrow"
                role="checkbox"
                aria-checked={on.has(v.id)}
                disabled={busy}
                onClick={() => {
                  const next = new Set(on)
                  if (!next.delete(v.id)) next.add(v.id)
                  setOn(next)
                }}
              >
                <span className="tick">{on.has(v.id) && <Icon name="check" />}</span>
                <span className="t-strong">{v.name}</span>
                <span className="t-small muted">{v.version}</span>
                <span className="t-small muted">{bytes(space([v]))}</span>
              </button>
            )),
        ])}
      </div>
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        <button className="at-btn t-strong cancel" disabled={busy} onClick={close}>
          Cancel
        </button>
        <button
          className="at-btn t-strong primary"
          disabled={busy || !chosen.length}
          onClick={() => void go(chosen)}
        >
          {chosen.length ? `Delete ${chosen.length}, ${bytes(space(chosen))}` : 'Delete'}
        </button>
      </footer>
    </Dialog>
  )
}
