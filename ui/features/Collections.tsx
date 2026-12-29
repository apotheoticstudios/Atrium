import {
  memo,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import type { Collection, CollectionsApi, Member } from '../collections'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Row, Target, Workspace } from '../types'
import { AddCollection, Remarks, Remove, Share, Stand, UseCollection } from './CollectionDialogs'
import {
  linkOf,
  loadOf,
  pageOf,
  reader,
  related,
  restored,
  wantedOf,
  type Chosen,
  type Collections as Shelf,
  type Has,
} from './collect'
import { Bar, Dialog, Menu, menuAt, type Item, type MenuAt } from './Dialog'
import { Download, Get, Running } from './Downloads'
import { Empty } from './Empty'
import { failure } from './failure'
import { hint } from './Hint'
import { Copy } from './ModDetails'
import type { Shown } from './Mods'
import { isOpen, type Nexus } from './nexus'
import type { Note } from './Notice'
import { Tool } from './Toolbar'
import { count, list as listed } from './words'

type Mod = Member & { at: number; has: Has | undefined; now?: Row }
type Asked =
  | { kind: 'add' | 'share' }
  | { kind: 'use' | 'remove' | 'read'; own: Collection; profile?: string }
  | { kind: 'stand'; own: Collection; mod: Mod }

export type CollectionsProps = Shown & {
  shelf: Shelf
  desk: Desk
  api: CollectionsApi
  library: LibraryApi
  nexus: Nexus
  /** The version of Skyrim here. */
  runtime: string | null | undefined
  /** Changes the mods of profiles. */
  edit: (profileIds: string[], turn: (rows: Row[]) => Row[]) => Promise<void>
  save: () => Promise<Target>
  /** Saves everything and answers with it. */
  reload: () => Promise<Workspace>
  load: (workspace: Workspace) => void
  /** Imports files as ordinary mods. */
  receive: (offers: Offer[]) => void
  tell: (note: Note) => void
}

