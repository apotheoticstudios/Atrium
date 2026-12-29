import { memo, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react'
import type { CollectionsApi, Remark } from '../collections'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Row, Target } from '../types'
import { described } from './BrowseCollections'
import { AddCollection, Remarks, Remove, Share, Stand } from './CollectionDialogs'
import {
  isLive,
  pageOf,
  reader,
  restored,
  type Has,
  type Mod,
  type Own,
  type Shelf,
  type Step,
} from './collect'
import { Bar, Dialog, Menu, menuAt, type Item, type MenuAt } from './Dialog'
import { Running } from './Downloads'
import { Empty } from './Empty'
import { hint } from './Hint'
import { Links, mismatch } from './InstallCollection'
import type { Shown } from './Mods'
import type { Nexus } from './nexus'
import type { Note } from './Notice'
import { below, Tool } from './Toolbar'
import { count, list as listed } from './words'

type Dialogs =
  | { kind: 'add' | 'share' }
  | { kind: 'remove' | 'read' | 'notes'; own: Own }
  | { kind: 'stand'; own: Own; mod: Mod }
type Opened = { at: MenuAt; label: string; items: (Item | null)[] }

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
  /** Imports files as ordinary mods. */
  receive: (offers: Offer[]) => void
  /** Opens the collections in Browse. */
  browse: () => void
  tell: (note: Note) => void
}

