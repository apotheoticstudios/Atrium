import { useLayoutEffect, useRef, useState, type MouseEvent } from 'react'
import type { CollectionsApi, Member, Remark } from '../collections'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Row, Target } from '../types'
import { described } from './BrowseCollections'
import { AddCollection, Remarks, Remove, Share, Stand } from './CollectionDialogs'
import { CollectionPage } from './CollectionPage'
import {
  isLive,
  pageOf,
  reader,
  restored,
  type Mod,
  type Own,
  type Shelf,
  type Step,
} from './collect'
import { Bar, Dialog, Menu, menuAt, type Item, type MenuAt } from './Dialog'
import { Empty } from './Empty'
import { failure } from './failure'
import { hint } from './Hint'
import type { Shown } from './Mods'
import type { Nexus } from './nexus'
import type { Note } from './Notice'
import { below, Tool } from './Toolbar'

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
  const [dialog, setDialog] = useState<Dialogs>()
  const [menu, setMenu] = useState<Opened>()
  const [said, setSaid] = useState<Remark[]>()
  const cards = useRef<HTMLDivElement>(null)
  /** How far the cards were scrolled before a page took their place, and whose it was. */
  const from = useRef({ top: 0, key: '' })
  const key = at?.key
  useLayoutEffect(() => {
    const own = from.current
    if (key) own.key = key
    else if (own.key && cards.current) {
      cards.current.querySelector('.at-shelf')!.scrollTop = own.top
      focus()
    }
  }, [key])

  if (!list && shelf.failed)
    return (
      <Empty text={shelf.failed}>
        <button className="at-btn t-strong primary" onClick={shelf.again}>
          Try again
        </button>
      </Empty>
    )
  /** To the card that was used last, or to what is there without it. */
  function focus() {
    const all = [...(cards.current?.querySelectorAll<HTMLElement>('.card') ?? [])]
    const card = all.find((el) => el.dataset.key === from.current.key)
    const next = card?.querySelector<HTMLElement>('.pick')
    ;(next ?? cards.current?.querySelector<HTMLElement>('.at-tool'))?.focus({ preventScroll: true })
  }
  const close = () => setDialog(undefined)
  /** The profile that a collection is looked at in: the open one, if it has it. */
  const placeOf = ({ here }: Own) =>
    here?.profiles.includes(profile.id)
      ? profile
      : data.profiles.find(({ id }) => here?.profiles.includes(id))

  const site = ({ slug }: Own) =>
    void api
      .open({ type: 'collection', slug: slug! })
      .catch((err) =>
        tell({ kind: 'cross', title: 'Can’t open this page', text: failure(err).message }),
      )
  /** Whatever is rarely needed. A page has some of it as buttons. */
  function rare(own: Own, mods: Member[], all: boolean): (Item | null)[] {
    const { here, slug, plan, name } = own
    const place = placeOf(own)
    const mine = place && !isLive(own) ? different(mods, reader(place, variants)) : []
    return [
      ...(here
        ? [
            {
              label: 'Install on another profile',
              disabled: isLive(own),
              title: isLive(own) ? 'Wait until it is installed' : undefined,
              go: () => shelf.ask({ name, own }),
            },
          ]
        : []),
      ...(mine.length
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
            ...(all ? [{ label: 'Nexus page', go: () => site(own) }] : []),
            {
              label: 'Copy link',
              title: pageOf(slug),
              go: () => void navigator.clipboard.writeText(pageOf(slug)),
            },
          ]
        : []),
      ...(all
        ? [
            null,
            {
              label: isLive(own) ? 'Stop installing' : 'Remove',
              go: () => setDialog({ kind: 'remove', own }),
            },
          ]
        : []),
    ]
  }
  /** What can be done with one mod of a collection. */
  function choices(own: Own, mod: Mod): Item[] {
    const address = 'address' in mod.origin ? mod.origin.address : undefined
    return [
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
        go: () => setDialog({ kind: 'stand', own, mod }),
      },
      {
        label: 'Copy address',
        disabled: !address,
        title: address ?? 'The collection does not say where it is from.',
        go: () => void navigator.clipboard.writeText(address!),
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
          place={placeOf(dialog.own)}
          leaving={(place) => shelf.leaving(dialog.own, place, variants)}
          remove={async (place, mods) => {
            const out = ({ variantId }: Row) => mods.has(variants.get(variantId)?.modId)
            if (place && mods.size)
              await props.edit([place.id], (rows) => rows.filter((row) => !out(row)))
            await shelf.remove(dialog.own, place?.id)
          }}
          close={close}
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
  const menuFor = (at: MenuAt, label: string, items: (Item | null)[]) =>
    setMenu({ at, label, items })
  /** A file that the person chose, on its way into the library. */
  const work = shelf.work && !dialog && (
    <div className="now">
      <Bar stage={shelf.work.name} done={shelf.work.part} total={1} cancellable />
      <button className="at-btn t-strong" disabled={shelf.work.stopping} onClick={shelf.stop}>
        Cancel
      </button>
    </div>
  )
  return (
    <div className="at-lib at-coll">
      <div className="left" ref={cards} hidden={!!at} aria-busy={!list}>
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
        {!at && work}
        <div className="at-shelf" onScroll={(e) => (from.current.top = e.currentTarget.scrollTop)}>
          <div className="row">
            {list?.map((own) => (
              <Card
                key={own.key}
                own={own}
                state={shelf.state(own)}
                next={shelf.next(own)}
                pick={() => shelf.choose(own.key)}
                menu={(at) => {
                  from.current.key = own.key
                  // Only this menu needs the mods of a collection that is not open.
                  const mods = own.here ? desk.ask('collection', { id: own.here.id }) : []
                  void Promise.resolve(mods)
                    .catch(() => [])
                    .then((mods) => menuFor(at, own.name, rare(own, mods, true)))
                }}
              />
            ))}
          </div>
        </div>
      </div>
      {at && work}
      {at && (
        <CollectionPage
          {...{ shelf, nexus: props.nexus, variants, runtime: props.runtime, edit: props.edit }}
          key={at.key}
          own={at}
          place={placeOf(at)}
          open={() => site(at)}
          choices={(mod) => choices(at, mod)}
          menu={menuFor}
          read={() => setDialog({ kind: 'read', own: at })}
          notes={() => setDialog({ kind: 'notes', own: at })}
          remove={() => setDialog({ kind: 'remove', own: at })}
          rare={() => rare(at, shelf.mods(at) ?? [], false)}
          back={() => shelf.choose(undefined)}
        />
      )}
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
  pick,
  menu,
}: {
  own: Own
  state: string
  next: Step
  pick: () => void
  menu: (at: MenuAt) => void
}) {
  const { name, author, here, run } = own
  return (
    <div className="card at-sheet" data-key={own.key}>
      <button
        className="pick"
        onClick={pick}
        onContextMenu={(e) => {
          e.preventDefault()
          menu(menuAt(e, e.currentTarget, e.currentTarget))
        }}
      >
        <span className="name t-strong" data-hint={name}>
          {name}
        </span>
        <span className="au t-small muted" data-hint={author}>
          {author || 'Collection'}
        </span>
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
const different = (mods: Member[], read: ReturnType<typeof reader>) =>
  mods.filter((mod) => mod.wanted && mod.versions.length > 0 && read(mod).is !== 'on')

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
