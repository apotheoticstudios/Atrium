import { useEffect, useMemo, useRef, useState, type MouseEvent } from 'react'
import type { SetMod } from '../collections'
import { Arrow } from '../icons'
import type { Profile, Row, Variant } from '../types'
import { described } from './BrowseCollections'
import { isLive, reader, restored, type Has, type Mod, type Own, type Shelf } from './collect'
import { Bar, menuAt, type Item, type MenuAt } from './Dialog'
import { Running } from './Downloads'
import { failure } from './failure'
import { hint } from './Hint'
import { Links, mismatch } from './InstallCollection'
import { listed, ModTable, type ModLine } from './ModTable'
import type { Nexus } from './nexus'
import { Tool } from './Toolbar'
import { count } from './words'

/** What needs the person comes first. */
const ORDER = ['missing', 'changed', 'going', 'optional', 'on'] as const
type Kind = (typeof ORDER)[number]
const GOES: Partial<Record<Mod['is'], string>> = { busy: 'Installing', loads: 'Downloading' }
const HAS: Record<Exclude<Has, 'other'>, string> = {
  on: 'Active',
  off: 'Disabled',
  none: 'Removed',
}

export function CollectionPage({
  own,
  place,
  shelf,
  nexus,
  variants,
  runtime,
  edit,
  open,
  choices,
  menu,
  read,
  notes,
  remove,
  rare,
  back,
}: {
  own: Own
  /** The profile that it is looked at in, if one has it. */
  place: Profile | undefined
  shelf: Shelf
  nexus: Nexus
  variants: Map<string, Variant>
  /** The version of Skyrim here. */
  runtime: string | null | undefined
  /** Changes the mods of profiles. */
  edit: (profileIds: string[], turn: (rows: Row[]) => Row[]) => Promise<void>
  /** Opens its page on Nexus Mods. */
  open: () => void
  /** What can be done with one of its mods. */
  choices: (mod: Mod) => Item[]
  menu: (at: MenuAt, label: string, items: (Item | null)[]) => void
  read: () => void
  notes: () => void
  remove: () => void
  /** Whatever else there is to do with it. */
  rare: () => (Item | null)[]
  back: () => void
}) {
  const { name, author, revision, here, plan, run, slug } = own
  const live = isLive(own)
  const mods = shelf.mods(own)
  const set = shelf.about(own)
  const top = useRef<HTMLButtonElement>(null)
  useEffect(() => top.current?.focus(), [])
  const going = useRef(back)
  going.current = back
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      const escape = e.key === 'Escape'
      if (!escape && !(e.altKey && e.key === 'ArrowLeft')) return
      const at = e.target as Element
      if (e.defaultPrevented || document.querySelector('dialog[open]')) return
      // A note takes this key for itself, and a search is cleared by it.
      if (escape && (at.closest?.('.at-note') || (at as HTMLInputElement).value)) return
      e.preventDefault()
      going.current()
    }
    document.addEventListener('keydown', press)
    return () => document.removeEventListener('keydown', press)
  }, [])

  /** What the page on Nexus Mods lists, until the file of the collection is here. */
  const [coming, setComing] = useState<SetMod[]>()
  const [missed, setMissed] = useState('')
  useEffect(() => {
    if (here || !slug) return
    let wanted = true
    shelf.details(slug, revision).then(
      ({ mods }) => wanted && setComing(mods),
      (err) => wanted && setMissed(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [here, slug, revision, shelf.details])

  const has = useMemo(() => place && !live && reader(place, variants), [place, live, variants])
  const put = (mods: Mod[]) => void edit([place!.id], (rows) => restored(rows, mods, variants))
  const items = (mod: Mod, e: MouseEvent<HTMLElement>) => {
    e.preventDefault()
    const row = e.currentTarget
    const at = e.type === 'click' ? { clientX: 0, clientY: 0 } : e
    menu(menuAt(at, row, row.querySelector('button') ?? row), mod.name, choices(mod))
  }
  /** Where a mod belongs, and how it looks there. */
  function line(mod: Mod): [Kind, Omit<ModLine, 'key' | 'name' | 'version'>] {
    const { is, versions, version, optional } = mod
    if (is === 'failed' || is === 'yours') {
      const said = is === 'yours' ? mod.instructions || 'Only another website has it.' : undefined
      const [word, tone] = mod.error ? (['Failed', 'bad'] as const) : (['Missing', 'warn'] as const)
      return ['missing', { word, tone, why: mod.error ?? said, step: shelf.step(own, mod) }]
    }
    if (is === 'left') {
      const label = mod.state === 'missing' ? 'Install' : 'Add'
      const step = { label, go: () => void shelf.want(own, mod, true) }
      const word = optional ? 'Optional' : 'Left out'
      return ['optional', { word, tone: 'muted', step: here!.profiles.length ? step : undefined }]
    }
    if (is !== 'done') {
      const word = GOES[is] ?? (live ? 'Waiting' : 'Not installed')
      return ['going', { word, tone: 'muted' }]
    }
    if (!has || !versions.length) return ['on', { word: 'Installed', tone: 'muted' }]
    const { is: now, version: other } = has(mod)
    if (now === 'on') return ['on', { word: HAS.on, tone: 'muted' }]
    const label = { off: 'Enable', none: 'Add', other: 'Use ' + (version || 'its version') }[now]
    const word = now === 'other' ? other || 'Another version' : HAS[now]
    return ['changed', { word, tone: '', step: { label, go: () => put([mod]) } }]
  }
  const lines = (mods ?? []).map((mod) => {
    const [kind, rest] = line(mod)
    const { at: key, name, version, bytes, optional } = mod
    const menu = (e: MouseEvent<HTMLElement>) => items(mod, e)
    return { key, name, version, bytes, optional, menu, kind, mod, ...rest }
  })
  lines.sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind))
  const changed = lines.filter(({ kind }) => kind === 'changed')
  const tabs: [string, ModLine[]][] = mods
    ? [
        ['All', lines],
        ['Missing', lines.filter(({ kind }) => kind === 'missing')],
        ['Changed', changed],
        ['Optional', lines.filter(({ optional }) => optional)],
      ]
    : [['All', listed(coming ?? [], () => false, 'Waiting')]]

  const left = shelf.left(own)
  const files = new Set(
    mods?.map(({ origin }) =>
      origin.type === 'nexus' ? `${origin.modId}-${origin.fileId}` : undefined,
    ),
  )
  const loads = nexus.loads?.filter(
    (load) =>
      load.state === 'running' &&
      (load.collection
        ? load.collection.slug.toLowerCase() === own.key
        : files.has(`${load.modId}-${load.fileId}`)),
  )
  const next = shelf.next(own)
  const there = shelf.newer(own)
  const profiles = here?.profiles.length ?? 0
  const size = here?.mods ?? coming?.length ?? set?.mods
  const about = [
    author,
    revision && 'revision ' + revision,
    profiles && 'in ' + (place?.name ?? count(profiles, 'profile')),
    place && profiles > 1 && `also in ${count(profiles - 1, 'other profile')}`,
  ]
  const from = (type: Mod['origin']['type']) => mods?.filter((m) => m.origin.type === type).length
  const facts = [
    size !== undefined && count(size, 'mod'),
    from('page') && `${from('page')!.toLocaleString('en-US')} from other websites`,
    from('bundled') && `${from('bundled')!.toLocaleString('en-US')} inside the collection`,
    here?.pluginRules && 'rules for LOOT',
  ]
  const said = useMemo(() => described(here?.info.description ?? '').join(' '), [here])
  const warning = mismatch(here?.info.gameVersions ?? [], runtime)
  const picture = set?.picture ?? set?.thumbnail
  const remarks = plan?.notes.length ?? 0
  return (
    <section className="at-colpage" aria-label={name}>
      <header>
        <button
          ref={top}
          className="at-btn t-strong bk"
          {...hint('Back to the collections (Alt+Left)')}
          onClick={back}
        >
          <Arrow />
          <span>Back</span>
        </button>
        {picture && <img src={picture} alt="" referrerPolicy="no-referrer" />}
        <div className="who">
          <h2 className="t-title">{name}</h2>
          <p className="t-small muted">{about.filter(Boolean).join(', ')}</p>
          {said && (
            <button className="say t-body" {...hint('Read all of it')} onClick={read}>
              {said}
            </button>
          )}
          <p className="t-small muted">{facts.filter(Boolean).join(', ')}</p>
          {warning && <p className="t-small warn">{warning}</p>}
          {there && !live && (
            <p className="t-small">
              Revision {there.set.revision} is on Nexus Mods. You see what changes before it starts.
            </p>
          )}
        </div>
        <div className="ft">
          <button
            className="at-btn t-strong primary"
            disabled={!!next.off}
            {...hint(next.off ?? next.title)}
            onClick={next.go}
          >
            {next.label}
          </button>
          {remarks > 0 && !live && (
            <button className="at-btn t-strong" onClick={notes}>
              {count(remarks, 'note')}
            </button>
          )}
          {slug && (
            <button className="at-btn t-strong" {...hint('Open in the browser')} onClick={open}>
              Nexus page
            </button>
          )}
          <button className="at-btn t-strong" onClick={remove}>
            {live ? 'Stop installing' : 'Remove'}
          </button>
          <button
            className="at-btn t-strong quiet"
            aria-haspopup="menu"
            onClick={(e) => menu({ anchor: e.currentTarget }, 'More', rare())}
          >
            More
          </button>
        </div>
      </header>
      {live && (
        <div className="far">
          <Bar
            stage={shelf.state(own)}
            done={run?.done.length ?? here?.installed ?? 0}
            total={here?.wanted ?? 0}
            cancellable
          />
          {run?.problem && (
            <p className="t-small bad" role="alert">
              {run.problem.message}
            </p>
          )}
          {shelf.free && left > 0 && run?.mode === 'running' && (
            <>
              <p className="t-small" role="status">
                {count(left, 'page')} left. Press the download button on each one.
              </p>
              {nexus.arrives === false && <Links nexus={nexus} />}
            </>
          )}
          {loads?.slice(0, 3).map((load) => (
            <Running key={load.id} nexus={nexus} load={load} />
          ))}
        </div>
      )}
      <ModTable
        label={'Mods of ' + name}
        column={place ? 'In this profile' : 'Status'}
        tabs={tabs}
        none={mods || coming ? undefined : missed}
      >
        {changed.length > 1 && (
          <>
            <hr />
            <Tool
              title="Go back to what the collection has"
              onClick={() => put(changed.map(({ mod }) => mod))}
            >
              Undo all
            </Tool>
          </>
        )}
      </ModTable>
    </section>
  )
}