export function Collections(props: CollectionsProps) {
  const { shelf, desk, api, library, data, profile, variants, tell } = props
  const { list, at } = shelf
  /** Whether a small window shows the panel. */
  const [open, setOpen] = useState(false)
  const [dialog, setDialog] = useState<Dialogs>()
  const [menu, setMenu] = useState<Opened>()
  const [said, setSaid] = useState<Remark[]>()
  const cards = useRef<HTMLDivElement>(null)

  if (!list && shelf.failed)
    return (
      <Empty text={shelf.failed}>
        <button className="at-btn t-strong primary" onClick={shelf.again}>
          Try again
        </button>
      </Empty>
    )
  const focus = () =>
    requestAnimationFrame(() =>
      (
        cards.current?.querySelector<HTMLElement>('[aria-pressed=true]') ??
        cards.current?.querySelector<HTMLElement>('.at-tool, .at-btn')
      )?.focus(),
    )
  const close = () => {
    setDialog(undefined)
    focus()
  }
  const pick = (own: Own) => {
    shelf.choose(own.key)
    setOpen(true)
  }
  /** The profile that a collection is looked at in: the open one, if it has it. */
  const placeOf = ({ here }: Own) =>
    here?.profiles.includes(profile.id)
      ? profile
      : data.profiles.find(({ id }) => here?.profiles.includes(id))

  /** Whatever is rarely needed. */
  function rare(own: Own): (Item | null)[] {
    const { here, slug, plan, name } = own
    const place = placeOf(own)
    const mine = place && different(shelf.mods(own) ?? [], reader(place, variants))
    return [
      ...(here
        ? [
            {
              label: 'Use in another profile',
              disabled: isLive(own),
              title: isLive(own) ? 'Wait until it is installed' : undefined,
              go: () => shelf.ask({ name, own }),
            },
          ]
        : []),
      ...(mine?.length
        ? [
            {
              label: 'Undo my changes in ' + place!.name,
              title: 'Gives its mods back the version and place that the collection has',
              go: () => void props.edit([place!.id], (rows) => restored(rows, mine, variants)),
            },
          ]
        : []),
      ...(here && (here.info.description || here.info.installInstructions)
        ? [{ label: 'Read the description', go: () => setDialog({ kind: 'read', own }) }]
        : []),
      ...(plan?.notes.length
        ? [{ label: 'Read the notes', go: () => setDialog({ kind: 'notes', own }) }]
        : []),
      ...(slug
        ? [
            {
              label: 'Open on Nexus Mods',
              go: () => void api.open({ type: 'collection', slug }).catch(() => undefined),
            },
            {
              label: 'Copy link',
              title: pageOf(slug),
              go: () => void navigator.clipboard.writeText(pageOf(slug)),
            },
          ]
        : []),
      null,
      {
        label: isLive(own) ? 'Cancel the installation' : 'Remove',
        go: () => setDialog({ kind: 'remove', own }),
      },
    ]
  }
  const dialogs = (
    <>
      {menu && <Menu {...menu} id="at-colmenu" close={() => setMenu(undefined)} />}
      {dialog?.kind === 'add' && (
        <AddCollection
          {...{ shelf, library }}
          receive={props.receive}
          close={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === 'share' && (
        <Share
          {...{ api, profile, variants }}
          save={props.save}
          close={(said) => {
            close()
            if (said?.length) setSaid(said)
            else if (said)
              tell({ kind: 'check', title: 'Exported', text: 'The collection is saved.' })
          }}
        />
      )}
      {dialog?.kind === 'stand' && (
        <Stand
          {...{ desk, variants }}
          own={dialog.own.here!}
          mod={dialog.mod}
          close={(done) => {
            close()
            if (done) void shelf.changed(dialog.own, dialog.mod)
          }}
        />
      )}
      {dialog?.kind === 'remove' && (
        <Remove
          own={dialog.own}
          remove={() => shelf.remove(dialog.own)}
          close={(done) => {
            if (done) setOpen(false)
            close()
          }}
        />
      )}
      {dialog?.kind === 'read' && <Read own={dialog.own} close={close} />}
      {dialog?.kind === 'notes' && (
        <Remarks title="Good to know" all={dialog.own.plan!.notes} close={close} />
      )}
      {said && <Remarks title="Exported" all={said} close={() => setSaid(undefined)} />}
    </>
  )
  const nothing = profile.rows.some((row) => row.enabled)
    ? undefined
    : 'No mod of this profile is active'
  const more = (e: MouseEvent<HTMLButtonElement>) =>
    setMenu({
      at: below(e),
      label: 'More',
      items: [
        {
          label: `Export ${profile.name} as a collection`,
          disabled: !!nothing,
          title: nothing,
          go: () => setDialog({ kind: 'share' }),
        },
      ],
    })
  if (list && !list.length)
    return (
      <Empty text="No collections yet.">
        <button className="at-btn t-strong primary" onClick={props.browse}>
          Browse collections
        </button>
        <button className="at-btn t-strong" onClick={() => setDialog({ kind: 'add' })}>
          Add from a link or file
        </button>
        <Tool onClick={more}>More</Tool>
        {dialogs}
      </Empty>
    )
  return (
    <div className={'at-lib at-coll' + (open && at ? ' open' : '')}>
      <div className="cols">
        <div className="left" ref={cards} aria-busy={!list}>
          <div className="head">
            <button className="at-tool t-small primary" onClick={props.browse}>
              Browse collections
            </button>
            <Tool
              off={shelf.work && 'Wait for the other file'}
              onClick={() => setDialog({ kind: 'add' })}
            >
              Add from a link or file
            </Tool>
            <Tool onClick={more}>More</Tool>
          </div>
          {shelf.work && !dialog && (
            <div className="now">
              <Bar stage={shelf.work.name} done={shelf.work.part} total={1} cancellable />
              <button
                className="at-btn t-strong"
                disabled={shelf.work.stopping}
                onClick={shelf.stop}
              >
                Cancel
              </button>
            </div>
          )}
          <div className="at-shelf">
            <div className="row">
              {list?.map((own) => (
                <Card
                  key={own.key}
                  own={own}
                  state={shelf.state(own)}
                  next={shelf.next(own)}
                  pressed={own.key === at?.key}
                  pick={() => pick(own)}
                  menu={(at) => {
                    pick(own)
                    setMenu({ at, label: own.name, items: rare(own) })
                  }}
                />
              ))}
            </div>
          </div>
        </div>
        {at && (
          <Panel
            {...props}
            key={at.key}
            own={at}
            place={placeOf(at)}
            ask={setDialog}
            menu={setMenu}
            rare={() => rare(at)}
            close={() => {
              setOpen(false)
              focus()
            }}
          />
        )}
      </div>
      {dialogs}
    </div>
  )
}

const Next = ({ step, className, said }: { step: Step; className: string; said?: string }) => (
  <button
    className={className}
    aria-label={said && `${step.label} ${said}`}
    disabled={!!step.off}
    {...hint(step.off ?? step.title)}
    onClick={step.go}
  >
    {step.label}
  </button>
)

function Card({
  own,
  state,
  next,
  pressed,
  pick,
  menu,
}: {
  own: Own
  state: string
  next: Step
  pressed: boolean
  pick: () => void
  menu: (at: MenuAt) => void
}) {
  const { name, author, here, run } = own
  return (
    <div className={'card at-sheet' + (pressed ? ' on' : '')}>
      <button
        className="pick"
        aria-pressed={pressed}
        onClick={pick}
        onContextMenu={(e) => {
          e.preventDefault()
          menu(menuAt(e, e.currentTarget, e.currentTarget))
        }}
      >
        <span className="name t-strong" data-hint={name}>
          {name}
        </span>
        <span className="au t-small muted">{author || 'Collection'}</span>
        <span className="st t-small">{state}</span>
      </button>
      <Next step={next} className="at-use t-small" said={name} />
      {isLive(own) && here && (
        <div className="at-track">
          <i style={{ width: ((run?.done.length ?? here.installed) / here.wanted) * 100 + '%' }} />
        </div>
      )}
    </div>
  )
}

/** The mods that a profile has in another way than the collection. */
const different = (mods: Mod[], read: (mod: Mod) => Has) =>
  mods.filter((mod) => mod.is === 'done' && mod.versions.length > 0 && read(mod) !== 'on')
const WORDS: Record<Mod['is'], string> = {
  left: 'Left out',
  done: '',
  busy: 'Installing',
  loads: 'Downloading',
  waits: 'Waiting',
  failed: 'Needs you',
  yours: 'Needs you',
}
const HAS: Record<Has, string> = {
  on: '',
  off: 'Disabled',
  other: 'Another version',
  none: 'Not in the profile',
}

function Panel({
  own,
  place,
  shelf,
  nexus,
  variants,
  runtime,
  ask,
  menu,
  rare,
  close,
}: CollectionsProps & {
  own: Own
  /** The profile that has it. */
  place: Profile | undefined
  ask: (dialog: Dialogs) => void
  menu: (menu: Opened) => void
  rare: () => (Item | null)[]
  close: () => void
}) {
  const { name, author, revision, here, plan, run } = own
  const live = isLive(own)
  const mods = shelf.mods(own)
  // Whatever is left out comes last.
  const isLeft = ({ is }: Mod) => Number(is === 'left')
  const sorted = [...(mods ?? [])].sort((a, b) => isLeft(a) - isLeft(b))
  const needs = shelf.needs(own)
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
  const about = [
    author,
    revision && 'revision ' + revision,
    here?.profiles.length &&
      'in ' + (here.profiles.length > 1 ? count(here.profiles.length, 'profile') : place?.name),
  ]
  const warning = mismatch(here?.info.gameVersions ?? [], runtime)
  const notes = plan?.notes.length ?? 0
  const failed =
    nexus.failed &&
    files.size &&
    mods?.some(({ origin }) => {
      return origin.type === 'nexus' && origin.modId === nexus.failed!.id
    })
  /** The menu of a mod gets the newest state, while its row only draws again if it looks different. */
  const now = useRef((_at: number, _e: MouseEvent<HTMLElement>) => {})
  now.current = (at, e) => {
    const mod = mods![at]
    const address = 'address' in mod.origin ? mod.origin.address : undefined
    e.preventDefault()
    menu({
      at: menuAt(
        e.type === 'click' ? { clientX: 0, clientY: 0 } : e,
        e.currentTarget,
        e.currentTarget,
      ),
      label: mod.name,
      items: [
        mod.is === 'left'
          ? { label: 'Install', go: () => void shelf.want(own, mod, true) }
          : { label: 'Leave out', go: () => void shelf.want(own, mod, false) },
        {
          label: 'Install from a file',
          disabled: !!shelf.work,
          go: () => void shelf.file(own, mod),
        },
        {
          label: 'Use a mod from the library',
          disabled: !variants.size,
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
  const open = useRef((at: number, e: MouseEvent<HTMLElement>) => now.current(at, e))
  const read = useMemo(() => place && !live && reader(place, variants), [place, live, variants])
  const far = run?.done.length ?? here?.installed ?? 0
  return (
    <section
      className="at-sheet at-libinfo"
      aria-label={name}
      onKeyDown={(e: KeyboardEvent) => {
        if (e.key === 'Escape') close()
      }}
    >
      <div className="in" aria-busy={!!here && !mods}>
        <h2 className="t-title">{name}</h2>
        <p className="t-small muted">{about.filter(Boolean).join(', ')}</p>
        {live && (
          <div className="now far">
            <Bar stage={shelf.state(own)} done={far} total={here?.wanted ?? 0} cancellable />
            {run?.problem && (
              <p className="t-small bad" role="alert">
                {run.problem.message}
              </p>
            )}
            {failed && !run?.problem && (
              <p className="t-small bad" role="alert">
                {nexus.failed!.message}
              </p>
            )}
            {shelf.free && left > 0 && run?.mode === 'running' && (
              <>
                <div className="at-ask">
                  <p className="t-small" role="status">
                    {count(left, 'page')} left. Press the download button on each one.
                  </p>
                  {shelf.walk?.id === plan?.id && (
                    <button
                      className="at-use t-small"
                      {...hint('If you closed the page')}
                      onClick={() => shelf.pages(own)}
                    >
                      Open again
                    </button>
                  )}
                </div>
                {nexus.links === false && <Links nexus={nexus} />}
              </>
            )}
            {loads?.slice(0, 3).map((load) => (
              <Running key={load.id} nexus={nexus} load={load} />
            ))}
          </div>
        )}
        {warning && <p className="t-small warn">{warning}</p>}
        {there && !live && (
          <p className="t-small news">
            Revision {there.set.revision} is on Nexus Mods. You see what changes before it starts.
          </p>
        )}
        {needs.length > 0 && (
          <section aria-label="Needs you">
            <h3 className="t-small">Needs you {needs.length.toLocaleString('en-US')}</h3>
            {needs.map((mod) => (
              <div key={mod.at} className="m">
                <div className="p">
                  <button
                    className="mod t-body"
                    aria-haspopup="menu"
                    data-hint={mod.name}
                    onClick={(e) => open.current(mod.at, e)}
                    onContextMenu={(e) => open.current(mod.at, e)}
                  >
                    {mod.name}
                  </button>
                  <Next step={shelf.step(own, mod)} className="at-use t-small" said={mod.name} />
                </div>
                <p className={'t-small ' + (mod.error ? 'bad' : 'muted')}>
                  {mod.error ??
                    (mod.is === 'failed'
                      ? 'It is not installed yet.'
                      : mod.instructions || 'Only another website has this file.')}
                </p>
              </div>
            ))}
          </section>
        )}
        {mods && (
          <section aria-label="Mods">
            <h3 className="t-small">Mods {mods.length.toLocaleString('en-US')}</h3>
            {sorted.map((mod) => (
              <Line
                key={mod.at}
                at={mod.at}
                name={mod.name}
                version={mod.version}
                state={WORDS[mod.is] || (read && mod.versions.length > 0 ? HAS[read(mod)] : '')}
                done={mod.is === 'done'}
                open={open.current}
              />
            ))}
          </section>
        )}
      </div>
      <div className="ft">
        <Next step={next} className="at-btn t-strong primary" />
        {notes > 0 && !live && (
          <button className="at-btn t-strong" onClick={() => ask({ kind: 'notes', own })}>
            {count(notes, 'note')}
          </button>
        )}
        {live && (
          <button className="at-btn t-strong" onClick={() => ask({ kind: 'remove', own })}>
            Cancel
          </button>
        )}
        <button
          className="at-btn t-strong quiet more"
          aria-haspopup="menu"
          onClick={(e) => menu({ at: { anchor: e.currentTarget }, label: 'More', items: rare() })}
        >
          More
        </button>
      </div>
      <button className="close" aria-label="Close" data-hint="Close" onClick={close}>
        <Icon name="cross" />
      </button>
    </section>
  )
}
/** There can be thousands of these. */
const Line = memo(function Line({
  at,
  name,
  version,
  state,
  done,
  open,
}: {
  at: number
  name: string
  version: string
  /** Nothing if all is well. */
  state: string
  done: boolean
  open: (at: number, e: MouseEvent<HTMLElement>) => void
}) {
  return (
    <button
      className={'p on' + (done ? '' : ' muted')}
      aria-haspopup="menu"
      onClick={(e) => open(at, e)}
      onContextMenu={(e) => open(at, e)}
    >
      <span className="t-body" data-hint={name}>
        {name}
      </span>
      <span className="t-small muted">{state || version}</span>
      <span className="ok">{done && !state && <Icon name="check" />}</span>
    </button>
  )
})

/** What its author says about it. */
function Read({ own: { name, here }, close }: { own: Own; close: () => void }) {
  const { description, installInstructions } = here!.info
  const text = (markdown: string) =>
    described(markdown).map((part, i) => (
      <p key={i} className="t-body">
        {part}
      </p>
    ))
  return (
    <Dialog title={name} className="at-read" close={close}>
      <div className="list" tabIndex={0}>
        {text(description)}
        {installInstructions && <h3 className="t-small muted">Instructions</h3>}
        {text(installInstructions)}
      </div>
      <footer>
        <button className="at-btn t-strong primary" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
