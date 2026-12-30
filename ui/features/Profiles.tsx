import { useEffect, useId, useRef, useState, type FormEvent, type PointerEvent } from 'react'
import type { DeploymentState } from '../deployment'
import { Icon } from '../icons'
import { forget, keep, read } from '../kept'
import type { Group, LaunchAction, LaunchState } from '../launcher'
import type { Desk } from '../requests'
import type { Action, Profile, Target, Workspace } from '../types'
import { Confirm, Dialog, Menu, menuAt, type MenuAt } from './Dialog'
import { ExportList } from './ExportList'
import { IniSettings } from './IniSettings'
import { Saves } from './Saves'
import { failure } from './failure'
import { bytes } from './format'
import type { Shown } from './Mods'
import type { Note } from './Notice'
import { hint } from './Hint'
import { count } from './words'

/** A picture, and which part of it shows when it does not fit the frame. */
type Photo = { src: string; x: number; y: number }
export const photoOf = (id: string) => read<Photo | null>('image.' + id, null)
const letter = (name: string) => [...name.trim()][0]?.toUpperCase() ?? ''
const NAME = 64

type Perform = (...actions: Action[]) => Promise<Workspace>
type Act = (action: LaunchAction, profile?: Target) => Promise<LaunchState | null>
type Asked =
  | { kind: 'edit' | 'delete' | 'export' | 'ini' | 'saves'; profile: Profile }
  | { kind: 'new'; profile: Profile | undefined }