export function Collections(props: CollectionsProps) {
  const { shelf, desk, api, library, nexus, data, profile, variants, edit, tell } = props
  const { all, members, chosen, choose, work, remarks, newest } = shelf
  const [open, setOpen] = useState(false)
  const [asked, setAsked] = useState<Asked>()
  const [menu, setMenu] = useState<{ at: MenuAt; label: string; items: (Item | null)[] }>()
  const cards = useRef<HTMLDivElement>(null)
  const profiles = useMemo(
    () => [profile, ...data.profiles.filter((p) => p.id !== profile.id)],
    [data.profiles, profile],
  )
  /** The mods of a collection, and how a profile has each one. */
  const modsOf = useMemo(() => {
    const readers = new Map(profiles.map((p) => [p.id, reader(p, variants)]))
    return (id: string, profileId: string | undefined) =>
      members.get(id)?.map((mod, at): Mod => {
        const read = profileId && mod.state === 'installed' ? readers.get(profileId) : undefined
        const { has, row } = read?.(mod) ?? {}
        return { ...mod, at, has, now: row }
      })
  }, [members, profiles, variants])
  const groups = useMemo(() => {
    const free = { id: undefined, name: 'Not in a profile' }
    return [...profiles.map(({ id, name }) => ({ id, name })), free]
      .map(({ id, name }) => ({
        ...{ id, name },
        all: (all ?? [])
          .filter((c) => (id ? c.profiles.includes(id) : !c.profiles.length))
          .map((own) => ({ own, mods: modsOf(own.id, id) })),
      }))
      .filter(({ all }) => all.length)
  }, [all, profiles, modsOf])

  // The one that was open can be gone, or in other profiles now.
  const shown = groups.flatMap(({ id, all }) => all.map(({ own, mods }) => ({ id, own, mods })))
  const at =
    shown.find(({ id, own }) => own.id === chosen?.id && id === chosen.profile) ??
    shown.find(({ own }) => own.id === chosen?.id) ??
    shown[0]
  // The hook only reads the mods of the one that is chosen.
  const [id, place] = [at?.own.id, at?.id]
  useEffect(() => {
    if (id && (id !== chosen?.id || place !== chosen.profile)) choose({ id, profile: place })
  }, [id, place, chosen])

  if (!all && shelf.failed)
    return (
      <Empty text={shelf.failed}>
        <button className="at-btn t-strong primary" onClick={shelf.again}>
          Try again
        </button>
      </Empty>
    )
  const pick = (next: Chosen) => {
    choose(next)
    setOpen(true)
  }
  const focus = () =>
    requestAnimationFrame(() =>
      (
        cards.current?.querySelector<HTMLElement>('[aria-pressed=true]') ??
        cards.current?.querySelector<HTMLElement>('.primary')
      )?.focus(),
    )
  const coming = nexus.loads?.filter((load) => load.collection && isOpen(load)) ?? []
  const nothing = profile.rows.some((row) => row.enabled)
    ? undefined
    : 'No mod of this profile is active'

  return (
    <div className={'at-lib at-coll' + (open && at ? ' open' : '')}>
      <div className="cols">
        <div className="left" ref={cards} aria-busy={!all}>
          <div className="head">
            <button
              className="at-tool t-small primary"
              disabled={!!work}
              onClick={() => setAsked({ kind: 'add' })}
            >
              Add collection
            </button>
            <Tool
              title={`Save ${profile.name} as a collection for others`}
              off={nothing}
              onClick={() => setAsked({ kind: 'share' })}
            >
              Export
            </Tool>
          </div>
          {coming.map((load) => (
            <Running key={load.id} nexus={nexus} load={load} />
          ))}
          {work && !work.id && !asked && <Working work={work} stop={shelf.stop} />}
          <div className="at-shelf">
            {groups.map(({ id, name, all }) => (
              <section key={id ?? ''} aria-label={name}>
                <h2 className="t-strong">{name}</h2>
                <div className="row">
                  {all.map(({ own, mods }) => {
                    const custom = mods && changed(mods).length > 0
                    const here = mods?.filter((mod) => mod.has && mod.has !== 'none').length
                    return (
                      <button
                        key={own.id}
                        className="card at-sheet"
                        aria-pressed={at?.own === own && at.id === id}
                        onClick={() => pick({ id: own.id, profile: id })}
                        onContextMenu={(e) => {
                          e.preventDefault()
                          pick({ id: own.id, profile: id })
                          const page = pageOf(own)
                          setMenu({
                            at: menuAt(e, e.currentTarget, e.currentTarget),
                            label: own.info.name,
                            items: [
                              {
                                label: 'Copy Nexus link',
                                disabled: !page,
                                title: page ?? 'It does not come from Nexus Mods.',
                                go: () => void navigator.clipboard.writeText(page!),
                              },
                              {
                                label: 'Use in another profile',
                                disabled: !own.installed,
                                title: own.installed ? undefined : NONE,
                                go: () => setAsked({ kind: 'use', own }),
                              },
                              null,
                              { label: 'Remove', go: () => setAsked({ kind: 'remove', own }) },
                            ],
                          })
                        }}
                      >
                        <span className="name t-strong" data-hint={own.info.name}>
                          {own.info.name}
                        </span>
                        {custom && (
                          <span className="tag t-small" data-hint={why(mods)}>
                            Custom
                          </span>
                        )}
                        <span className="au t-small muted">
                          {own.info.author}
                          {own.revision &&
                            shelf.all!.some((c) => c !== own && related(c, own)) &&
                            ', revision ' + own.revision}
                        </span>
                        <span className="st t-small muted">
                          {id
                            ? count(here ?? own.installed, 'mod')
                            : `${own.installed} of ${count(own.mods, 'mod')}`}
                        </span>
                      </button>
                    )
                  })}
                </div>
              </section>
            ))}
          </div>
        </div>
        {all && !all.length && <p className="at-none t-body">No collections yet.</p>}
        {at && (
          <Panel
            {...props}
            key={at.own.id + at.id}
            own={at.own}
            mods={at.mods}
            profile={profiles.find((p) => p.id === at.id)}
            newer={{
              here: all!
                .filter((c) => related(c, at.own) && (c.revision ?? 0) > (at.own.revision ?? 0))
                .sort((a, b) => b.revision! - a.revision!)[0],
              there: newest.get(at.own.slug ?? '') ?? 0,
            }}
            ask={setAsked}
            menu={setMenu}
            close={() => {
              setOpen(false)
              focus()
            }}
          />
        )}
      </div>
      {menu && <Menu {...menu} id="at-colmenu" close={() => setMenu(undefined)} />}
      {asked?.kind === 'add' && (
        <AddCollection
          {...{ shelf, library, nexus }}
          receive={props.receive}
          close={() => {
            setAsked(undefined)
            focus()
          }}
        />
      )}
      {asked?.kind === 'share' && (
        <Share
          {...{ api, profile, variants }}
          save={props.save}
          close={(said) => {
            setAsked(undefined)
            if (!said) return
            if (said.length) shelf.setRemarks({ title: 'Exported', all: said })
            else tell({ kind: 'check', title: 'Exported', text: 'The collection is saved.' })
          }}
        />
      )}
      {asked?.kind === 'use' && (
        <UseCollection
          {...{ desk, profiles }}
          all={all!}
          own={asked.own}
          start={asked.profile}
          mods={(profileId) => modsOf(asked.own.id, profileId)}
          reload={props.reload}
          close={(used, profileId) => {
            setAsked(undefined)
            if (used) {
              props.load(used.workspace)
              choose({ id: asked.own.id, profile: profileId })
              if (used.notes.length)
                shelf.setRemarks({ title: 'What is different', all: used.notes })
            }
            focus()
          }}
        />
      )}
      {asked?.kind === 'stand' && (
        <Stand
          {...{ desk, variants }}
          own={asked.own}
          mod={asked.mod}
          close={(done) => {
            setAsked(undefined)
            if (done) shelf.again()
          }}
        />
      )}
      {asked?.kind === 'remove' && (
        <Remove
          {...{ desk }}
          own={asked.own}
          close={(done) => {
            setAsked(undefined)
            if (done) {
              setOpen(false)
              shelf.again()
            }
            focus()
          }}
        />
      )}
      {asked?.kind === 'read' && (
        <Dialog title={asked.own.info.name} className="at-read" close={() => setAsked(undefined)}>
          <div className="list" tabIndex={0}>
            <p className="t-body">{asked.own.info.description}</p>
            {asked.own.info.installInstructions && (
              <>
                <h3 className="t-small muted">Instructions</h3>
                <p className="t-body">{asked.own.info.installInstructions}</p>
              </>
            )}
          </div>
          <footer>
            <button className="at-btn t-strong primary" onClick={() => setAsked(undefined)}>
              Done
            </button>
          </footer>
        </Dialog>
      )}
      {remarks && !asked && <Remarks {...remarks} close={() => shelf.setRemarks(undefined)} />}
    </div>
  )

  /** What makes a profile different from the collection. */
  function why(mods: Mod[]) {
    const n = (has: Has) => changed(mods).filter((mod) => mod.has === has).length
    const parts: [number, string][] = [
      [n('none'), 'not in the profile'],
      [n('other'), 'in another version'],
      [n('off'), 'disabled'],
    ]
    return listed(parts.filter(([n]) => n).map((part) => part.join(' ')))
  }
}
const NONE = 'Install its mods first'
const changed = (mods: Mod[]) =>
  mods.filter(({ has, optional }) => has && has !== 'on' && !(has === 'none' && optional))