export function Profiles({
  data,
  profile,
  plugins,
  unresolved,
  launch,
  installed,
  changes,
  turnTo,
  covered,
  held,
  perform,
  act,
  onPlugins,
  desk,
  save,
  tell,
  ...shown
}: Shown & {
  unresolved: number
  launch: LaunchState | undefined
  installed: DeploymentState | undefined
  /** How many changes wait for Deploy, if the open profile is deployed. */
  changes: number | undefined
  /** Opens and deploys another profile. */
  turnTo: (id: string) => Promise<unknown>
  /** The screen for that is in front. */
  covered: boolean
  /** Why no other profile can open now. */
  held: string | undefined
  perform: Perform
  act: Act
  /** The plugin lists of the open profile are different now. */
  onPlugins: () => void
  desk: Desk | undefined
  /** Saves the open profile. */
  save: () => Promise<Target>
  tell: (note: Note) => void
}) {
  const [asked, setAsked] = useState<Asked | null>(null)
  const [menu, setMenu] = useState<{ at: MenuAt; profile: Profile } | null>(null)
  const [error, setError] = useState('')
  const cards = useRef<HTMLUListElement>(null)
  // The button that opened another profile is gone then.
  const was = useRef(profile.id)
  useEffect(() => {
    if (was.current === profile.id || asked || covered) return
    was.current = profile.id
    if (document.activeElement === document.body)
      cards.current!.querySelector<HTMLElement>('[data-open] .edit')!.focus()
  }, [profile.id, asked, covered])
  const deployed = installed?.deployed
  const stays = (id: string) =>
    deployed?.id === id
      ? 'Its mods are deployed. Deploy another profile or purge first.'
      : data.profiles.length < 2
        ? 'Atrium needs at least one profile.'
        : undefined
  const open = (id: string) => {
    setError('')
    turnTo(id).catch((err) => setError(failure(err).message))
  }
  const openFolder = ({ id }: Profile) => {
    setError('')
    desk!.ask('profileFolder', { id }).catch((err) => setError(failure(err).message))
  }
  const others = data.profiles.filter((p) => p.id !== profile.id)
  const targetOf = ({ id }: Profile) => (id === profile.id ? save() : latest(perform, id))
  const on = profile.rows.filter((row) => row.enabled).length
  const off = profile.rows.length - on
  const active = (plugins ?? []).filter((plugin) => plugin.enabled)
  const light = active.filter((plugin) => plugin.light).length
  const saves = launch?.data?.groups.find((g) => g.group === 'saves')
  const ini = launch?.data?.groups.find((g) => g.group === 'ini')
  const facts: [string, string, warn?: boolean, opens?: 'saves' | 'ini'][] = [
    ['Mods', `${on} active` + (off ? `, ${off} disabled` : '')],
    ['Plugins', plugins ? `${active.length - light} full, ${light} light` : ''],
    [
      'Saves',
      saves?.files ? `${count(saves.files, 'file')}, ${bytes(saves.bytes)}` : 'None',
      false,
      'saves',
    ],
    ['INI files', ini?.files ? count(ini.files, 'file') : 'None', false, 'ini'],
    ['Conflicts', unresolved ? unresolved + ' unresolved' : 'None', unresolved > 0],
    [
      'Deployed',
      deployed?.id === profile.id
        ? changes
          ? count(changes, 'change') + ' to deploy'
          : changes === 0
            ? 'Up to date'
            : 'Yes'
        : deployed
          ? deployed.name + ' is deployed'
          : 'No',
    ],
  ]
  return (
    <>
      <ul ref={cards} className="at-cards" aria-label="Profiles">
        {[profile, ...others].map((p) => {
          const isOpen = p === profile
          return (
            <li
              key={p.id}
              className={'at-card' + (menu?.profile.id === p.id ? ' hover' : '')}
              data-open={isOpen || undefined}
              onDoubleClick={(e) => {
                if (!(e.target as Element).closest('button')) setAsked({ kind: 'edit', profile: p })
              }}
              onContextMenu={(e) => {
                e.preventDefault()
                const focus = e.currentTarget.querySelector<HTMLElement>('.edit')!
                setMenu({ at: menuAt(e, e.currentTarget, focus), profile: p })
              }}
            >
              <Frame photo={photoOf(p.id)} name={p.name} />
              <div>
                <div className="title">
                  <span className="name t-title" data-hint={p.name}>
                    {p.name}
                  </span>
                  {deployed?.id === p.id && (
                    <span className="live" role="img" aria-label="Deployed" data-hint="Deployed">
                      <Icon name="deployment" />
                    </span>
                  )}
                  {isOpen && <span className="on t-small">Active</span>}
                </div>
                {isOpen ? (
                  <dl className="more">
                    {facts.map(([label, value, warn, opens]) => [
                      <dt key={label} className="t-small">
                        {label}
                      </dt>,
                      <dd
                        key={label + '.'}
                        className={'t-body' + (warn ? ' warning' : '')}
                        data-hint={value}
                      >
                        {opens && desk ? (
                          <button
                            className="t-body"
                            aria-label={`${label}: ${value}`}
                            onClick={() => setAsked({ kind: opens, profile: p })}
                          >
                            {value}
                          </button>
                        ) : (
                          value
                        )}
                      </dd>,
                    ])}
                  </dl>
                ) : (
                  <div className="facts t-small">
                    <span>{count(p.rows.filter((row) => row.enabled).length, 'mod')}</span>
                  </div>
                )}
                <div className="acts">
                  {!isOpen && (
                    <button
                      className="at-use t-strong"
                      aria-label={'Switch to ' + p.name}
                      disabled={!!held}
                      {...hint(held)}
                      onClick={() => open(p.id)}
                    >
                      Switch
                    </button>
                  )}
                  <button
                    className="at-btn t-strong edit"
                    aria-label={'Edit ' + p.name}
                    onClick={() => setAsked({ kind: 'edit', profile: p })}
                  >
                    Edit
                  </button>
                  {isOpen && (
                    <button
                      className="at-btn t-strong dup"
                      onClick={() => setAsked({ kind: 'new', profile: p })}
                    >
                      Duplicate
                    </button>
                  )}
                  {isOpen && desk && (
                    <button
                      className="at-btn t-strong dup"
                      {...hint('The mod list as text or as a file')}
                      onClick={() => setAsked({ kind: 'export', profile: p })}
                    >
                      Export
                    </button>
                  )}
                </div>
                {isOpen && error && (
                  <p className="at-fail t-small" role="alert">
                    {error}
                  </p>
                )}
              </div>
            </li>
          )
        })}
        <li className="at-newcell">
          <button
            className="at-card at-new newprof t-strong"
            onClick={() => setAsked({ kind: 'new', profile: undefined })}
          >
            <Icon name="add" />
            New profile
          </button>
        </li>
      </ul>
      {menu && (
        <Menu
          at={menu.at}
          id="at-profmenu"
          label={menu.profile.name}
          close={() => setMenu(null)}
          items={[
            {
              label: 'Switch to this',
              disabled: menu.profile.id === profile.id || !!held,
              title: held,
              go: () => open(menu.profile.id),
            },
            { label: 'Edit', go: () => setAsked({ kind: 'edit', profile: menu.profile }) },
            {
              label: 'Open folder',
              disabled: !desk,
              title: 'Its saves, settings and the files of its tools',
              go: () => openFolder(menu.profile),
            },
            { label: 'Duplicate', go: () => setAsked({ kind: 'new', profile: menu.profile }) },
            {
              label: 'Export mod list',
              disabled: !desk,
              go: () => setAsked({ kind: 'export', profile: menu.profile }),
            },
            {
              label: 'Saves',
              disabled: !desk || menu.profile.id !== profile.id,
              title: menu.profile.id === profile.id ? undefined : 'Switch to this profile first',
              go: () => setAsked({ kind: 'saves', profile: menu.profile }),
            },
            {
              label: 'INI settings',
              disabled: !desk,
              go: () => setAsked({ kind: 'ini', profile: menu.profile }),
            },
            null,
            {
              label: 'Delete',
              disabled: !!stays(menu.profile.id),
              title: stays(menu.profile.id),
              go: () => setAsked({ kind: 'delete', profile: menu.profile }),
            },
          ]}
        />
      )}
      {asked?.kind === 'edit' && (
        <Edit
          profile={asked.profile}
          open={asked.profile.id === profile.id}
          taken={data.profiles}
          stays={stays(asked.profile.id)}
          perform={perform}
          act={act}
          onPlugins={onPlugins}
          remove={() => setAsked({ kind: 'delete', profile: asked.profile })}
          close={() => setAsked(null)}
        />
      )}
      {asked?.kind === 'new' && (
        <New
          source={asked.profile}
          profiles={data.profiles}
          perform={perform}
          close={() => setAsked(null)}
        />
      )}
      {asked?.kind === 'export' && desk && (
        <ExportList
          desk={desk}
          profile={asked.profile}
          save={() => targetOf(asked.profile)}
          tell={tell}
          close={() => setAsked(null)}
        />
      )}
      {asked?.kind === 'ini' && desk && (
        <IniSettings
          desk={desk}
          profile={asked.profile}
          reaches={!!installed?.game}
          save={() => targetOf(asked.profile)}
          importFiles={async () =>
            act(
              { type: 'import', group: 'ini' },
              asked.profile.id === profile.id ? undefined : await targetOf(asked.profile),
            )
          }
          tell={tell}
          close={() => setAsked(null)}
        />
      )}
      {asked?.kind === 'saves' && desk && (
        <Saves
          {...{ ...shown, data, profile, plugins, desk, save }}
          reaches={!!installed?.game}
          importSaves={() => act({ type: 'import', group: 'saves' })}
          close={() => {
            setAsked(null)
            // The card has their number.
            void act({ type: 'status' }).catch(() => undefined)
          }}
        />
      )}
      {asked?.kind === 'delete' && (
        <Delete profile={asked.profile} perform={perform} close={() => setAsked(null)} />
      )}
    </>
  )
}

export function Frame({ photo, name }: { photo: Photo | null; name: string }) {
  return (
    <div className="at-photo">
      {photo ? (
        <img
          src={photo.src}
          alt=""
          draggable={false}
          style={{ objectPosition: `${photo.x}% ${photo.y}%` }}
        />
      ) : (
        <span>{letter(name)}</span>
      )}
    </div>
  )
}

const target = ({ id, revision }: Profile): Target => ({ id, revision })
/** What is saved now. Its revision can be newer than the one on screen. */
const latest = async (perform: Perform, id: string) =>
  target((await perform()).profiles.find((p) => p.id === id)!)

/** Says what is wrong with a name, or nothing. */
function nameError(name: string, others: Profile[]) {
  const same = others.some((p) => p.name.toLowerCase() === name.trim().toLowerCase())
  return same ? 'Another profile has this name.' : ''
}

/** Keeps a smaller copy, just large enough for the biggest card on a sharp screen. */
async function shrink(file: File): Promise<string> {
  if (file.size > 20 * 1024 * 1024) throw new Error('This picture is larger than 20 MB.')
  const image = await createImageBitmap(file).catch(() => {
    throw new Error('This file is not a PNG, JPG or WebP picture.')
  })
  const { width, height } = image
  const scale = Math.min(1, Math.max(1040 / width, 694 / height), 2080 / Math.max(width, height))
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(width * scale)
  canvas.height = Math.round(height * scale)
  canvas.getContext('2d')!.drawImage(image, 0, 0, canvas.width, canvas.height)
  image.close()
  return canvas.toDataURL('image/webp', 0.85)
}