const Working = ({ work, stop }: { work: NonNullable<Shelf['work']>; stop: () => void }) => (
  <div className="now">
    <Bar
      stage={work.total > 1 ? `${work.done + 1} of ${work.total}, ${work.name}` : work.name}
      done={work.done + work.part}
      total={work.total}
      cancellable
    />
    <button className="at-btn t-strong" disabled={work.stopping} onClick={stop}>
      Cancel
    </button>
  </div>
)

function Panel({
  own,
  mods,
  profile,
  newer,
  shelf,
  library,
  nexus,
  variants,
  runtime,
  edit,
  tell,
  ask,
  menu,
  close,
}: Omit<CollectionsProps, 'profile'> & {
  own: Collection
  mods: Mod[] | undefined
  /** The one that has the collection. */
  profile: Profile | undefined
  /** The newest revision in the library, and its number on Nexus Mods. */
  newer: { here: Collection | undefined; there: number }
  ask: (asked: Asked) => void
  menu: (menu: { at: MenuAt; label: string; items: (Item | null)[] }) => void
  close: () => void
}) {
  const { id, info, revision, slug } = own
  const { errors, walk, setWalk } = shelf
  const work = shelf.work?.id === id ? shelf.work : undefined
  const busy = !!shelf.work
  const text = useRef<HTMLParagraphElement>(null)
  const of = (keep: (mod: Mod) => boolean) => mods?.filter(keep) ?? []
  const missing = of((mod) => mod.state === 'missing' && !mod.optional)
  const ready = of((mod) => mod.state === 'ready' && !mod.optional)
  const other = changed(mods ?? [])
  const optional = of((mod) => mod.optional && (mod.state !== 'installed' || mod.has === 'none'))
  const rest = new Set([...missing, ...ready, ...other, ...optional])
  const fine = of((mod) => !rest.has(mod))
  const free = nexus.account && !nexus.account.premium
  const waits = missing.filter((mod) => {
    const wanted = wantedOf(mod)
    return wanted && !loadOf(nexus.loads, wanted)
  })
  const walking = walk?.id === id
  /** One mod can have several files. What is said about its page belongs to the first. */
  const pages = new Map<number, number>()
  for (const mod of [...missing, ...optional]) {
    const wanted = wantedOf(mod)
    if (wanted && !pages.has(wanted.id)) pages.set(wanted.id, mod.at)
  }

  function file(mod: Mod) {
    library.choose().then(
      (offers) => void (offers[0] && shelf.install(id, [mod.at], offers[0])),
      (err) => tell({ kind: 'cross', title: 'Can’t use this file', text: failure(err).message }),
    )
  }
  const put = (some: Mod[]) => void edit([profile!.id], (rows) => restored(rows, some, variants))
  function more(e: { clientX: number; clientY: number }, row: HTMLElement, mod: Mod) {
    const address = 'address' in mod.origin ? mod.origin.address : undefined
    menu({
      at: menuAt(e, row, row.querySelector<HTMLElement>('button') ?? row),
      label: mod.name,
      items: [
        { label: 'Install from a file', disabled: busy, go: () => file(mod) },
        {
          label: 'Use a mod from the library',
          disabled: busy || !variants.size,
          go: () => ask({ kind: 'stand', own, mod }),
        },
        {
          label: 'Copy address',
          disabled: !address,
          title: address ?? 'The collection does not say where it is from.',
          go: () => void navigator.clipboard.writeText(address!),
        },
      ],
    })
  }
  const press = (label: string, mod: Mod, go: () => void, title?: string) => (
    <button
      className="at-use t-small"
      aria-label={`${label} ${mod.name}`}
      disabled={busy}
      {...hint(title)}
      onClick={go}
    >
      {label}
    </button>
  )
  function act(mod: Mod) {
    if (mod.state === 'ready') return press('Install', mod, () => void shelf.install(id, [mod.at]))
    const wanted = wantedOf(mod)
    if (mod.state === 'missing')
      return wanted && nexus.api ? (
        <Get nexus={nexus} wanted={wanted} label="Get" said={mod.name} />
      ) : (
        press('Choose', mod, () => file(mod), 'Choose the file that you downloaded')
      )
    return mod.has === 'off'
      ? press('Enable', mod, () => put([mod]))
      : mod.has === 'other'
        ? press('Use ' + mod.version, mod, () => put([mod]))
        : press('Add', mod, () => put([mod]), 'Add to ' + profile!.name)
  }
  const line = (mod: Mod, middle = mod.version) => {
    const error = errors.get(id + ' ' + mod.at)
    const page = pages.get(wantedOf(mod)?.id ?? 0) === mod.at ? wantedOf(mod)!.id : undefined
    return (
      <div
        key={mod.at}
        className="m"
        onContextMenu={(e) => {
          e.preventDefault()
          more(e, e.currentTarget, mod)
        }}
      >
        <div className="p">
          <span className="t-body" data-hint={mod.name}>
            {mod.name}
          </span>
          <span className="t-small muted" data-hint={middle}>
            {middle}
          </span>
          {act(mod)}
        </div>
        {error && (
          <p className="t-small bad" role="alert">
            {error}
          </p>
        )}
        {mod.state === 'missing' && mod.instructions && (
          <p className="t-small muted say" data-hint={mod.instructions}>
            {mod.instructions}
          </p>
        )}
        {page !== undefined && <Download nexus={nexus} id={page} offer={() => file(mod)} />}
      </div>
    )
  }
  const section = (title: string, some: Mod[], draw: (mod: Mod) => ReactNode, side?: ReactNode) =>
    some.length > 0 && (
      <section aria-label={title}>
        <h3 className={'t-small' + (side ? ' also' : '')}>
          <span>
            {title} {some.length.toLocaleString('en-US')}
          </span>
          {side}
        </h3>
        {some.map(draw)}
      </section>
    )
  // The progress of an installation draws this page again and again, and there can be thousands.
  const { loads, account, links, failed, sent } = nexus
  const lists = useMemo(
    () => (
      <>
        {section(
          'Missing',
          missing,
          (mod) => line(mod),
          walking ? (
            <Tool onClick={() => setWalk(undefined)}>Stop</Tool>
          ) : waits.length > 1 && nexus.account && (!free || nexus.links) ? (
            <Tool
              title={free ? 'Opens their pages one after another' : undefined}
              onClick={() => {
                if (free) setWalk({ id, at: -1 })
                else waits.forEach((mod) => void nexus.get(wantedOf(mod)!))
              }}
            >
              Get all
            </Tool>
          ) : undefined,
        )}
        {section('Not installed', ready, (mod) => line(mod))}
        {section(
          'Changed',
          other,
          (mod) =>
            line(
              mod,
              mod.has === 'off'
                ? 'Disabled'
                : mod.has === 'other'
                  ? variants.get(mod.now!.variantId)?.version
                  : 'Not in the profile',
            ),
          other.length > 1 ? (
            <Tool title="Go back to what the collection has" onClick={() => put(other)}>
              Undo all
            </Tool>
          ) : undefined,
        )}
        {section('Optional', optional, (mod) => line(mod))}
        {section('Mods', fine, (mod) => (
          <Fine key={mod.at} name={mod.name} version={mod.version} />
        ))}
      </>
    ),
    [mods, profile, variants, errors, busy, walking, loads, account, links, failed, sent],
  )
  const about = [info.author, revision && 'revision ' + revision, profile && 'on ' + profile.name]
  // They have a fourth number, which is always 0.
  const versions = info.gameVersions.map((v) => v.replace(/^(\d+\.\d+\.\d+)\.0$/, '$1'))
  const update = newer.here
    ? { revision: newer.here.revision!, text: 'in the library' }
    : newer.there > (revision ?? 0) && revision
      ? { revision: newer.there, text: 'on Nexus Mods' }
      : undefined
  const loading =
    update &&
    nexus.loads?.some((load) => {
      const { collection: c } = load
      return isOpen(load) && c?.slug === slug && c?.revision === newer.there
    })
  return (
    <section
      className="at-sheet at-libinfo"
      aria-label={info.name + (profile ? ' on ' + profile.name : '')}
      onKeyDown={(e: KeyboardEvent) => {
        if (e.key === 'Escape') close()
      }}
    >
      <div className="in" aria-busy={!mods}>
        <h2 className="t-title">{info.name}</h2>
        <p className="t-small muted">{about.filter(Boolean).join(', ')}</p>
        {info.description && (
          <p ref={text} className="t-body about">
            {info.description}
          </p>
        )}
        {(info.installInstructions || info.description.length > 160) && (
          <Tool className="bare" onClick={() => ask({ kind: 'read', own })}>
            {info.installInstructions ? 'Read the instructions' : 'Read all'}
          </Tool>
        )}
        {runtime && versions.length > 0 && !versions.includes(runtime) && (
          <p className="t-small warn">
            Made for Skyrim {listed(versions)}. You have {runtime}.
          </p>
        )}
        {update && (profile || !newer.here) && (
          <div className="p news">
            <span className="t-body">
              Revision {update.revision} is {update.text}
            </span>
            <button
              className="at-use t-small"
              disabled={busy || (!newer.here && loading)}
              onClick={() =>
                newer.here
                  ? newer.here.installed
                    ? ask({ kind: 'use', own: newer.here, profile: profile!.id })
                    : shelf.choose({ id: newer.here.id })
                  : void nexus.act({ type: 'openLink', link: linkOf(slug!, newer.there) })
              }
            >
              {newer.here ? (newer.here.installed ? 'Update' : 'Show') : 'Get'}
            </button>
          </div>
        )}
        {lists}
      </div>
      <div className="ft">
        {work ? (
          <Working work={work} stop={shelf.stop} />
        ) : (
          <>
            {ready.length > 0 ? (
              <button
                className="at-btn t-strong primary"
                disabled={busy}
                onClick={() =>
                  void shelf.install(
                    id,
                    ready.map((mod) => mod.at),
                  )
                }
              >
                {ready.length > 1 ? 'Install all' : 'Install'}
              </button>
            ) : (
              (!profile || other.some((mod) => mod.has === 'none')) && (
                <button
                  className="at-btn t-strong primary"
                  disabled={busy || !own.installed}
                  {...hint(
                    !own.installed
                      ? NONE
                      : profile
                        ? 'Adds what was installed since. Your own changes stay'
                        : undefined,
                  )}
                  onClick={() => ask({ kind: 'use', own, profile: profile?.id })}
                >
                  {profile ? 'Update profile' : 'Use in a profile'}
                </button>
              )
            )}
            {slug && <Copy text={pageOf(own)!} label="Copy link" className="at-btn t-strong" />}
            <button
              className="at-btn t-strong quiet del"
              disabled={busy}
              onClick={() => ask({ kind: 'remove', own })}
            >
              Remove
            </button>
          </>
        )}
      </div>
      <button className="close" aria-label="Close" data-hint="Close" onClick={close}>
        <Icon name="cross" />
      </button>
    </section>
  )
}
/** There can be thousands of these. */
const Fine = memo(function Fine({ name, version }: { name: string; version: string }) {
  return (
    <div className="p on">
      <span className="t-body" data-hint={name}>
        {name}
      </span>
      <span className="t-small muted">{version}</span>
    </div>
  )
})