/** Remembers the picture of a profile, or says that there is no room for it. */
function keepPhoto(id: string, photo: Photo | null) {
  if (!photo) forget('image.' + id)
  else if (!keep('image.' + id, photo))
    throw new Error('There is no room for this picture. Remove the one of another profile first.')
}

function PhotoField({
  photo,
  name,
  setPhoto,
}: {
  photo: Photo | null
  name: string
  setPhoto: (photo: Photo | null) => void
}) {
  const file = useRef<HTMLInputElement>(null)
  const from = useRef<{ x: number; y: number; photo: Photo } | null>(null)
  const [error, setError] = useState('')
  const inside = (n: number) => Math.max(0, Math.min(100, n))
  const shift = (photo: Photo, x: number, y: number) =>
    setPhoto({ ...photo, x: inside(photo.x + x), y: inside(photo.y + y) })
  function pan(e: PointerEvent<HTMLElement>) {
    const start = from.current
    const image = e.currentTarget.querySelector('img')
    if (!start || !image) return
    const { clientWidth: w, clientHeight: h } = e.currentTarget
    const scale = Math.max(w / image.naturalWidth, h / image.naturalHeight)
    // How far the picture sticks out of its frame.
    const [right, down] = [image.naturalWidth * scale - w, image.naturalHeight * scale - h]
    shift(
      start.photo,
      right > 1 ? ((start.x - e.clientX) / right) * 100 : 0,
      down > 1 ? ((start.y - e.clientY) / down) * 100 : 0,
    )
  }
  return (
    <>
      <span className="label t-small">Image</span>
      <div className="at-pic">
        <div
          className={'at-photo' + (photo ? ' moves' : '')}
          role="group"
          tabIndex={photo ? 0 : -1}
          {...hint(photo ? 'Drag to choose what shows' : undefined)}
          aria-label={photo ? 'Image. The arrow keys choose what shows' : 'No image'}
          onPointerDown={(e) => {
            if (!photo || e.button !== 0) return
            from.current = { x: e.clientX, y: e.clientY, photo }
            e.currentTarget.setPointerCapture(e.pointerId)
          }}
          onPointerMove={pan}
          onLostPointerCapture={() => (from.current = null)}
          onKeyDown={(e) => {
            const step = {
              ArrowLeft: [-5, 0],
              ArrowRight: [5, 0],
              ArrowUp: [0, -5],
              ArrowDown: [0, 5],
            }[e.key]
            if (!step || !photo) return
            e.preventDefault()
            shift(photo, step[0], step[1])
          }}
        >
          {photo ? (
            <img
              src={photo.src}
              alt=""
              draggable={false}
              style={{ objectPosition: `${photo.x}% ${photo.y}%` }}
            />
          ) : (
            <span>{letter(name)}</span>
          )}
        </div>
        <div>
          <button
            type="button"
            className="at-tool t-small pick"
            onClick={() => file.current!.click()}
          >
            Choose
          </button>
          <button
            type="button"
            className="at-tool t-small bare"
            disabled={!photo}
            onClick={() => setPhoto(null)}
          >
            Remove
          </button>
          <input
            ref={file}
            type="file"
            accept="image/png,image/jpeg,image/webp"
            aria-label="Image file"
            hidden
            onChange={(e) => {
              const chosen = e.currentTarget.files?.[0]
              e.currentTarget.value = ''
              if (!chosen) return
              setError('')
              shrink(chosen).then(
                (src) => setPhoto({ src, x: 50, y: 50 }),
                (err) => setError(failure(err).message),
              )
            }}
          />
        </div>
      </div>
      {error && (
        <p className="at-fail2 pic t-small" role="alert">
          {error}
        </p>
      )}
    </>
  )
}

const groups: Record<Group, string> = {
  saves: 'Saves',
  ini: 'INI files',
  plugins: 'Plugin lists',
  output: 'Tool output',
}

function Edit({
  profile,
  open,
  taken,
  stays,
  perform,
  act,
  onPlugins,
  remove,
  close,
}: {
  profile: Profile
  open: boolean
  taken: Profile[]
  /** Why it cannot be deleted. */
  stays: string | undefined
  perform: Perform
  act: Act
  onPlugins: () => void
  remove: () => void
  close: () => void
}) {
  const id = useId()
  const [name, setName] = useState(profile.name)
  const [photo, setPhoto] = useState(() => photoOf(profile.id))
  const [state, setState] = useState<LaunchState | null>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [trouble, setTrouble] = useState('')
  const wrong = nameError(
    name,
    taken.filter((p) => p.id !== profile.id),
  )
  /** The files of this profile, which does not have to be the open one. */
  async function files(action: LaunchAction) {
    setTrouble('')
    setBusy(true)
    try {
      const next = await act(action, open ? undefined : await latest(perform, profile.id))
      if (next) setState(next)
      if (next && open && action.type === 'import' && action.group === 'plugins') onPlugins()
    } catch (err) {
      setTrouble(failure(err).message)
    } finally {
      setBusy(false)
    }
  }
  const first = useRef(files)
  useEffect(() => void first.current({ type: 'status' }), [])

  async function submit(e: FormEvent) {
    e.preventDefault()
    if (busy || wrong || !name.trim()) return
    setBusy(true)
    setError('')
    try {
      keepPhoto(profile.id, photo)
      if (name.trim() !== profile.name) {
        await perform({
          type: 'rename',
          target: await latest(perform, profile.id),
          name: name.trim(),
        })
      }
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog title={'Edit ' + profile.name} className="at-prof edit" locked={busy} close={close}>
      <form noValidate onSubmit={(e) => void submit(e)}>
        <div className="at-form">
          <label className="t-small" htmlFor={id}>
            Name
          </label>
          <input
            className="t-body"
            id={id}
            maxLength={NAME}
            autoComplete="off"
            spellCheck={false}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
          />
          {(wrong || error) && (
            <p className="at-fail2 t-small" role="alert">
              {wrong || error}
            </p>
          )}
          <PhotoField photo={photo} name={name} setPhoto={setPhoto} />
        </div>
        <ul className="at-facts">
          {(state?.data?.groups ?? []).map(({ group, files: n, bytes: size, problem }) => {
            const label = groups[group]
            const button = (text: string, type: 'import' | 'export' | 'show', title: string) => (
              <button
                type="button"
                className="at-tool t-small"
                aria-label={text + ' ' + label}
                {...hint(title)}
                // A bad file may be gone by the time that this is pressed.
                disabled={busy || (type === 'export' && !n && !problem)}
                onClick={() => void files({ type, group })}
              >
                {text}
              </button>
            )
            return (
              <li key={group}>
                <b className="t-strong">{label}</b>
                <span className="t-small muted" data-hint={problem ?? undefined}>
                  {problem ? 'Not readable' : n ? count(n, 'file') : 'None'}
                </span>
                <span className="t-num muted">{n > 0 && bytes(size)}</span>
                <span className="acts">
                  {button('Import', 'import', 'Add copies of files from a folder')}
                  {button('Export', 'export', 'Copy these files to a folder')}
                  {button('Show', 'show', 'Open the folder')}
                </span>
              </li>
            )
          })}
        </ul>
        {trouble && (
          <p className="at-fail2 t-small" role="alert">
            {trouble}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet del"
            disabled={!!stays}
            {...hint(stays)}
            onClick={remove}
          >
            Delete
          </button>
          <button type="button" className="at-btn t-strong quiet cancel" onClick={close}>
            Cancel
          </button>
          <button className="at-btn t-strong primary" disabled={busy || !name.trim() || !!wrong}>
            Save
          </button>
        </footer>
      </form>
    </Dialog>
  )
}

/** "Survival copy", or "Survival copy 2" if that is taken. */
export function copyName(name: string, others: Profile[]) {
  for (let i = 1; ; i += 1) {
    const end = i > 1 ? ` copy ${i}` : ' copy'
    const copy = [...name].slice(0, NAME - end.length).join('') + end
    if (!nameError(copy, others)) return copy
  }
}

function New({
  source,
  profiles,
  perform,
  close,
}: {
  source: Profile | undefined
  profiles: Profile[]
  perform: Perform
  close: () => void
}) {
  const id = useId()
  const [name, setName] = useState(source ? copyName(source.name, profiles) : '')
  const [from, setFrom] = useState(source?.id ?? '')
  // The picture follows the profile that is copied, unless the person chose one.
  const [chosen, setChosen] = useState<{ photo: Photo | null } | null>(null)
  const photo = chosen ? chosen.photo : from ? photoOf(from) : null
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const wrong = nameError(name, profiles)
  async function submit(e: FormEvent) {
    e.preventDefault()
    if (busy || wrong || !name.trim()) return
    setBusy(true)
    setError('')
    try {
      const copied = from ? { source: await latest(perform, from) } : {}
      const next = await perform({ type: 'create', name: name.trim(), ...copied })
      try {
        keepPhoto(next.selectedId!, photo)
      } catch {
        // The profile is there, and Edit says why its picture does not fit.
      }
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog
      title={source ? 'Duplicate ' + source.name : 'New profile'}
      className="at-prof new"
      locked={busy}
      close={close}
    >
      <form noValidate onSubmit={(e) => void submit(e)}>
        <div className="at-form">
          <label className="t-small" htmlFor={id}>
            Name
          </label>
          <input
            className="t-body"
            id={id}
            maxLength={NAME}
            autoComplete="off"
            spellCheck={false}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
          />
          {(wrong || error) && (
            <p className="at-fail2 t-small" role="alert">
              {wrong || error}
            </p>
          )}
          <label className="t-small" htmlFor={id + 'from'}>
            Copy mods from
          </label>
          <select
            className="t-body"
            id={id + 'from'}
            value={from}
            onChange={(e) => setFrom(e.currentTarget.value)}
          >
            <option value="">None</option>
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          {from && <p className="hint t-small">Saves and INI files are not copied.</p>}
          <PhotoField photo={photo} name={name} setPhoto={(photo) => setChosen({ photo })} />
        </div>
        <footer>
          <button type="button" className="at-btn t-strong quiet cancel" onClick={close}>
            Cancel
          </button>
          <button className="at-btn t-strong primary" disabled={busy || !name.trim() || !!wrong}>
            Create
          </button>
        </footer>
      </form>
    </Dialog>
  )
}

function Delete({
  profile,
  perform,
  close,
}: {
  profile: Profile
  perform: Perform
  close: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function go() {
    setBusy(true)
    try {
      await perform({ type: 'delete', target: await latest(perform, profile.id) })
      forget('image.' + profile.id)
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Confirm
      title={`Delete ${profile.name}?`}
      action="Delete"
      busy={busy}
      error={error}
      go={() => void go()}
      close={close}
    >
      Its mod list, order and conflict choices are deleted. The mods stay in the Library, and its
      saves stay on this PC.
    </Confirm>
  )
}
