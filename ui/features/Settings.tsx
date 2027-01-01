import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { hasFiles, type DeploymentState } from '../deployment'
import { Logo } from '../icons'
import { useKept } from '../kept'
import type { LaunchAction, LaunchState } from '../launcher'
import type { Backup, Brought, Desk, Inbox, Solved as Files, VersionState } from '../requests'
import { NO_SIZE, sizeOf, type Resolution as Kept, type Size } from '../screen'
import { hostOf, type Site } from '../sites'
import type { Target, Variant } from '../types'
import { Copies } from './Backups'
import { BringOver } from './BringOver'
import { Confirm, Dialog } from './Dialog'
import { failure, type Failure } from './failure'
import { bytes } from './format'
import { VersionDialog } from './GameVersion'
import { hint } from './Hint'
import type { Nexus as NexusState } from './nexus'
import { shortGame } from './skyrim'
import { useTask } from './task'
import { count, list, moment } from './words'

export type Theme = 'dark' | 'light'
/** How large everything can be. */
const SIZES = [0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2]
/** Below this width, the pages would be too narrow to read. */
const NARROWEST = 640
/** The sizes for a window that is this wide at 100 %. What a browser says about it is rounded. */
export const sizesFor = (width: number) =>
  SIZES.filter((one) => one <= 1 || one * NARROWEST <= width + 2)
/** The size after one of the keys that browsers have for this. */
export function resized(size: number, key: string) {
  const step = { '+': 1, '=': 1, '-': -1 }[key]
  if (step) return SIZES[SIZES.indexOf(size) + step] ?? size
  return key === '0' ? 1 : undefined
}
export type SetupProps = {
  launch: LaunchState | undefined
  installed: DeploymentState | undefined
  act: (action: LaunchAction) => Promise<LaunchState | null>
  /** Asks for the folder that Deploy fills. */
  choose: (() => Promise<void>) | undefined
  purge: () => void
  /** A deploy or purge is running. */
  working: boolean
  /** Another game can have other plugins. */
  onGame: () => void
  nexus: NexusState
  desk: Desk | undefined
  /** Offers to move the library. */
  move: () => void
}

/** Why something did not work, with the way on if the library is on another drive. */
function trouble(err: unknown, move: () => void) {
  const { code, message } = failure(err)
  if (code !== 'OTHER_DRIVE') return message
  return (
    <>
      <span>{message}</span>
      <button className="at-use t-small" onClick={move}>
        Move library
      </button>
    </>
  )
}

function Line({
  label,
  path,
  about,
  field,
  message,
  children,
}: {
  label: string
  path?: string
  about?: string
  field?: ReactNode
  message?: ReactNode
  children?: ReactNode
}) {
  return (
    <div className="row">
      <span className="k t-small muted">{label}</span>
      <div className="v">
        {path && (
          <span className="t-path" data-hint={path}>
            {path}
          </span>
        )}
        {about && <span className="t-small muted">{about}</span>}
        {field}
      </div>
      <div className="acts">{children}</div>
      {message && (
        <p className="msg t-small" role="alert">
          {message}
        </p>
      )}
    </div>
  )
}

function Game({
  launch,
  act,
  onGame,
  move,
  find,
}: SetupProps & {
  /** Looks for the folder, and also shows the version, which has no row of its own there. */
  find?: boolean
}) {
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<ReactNode>()
  const game = launch?.game
  async function change(...actions: LaunchAction['type'][]) {
    setBusy(true)
    setMessage(undefined)
    try {
      let done: LaunchState | null = null
      for (const type of actions) done = await act({ type } as LaunchAction)
      if (done) onGame()
    } catch (err) {
      setMessage(trouble(err, move))
    } finally {
      setBusy(false)
    }
  }
  // Most people never have to look for the folder themselves.
  const looked = useRef(!find)
  useEffect(() => {
    if (!launch || looked.current) return
    looked.current = true
    if (!launch.game) act({ type: 'detect' }).then(onGame, () => undefined)
  }, [launch, act, onGame])
  const about = !launch
    ? ''
    : !game
      ? 'Not found'
      : !game.valid
        ? ''
        : game.source === 'demo'
          ? 'Demo folder'
          : [find && shortGame(game.runtime ?? ''), game.skse ? 'SKSE' : 'no SKSE']
              .filter(Boolean)
              .join(', ')
  const lost = game && !game.valid && 'Skyrim is not in this folder any more.'
  return (
    <Line label="Skyrim" path={game?.folder} about={about} message={message || lost}>
      {launch && launch.platform !== 'Windows' && (
        <button
          className="at-tool t-small"
          {...hint('Use a made-up game folder to try Atrium out')}
          disabled={busy}
          onClick={() => void change('demo', 'bindDemo')}
        >
          Use demo
        </button>
      )}
      <button
        className="at-tool t-small"
        {...hint('Look in the Steam libraries')}
        disabled={busy}
        onClick={() => void change('detect')}
      >
        Auto-find
      </button>
      <button
        className="at-tool t-small"
        aria-label="Change Skyrim"
        disabled={busy}
        onClick={() => void change('choose')}
      >
        Change
      </button>
    </Line>
  )
}

/** The version of Skyrim, and the way to another one. */
function Version({
  desk,
  launch,
  installed,
  act,
  onGame,
  purge,
  working,
  ...props
}: SetupProps & {
  desk: Desk
  variants: Variant[]
  save: () => Promise<Target>
  lock: (on: boolean) => void
}) {
  const task = useTask(desk)
  const [state, setState] = useState<VersionState>()
  const [trouble, setTrouble] = useState<Pick<Failure, 'code' | 'message'>>()
  const [open, setOpen] = useState<'change' | 'back' | 'delete'>()
  const [purging, setPurging] = useState(false)
  const look = useCallback(() => desk.ask('gameVersion').then(setState), [desk])
  const game = launch?.game
  useEffect(() => {
    if (game) look().catch((err) => setTrouble(failure(err)))
  }, [game, installed, look])
  const deployed = !!installed?.game && hasFiles(installed)
  useEffect(() => {
    if (!purging || deployed) return
    setPurging(false)
    setTrouble(undefined)
    setOpen('change')
  }, [purging, deployed])
  if (!game || !state) return <Line label="Version" message={game && trouble?.message} />

  const { version, refusal, kept, stopped } = state
  async function changed() {
    await look().catch(() => undefined)
    onGame()
    return act({ type: 'status' }).catch(() => null)
  }
  async function attempt(request: () => Promise<unknown>) {
    setTrouble(undefined)
    setOpen(undefined)
    props.lock(true)
    try {
      await task.run(request)
    } catch (err) {
      setTrouble(failure(err))
    }
    props.lock(false)
    await changed()
  }
  const back = (anyway = false) => void attempt(() => desk.ask('changeBack', { anyway }))
  const closeSteam = () =>
    desk.ask('openSteam', { page: 'exit' }).then(
      () => setTrouble(undefined),
      (err) => setTrouble(failure(err)),
    )
  function change() {
    if (deployed)
      return setTrouble({
        code: 'PURGE_FIRST',
        message: 'Mods are still in this folder. Purge them first.',
      })
    if (kept && !kept.fits)
      return setTrouble({
        code: 'OLD_FILES',
        message: `The files of ${kept.from} are still there and do not fit any more. Delete them first.`,
      })
    setTrouble(undefined)
    setOpen('change')
  }
  const problem =
    trouble ??
    (stopped
      ? {
          code: 'VERSION_STOPPED',
          message: `The change to ${stopped} stopped in between. Put the old files back.`,
        }
      : undefined)
  const ways: Record<string, [string, () => void]> = {
    PURGE_FIRST: ['Purge', () => (setPurging(true), purge())],
    TARGET_IN_USE: ['Purge', () => (setTrouble(undefined), purge())],
    OLD_FILES: ['Delete', () => (setTrouble(undefined), setOpen('delete'))],
    STEAM_RUNNING: ['Close Steam', () => void closeSteam()],
    VERSION_STOPPED: ['Put back', back],
  }
  const way = problem?.code && ways[problem.code]
  const busy = working || !!task.progress
  const about =
    task.progress?.stage ??
    refusal ??
    (kept && (kept.fits ? 'Changed from ' : 'Atrium still has the files of ') + kept.from)
  return (
    <Line
      label="Version"
      field={
        <>
          <span className="t-body">{version ?? 'Unknown'}</span>
          {about && <span className="t-small muted">{about}</span>}
        </>
      }
      message={
        problem &&
        !task.progress && (
          <>
            <span>{problem.message}</span>
            {way && (
              <button className="at-use t-small" disabled={busy} onClick={() => way[1]()}>
                {way[0]}
              </button>
            )}
          </>
        )
      }
    >
      {kept && (
        <button
          className="at-tool t-small"
          {...hint(`The files of ${kept.from} take ${bytes(kept.bytes)}`)}
          disabled={busy}
          onClick={() => setOpen('delete')}
        >
          Delete old files
        </button>
      )}
      {kept?.fits && (
        <button
          className="at-tool t-small"
          disabled={busy || !!refusal}
          onClick={() => (kept.changed.length && !deployed ? setOpen('back') : back())}
        >
          Change back
        </button>
      )}
      {!stopped && (
        <button
          className="at-tool t-small"
          {...hint(refusal ?? undefined)}
          disabled={busy || !!refusal}
          onClick={change}
        >
          Change version
        </button>
      )}
      {open === 'change' && (
        <VersionDialog
          {...{ desk, state, look, changed }}
          {...props}
          close={() => setOpen(undefined)}
        />
      )}
      {open === 'delete' && kept && (
        <Confirm
          title={`Delete the files of ${kept.from}?`}
          action="Delete"
          go={() => void attempt(() => desk.ask('deleteOldVersion'))}
          close={() => setOpen(undefined)}
        >
          This frees {bytes(kept.bytes)}.{' '}
          {kept.fits && 'To change back after that, Steam has to download them again.'}
        </Confirm>
      )}
      {open === 'back' && kept && (
        <Confirm
          title={`Change back to ${kept.from}?`}
          action="Change back"
          go={() => back(true)}
          close={() => setOpen(undefined)}
        >
          Something else changed {count(kept.changed.length, 'file')} of Skyrim since then:{' '}
          {list(kept.changed)}. Atrium replaces {kept.changed.length > 1 ? 'them' : 'it'}.
        </Confirm>
      )}
    </Line>
  )
}

const WAYS = { leave: 'Leave as it is', monitor: 'Same as my monitor', own: 'My own size' }
/** In which size Skyrim runs. Atrium sets it right before each start. */
function Resolution({
  desk,
  profile,
  monitor,
}: {
  desk: Desk
  profile: string
  monitor?: () => Promise<Size | null>
}) {
  const [{ way, own }, setKept] = useKept<Kept>('resolution', { way: 'leave' })
  const [size, setSize] = useState<Size | null>()
  const [tweaked, setTweaked] = useState(false)
  const [wrong, setWrong] = useState(false)
  useEffect(() => {
    if (!monitor) return
    const look = () =>
      void monitor().then(
        (size) => setSize(size),
        () => setSize(null),
      )
    look()
    // Somebody can change it in Windows and come back.
    addEventListener('focus', look)
    return () => removeEventListener('focus', look)
  }, [monitor])
  const wanted = way !== 'leave'
  useEffect(() => {
    if (!wanted) return
    desk.ask('tweaksSize', { profileId: profile }).then(setTweaked, () => undefined)
  }, [desk, profile, wanted])
  const found = size
    ? size.join(' × ')
    : size === null && 'No monitor found, so Skyrim keeps its size'
  const about = [way === 'monitor' && found, 'Only test builds of Atrium can change it']
  const wins =
    wanted &&
    tweaked &&
    'SSE Display Tweaks sets its own size in this profile. It wins unless Skyrim is in full screen.'
  return (
    <Line
      label="Resolution"
      field={
        way === 'own' &&
        own && <SizeField {...{ own, wrong, setWrong, save: (own) => setKept({ way, own }) }} />
      }
      about={about.filter(Boolean).join('. ')}
      message={wrong ? NO_SIZE : wins}
    >
      <select
        className="t-small"
        aria-label="Resolution"
        value={way}
        onChange={(e) => {
          setWrong(false)
          const way = e.currentTarget.value as Kept['way']
          // The first own size begins with that of the monitor.
          setKept({ way, own: way === 'own' ? (own ?? size ?? [1920, 1080]) : own })
        }}
      >
        {Object.entries(WAYS).map(([way, name]) => (
          <option key={way} value={way}>
            {name}
          </option>
        ))}
      </select>
    </Line>
  )
}
function SizeField({
  own,
  wrong,
  setWrong,
  save,
}: {
  own: Size
  wrong: boolean
  setWrong: (wrong: boolean) => void
  save: (own: Size) => void
}) {
  const [width, setWidth] = useState(String(own[0]))
  const [height, setHeight] = useState(String(own[1]))
  const input = (label: string, value: string, set: (value: string) => void) => (
    <input
      className="t-small"
      type="text"
      inputMode="numeric"
      aria-label={label}
      aria-invalid={wrong}
      autoComplete="off"
      maxLength={5}
      value={value}
      onChange={(e) => {
        set(e.currentTarget.value.trim())
        setWrong(false)
      }}
    />
  )
  return (
    <form
      className="site size"
      onSubmit={(e) => {
        e.preventDefault()
        const size = sizeOf(width, height)
        setWrong(!size)
        if (size) save(size)
      }}
    >
      {input('Width', width, setWidth)}
      <span className="t-small muted">×</span>
      {input('Height', height, setHeight)}
      <button
        className="at-tool t-small"
        disabled={width === String(own[0]) && height === String(own[1])}
      >
        Save
      </button>
    </form>
  )
}
function Place({ desk, move, working }: { desk: Desk; move: () => void; working: boolean }) {
  const [folder, setFolder] = useState<string>()
  const [message, setMessage] = useState('')
  useEffect(() => {
    desk.ask('libraryFolder').then(setFolder, (err) => setMessage(failure(err).message))
  }, [desk])
  return (
    <Line label="Library" path={folder} message={message}>
      <button
        className="at-tool t-small"
        aria-label="Move the library"
        disabled={working}
        onClick={move}
      >
        Move
      </button>
    </Line>
  )
}
function Backups({ desk, save }: { desk: Desk; save: () => Promise<unknown> }) {
  const [backups, setBackups] = useState<Backup[]>()
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const [open, setOpen] = useState(false)
  const load = () => desk.ask('backups').then(setBackups)
  const fail = (err: unknown) => setMessage(failure(err).message)
  useEffect(() => void load().catch(fail), [desk])
  async function make() {
    setBusy(true)
    setMessage('')
    try {
      await save()
      await desk.ask('makeBackup')
      await load()
    } catch (err) {
      fail(err)
    }
    setBusy(false)
  }
  const last = backups?.[0]
  return (
    <Line
      label="Backups"
      about={
        backups &&
        (last ? 'Mods, profiles and choices of ' + moment(last.time) : 'There are none yet')
      }
      message={message}
    >
      <button
        className="at-tool t-small"
        {...hint(
          'Keeps the lists and choices, but not the files of mods. Atrium does it once a day',
        )}
        disabled={busy}
        onClick={() => void make()}
      >
        Back up
      </button>
      <button
        className="at-tool t-small"
        aria-label="Restore a backup"
        disabled={busy || !last}
        onClick={() => setOpen(true)}
      >
        Restore
      </button>
      {open && (
        <Dialog title="Backups" className="at-prof at-backups" close={() => setOpen(false)}>
          <Copies
            backups={backups!}
            restore={async (name) => {
              await save()
              await desk.ask('restoreBackup', { name })
            }}
          />
          <footer>
            <button className="at-btn t-strong quiet cancel" onClick={() => setOpen(false)}>
              Close
            </button>
          </footer>
        </Dialog>
      )}
    </Line>
  )
}
// The library does not say whether it is on, but it is off after every start.
let detailed = false
function Detailed({ desk }: { desk: Desk }) {
  const [on, setOn] = useState(detailed)
  return (
    <Pair
      label="Detailed log"
      about="Details in Logs then has every step, until Atrium closes"
      options={{ on: 'On', off: 'Off' }}
      value={on ? 'on' : 'off'}
      set={(value) => {
        const next = value === 'on'
        void desk.ask('detailedLog', { on: next }).then(
          () => {
            detailed = next
            setOn(next)
          },
          () => undefined,
        )
      }}
    />
  )
}
/** Files about what the person solved, and the repository on GitHub that gets them. */
function Solved({ desk }: { desk: Desk }) {
  const [files, setFiles] = useState<Files>()
  const [inbox, setInbox] = useState<Inbox>()
  const [repository, setRepository] = useState('')
  const [token, setToken] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  async function attempt(task: () => Promise<unknown>) {
    setBusy(true)
    setMessage('')
    try {
      await task()
    } catch (err) {
      setMessage(failure(err).message)
    }
    setBusy(false)
  }
  const look = useCallback(async () => {
    setFiles(await desk.ask('solved'))
    setInbox(await desk.inbox({ type: 'status' }))
  }, [desk])
  useEffect(() => void look().catch((err) => setMessage(failure(err).message)), [look])
  const tell = (type: 'disconnect' | 'send' | 'newToken') =>
    void attempt(async () => {
      setInbox(await desk.inbox({ type }))
      setFiles(await desk.ask('solved'))
    })
  const connect = () =>
    void attempt(async () => {
      setInbox(await desk.inbox({ type: 'connect', repository, token }))
      setToken('')
    })
  const input = (label: string, value: string, set: (value: string) => void, type = 'text') => (
    <input
      className="t-small"
      type={type}
      placeholder={label}
      aria-label={label}
      autoComplete="off"
      spellCheck={false}
      maxLength={1000}
      disabled={busy}
      value={value}
      onChange={(e) => set(e.currentTarget.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && repository.trim() && token.trim()) connect()
      }}
    />
  )
  const waiting = files?.files ? count(files.files, 'file') + ' waiting' : 'No files waiting'
  const to = inbox?.repository
  return (
    <>
      <Pair
        label="Solved problems"
        about="Notes how you solved a crash or problem: the error, your changes and the versions"
        options={{ on: 'On', off: 'Off' }}
        value={files?.on ? 'on' : 'off'}
        disabled={!files || busy}
        set={(value) =>
          void attempt(async () =>
            setFiles(await desk.ask('collectSolved', { on: value === 'on' })),
          )
        }
      />
      {files && (files.on || files.files > 0 || to) && (
        <Line
          label="Send to GitHub"
          about={
            to
              ? `Each note becomes an issue in ${to}. ${waiting}`
              : `Each note becomes an issue in your repository. ${waiting}`
          }
          field={
            inbox &&
            !to && (
              <>
                {input('Owner/repository', repository, setRepository)}
                {input('Access token', token, setToken, 'password')}
              </>
            )
          }
          message={message || inbox?.problem}
        >
          {files.files > 0 && (
            <button
              className="at-tool t-small"
              disabled={busy}
              onClick={() => void attempt(() => desk.ask('solvedFolder'))}
            >
              Show files
            </button>
          )}
          {to ? (
            <>
              {inbox.problem && (
                <button className="at-tool t-small" disabled={busy} onClick={() => tell('send')}>
                  Try again
                </button>
              )}
              <button
                className="at-tool t-small"
                {...hint('Delete the token from this computer')}
                disabled={busy}
                onClick={() => tell('disconnect')}
              >
                Disconnect
              </button>
            </>
          ) : (
            <>
              <button
                className="at-tool t-small"
                {...hint('On GitHub, select only this repository. It needs Issues: Read and write')}
                disabled={busy}
                onClick={() => tell('newToken')}
              >
                Get a token
              </button>
              <button
                className="at-tool t-small"
                disabled={busy || !repository.trim() || !token.trim()}
                onClick={connect}
              >
                Connect
              </button>
            </>
          )}
        </Line>
      )}
    </>
  )
}
function Downloads({ nexus }: { nexus: NexusState }) {
  const { api, atOnce, act } = nexus
  if (!api) return <Line label="Downloads" about="Open the desktop app to download mods" />
  return (
    <Line label="Downloads" about="How many run at once. The others wait">
      <select
        className="t-small"
        aria-label="Downloads at once"
        disabled={!atOnce}
        value={atOnce ?? 5}
        onChange={(e) => void act({ type: 'atOnce', most: Number(e.currentTarget.value) })}
      >
        {Array.from({ length: 10 }, (_, i) => i + 1).map((n) => (
          <option key={n}>{n}</option>
        ))}
      </select>
    </Line>
  )
}
function Nexus({ nexus }: { nexus: NexusState }) {
  const { api, account, problem } = nexus
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  async function attempt(task: () => Promise<unknown>) {
    setBusy(true)
    setMessage('')
    try {
      await task()
      setKey('')
    } catch (err) {
      setMessage(failure(err).message)
    } finally {
      setBusy(false)
    }
  }
  if (!api) return <Line label="Nexus Mods" about="Open the desktop app to sign in" />
  // A key is there in all other cases, also when Nexus Mods cannot say whose it is.
  if (account !== null)
    return (
      <Line
        label="Nexus Mods"
        about={account && `${account.name}, ${account.premium ? 'Premium' : 'Free'}`}
        message={message || (!account && problem)}
      >
        {!account && problem && (
          <button
            className="at-tool t-small"
            disabled={busy}
            onClick={() => void attempt(nexus.check)}
          >
            Try again
          </button>
        )}
        {(account || problem) && (
          <button
            className="at-tool t-small"
            {...hint('Delete your key from this computer')}
            disabled={busy}
            onClick={() => void attempt(nexus.signOut)}
          >
            Sign out
          </button>
        )}
      </Line>
    )
  const signIn = () => void attempt(() => nexus.signIn(key))
  return (
    <Line
      label="Nexus Mods"
      message={message}
      field={
        <input
          className="t-small"
          type="password"
          placeholder="Personal API key"
          aria-label="Personal API key"
          autoComplete="off"
          spellCheck={false}
          maxLength={1000}
          disabled={busy}
          value={key}
          onChange={(e) => setKey(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && key.trim()) signIn()
          }}
        />
      }
    >
      <button
        className="at-tool t-small"
        {...hint('Open your account page on Nexus Mods. The personal key is at the bottom')}
        onClick={() => void api.open(null).catch((err) => setMessage(failure(err).message))}
      >
        Get a key
      </button>
      <button className="at-tool t-small" disabled={busy || !key.trim()} onClick={signIn}>
        Sign in
      </button>
    </Line>
  )
}

/** The websites whose downloads Atrium installs. It suggests none. */
function Platforms({ nexus }: { nexus: NexusState }) {
  const { api, list, setList } = nexus.sites
  /** The host of the site that gets another name, or nothing for a new one. */
  const [edit, setEdit] = useState<string | null>()
  const [message, setMessage] = useState('')
  const [used, setUsed] = useState(false)
  const [busy, setBusy] = useState(false)
  const add = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    api?.({ type: 'status' }).then(
      ({ used }) => setUsed(used),
      () => undefined,
    )
  }, [api])
  if (!api) return null
  function start(what: string | null) {
    setMessage('')
    setEdit(what)
  }
  function stop() {
    setMessage('')
    setEdit(undefined)
    // The button is back after the next draw.
    requestAnimationFrame(() => add.current?.focus())
  }
  function create(text: string) {
    const host = hostOf(text)
    if (!host) return setMessage('This isn’t a web address.')
    if (list.some((site) => site.host === host)) return setMessage('You already added this site.')
    setList([...list, { host, name: host }])
    stop()
  }
  function rename(site: Site, text: string) {
    const name = text.trim()
    if (!name) return setMessage('Type a name.')
    setList(list.map((own) => (own === site ? { ...own, name } : own)))
    stop()
  }
  async function signOut() {
    setBusy(true)
    setMessage('')
    try {
      setUsed((await api!({ type: 'signOut' })).used)
      setMessage('You are signed out of all sites.')
    } catch (err) {
      setMessage(failure(err).message)
    }
    setBusy(false)
    add.current?.focus()
  }
  const changed = () => setMessage('')
  return (
    <div className="row sites">
      <span className="k t-small muted">Browse platforms</span>
      <div className="v" />
      <div className="acts">
        {(used || list.length > 0) && (
          <button className="at-tool t-small" disabled={busy} onClick={() => void signOut()}>
            Sign out of all sites
          </button>
        )}
        {edit !== null && (
          <button
            ref={add}
            className="at-tool t-small"
            aria-label="Add a site"
            onClick={() => start(null)}
          >
            Add
          </button>
        )}
      </div>
      <div className="list">
        {list.map((site) =>
          edit === site.host ? (
            <SiteField
              key={site.host}
              label={'Name of ' + site.host}
              text={site.name}
              save={(text) => rename(site, text)}
              {...{ stop, changed }}
            />
          ) : (
            <div key={site.host} className="site">
              <span className="w">
                <span className="t-body">{site.name}</span>
                {site.name !== site.host && <span className="t-small muted">{site.host}</span>}
              </span>
              <button
                className="at-tool t-small"
                aria-label={'Rename ' + site.name}
                onClick={() => start(site.host)}
              >
                Rename
              </button>
              <button
                className="at-tool t-small"
                aria-label={'Remove ' + site.name}
                onClick={() => {
                  setList(list.filter((own) => own !== site))
                  stop()
                }}
              >
                Remove
              </button>
            </div>
          ),
        )}
        {edit === null && (
          <SiteField label="Web address" text="" save={create} {...{ stop, changed }} />
        )}
      </div>
      {message && (
        <p className="msg t-small" role="alert">
          {message}
        </p>
      )}
    </div>
  )
}
function SiteField({
  label,
  text,
  save,
  stop,
  changed,
}: {
  label: string
  text: string
  save: (text: string) => void
  stop: () => void
  changed: () => void
}) {
  const [value, setValue] = useState(text)
  const field = useRef<HTMLInputElement>(null)
  useEffect(() => field.current?.select(), [])
  return (
    <form
      className="site"
      onSubmit={(e) => {
        e.preventDefault()
        field.current?.focus()
        save(value)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') stop()
      }}
    >
      <input
        ref={field}
        className="t-small"
        type="text"
        aria-label={label}
        autoComplete="off"
        autoFocus
        spellCheck={false}
        maxLength={1000}
        value={value}
        onChange={(e) => {
          setValue(e.currentTarget.value)
          changed()
        }}
      />
      <button type="button" className="at-tool t-small" onClick={stop}>
        Cancel
      </button>
      <button className="at-tool t-small">Save</button>
    </form>
  )
}

/** Two choices, of which one is on. */
export function Two<T extends string>({
  label,
  options,
  value,
  disabled,
  set,
}: {
  label: string
  options: Record<T, string>
  value: T
  disabled?: boolean
  set: (value: T) => void
}) {
  const all = Object.keys(options) as T[]
  return (
    <div
      className="pair"
      role="radiogroup"
      aria-label={label}
      onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
        if (!e.key.startsWith('Arrow')) return
        e.preventDefault()
        const other = all.find((name) => name !== value)!
        set(other)
        e.currentTarget.querySelector<HTMLElement>(`[value=${other}]`)!.focus()
      }}
    >
      {all.map((name) => (
        <button
          key={name}
          className="t-small"
          role="radio"
          value={name}
          aria-checked={value === name}
          tabIndex={value === name ? 0 : -1}
          disabled={disabled}
          onClick={() => value !== name && set(name)}
        >
          {options[name]}
        </button>
      ))}
    </div>
  )
}
const Pair = <T extends string>({
  about,
  ...props
}: Parameters<typeof Two<T>>[0] & { about?: string }) => (
  <div className="row">
    <span className="k t-small muted">{props.label}</span>
    <div className="v">{about && <span className="t-small muted">{about}</span>}</div>
    <Two {...props} />
  </div>
)

const CATEGORIES = ['Game', 'Library', 'Downloads', 'App'] as const
export function Settings({
  at,
  theme,
  setTheme,
  size,
  sizes,
  setSize,
  save,
  replace,
  refresh,
  lock,
  variants,
  profile,
  monitor,
  ...props
}: SetupProps & {
  /** The open profile. */
  profile: string
  /** How large the main monitor is. */
  monitor?: () => Promise<Size | null>
  /** The category that another screen leads to. */
  at: string | undefined
  theme: Theme
  setTheme: (theme: Theme) => void
  /** Only where it can change. */
  size?: number
  /** Those that fit into the window. */
  sizes: number[]
  setSize: (size: number) => void
  /** Every version of a mod in the library. */
  variants: Variant[]
  /** Saves the open profile. */
  save: () => Promise<Target>
  /** Takes what the library made of it. */
  replace: (workspace: Brought['workspace']) => void
  refresh: () => Promise<unknown>
  /** Keeps the window open. */
  lock: (on: boolean) => void
}) {
  const { installed, choose, purge, working, desk, move } = props
  const [message, setMessage] = useState<ReactNode>()
  const [bringing, setBringing] = useState(false)
  const [category, setCategory] = useKept<string>('settings', 'Game')
  useEffect(() => {
    if (at) setCategory(at)
  }, [at, setCategory])
  const all = CATEGORIES.filter((name) => desk || name !== 'Library')
  const open = all.find((name) => name === category) ?? 'Game'
  const deployed = hasFiles(installed)
  useEffect(() => {
    if (!deployed) setMessage(undefined)
  }, [deployed])
  function change() {
    if (deployed)
      return setMessage(
        <>
          <span>Mods are still in this folder. Purge them first.</span>
          <button className="at-use t-small" disabled={working} onClick={purge}>
            Purge
          </button>
        </>,
      )
    setMessage(undefined)
    choose!().catch((err) => setMessage(trouble(err, move)))
  }
  const deploy = (
    <Line
      label="Deploy to"
      path={installed?.folder ?? undefined}
      about={
        installed?.game
          ? 'Your Skyrim folder. Only test builds of Atrium can deploy there'
          : installed?.folder
            ? 'A test folder on the drive of the library. Only test builds of Atrium can deploy to Skyrim itself'
            : 'Choose an empty test folder on the drive of the library. Only test builds of Atrium can deploy to Skyrim itself'
      }
      message={message}
    >
      {choose && (
        <button
          className="at-tool t-small"
          aria-label="Change the deploy folder"
          disabled={working}
          onClick={change}
        >
          {installed?.folder ? 'Change' : 'Choose'}
        </button>
      )}
    </Line>
  )
  return (
    <>
      <div className="at-tools at-logbar">
        <div>
          <div
            className="at-switch t-small"
            role="tablist"
            aria-label="Settings"
            onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
              const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
              if (!step) return
              const next = (all.indexOf(open) + step + all.length) % all.length
              setCategory(all[next])
              ;(e.currentTarget.children[next] as HTMLElement).focus()
            }}
          >
            {all.map((name) => (
              <button
                key={name}
                role="tab"
                aria-selected={name === open}
                tabIndex={name === open ? 0 : -1}
                onClick={() => setCategory(name)}
              >
                {name}
              </button>
            ))}
          </div>
        </div>
      </div>
      <section className="at-sheet at-set" role="tabpanel" aria-label={open}>
        {open === 'Game' && (
          <>
            <Game {...props} />
            {desk && <Version {...props} {...{ desk, variants, save, lock }} />}
            {desk && <Resolution {...{ desk, profile, monitor }} />}
            {deploy}
          </>
        )}
        {open === 'Library' && desk && (
          <>
            <Place {...{ desk, move, working }} />
            <Backups {...{ desk, save }} />
            <Line label="Import" about="Mods and profiles of Mod Organizer 2 or Vortex">
              <button
                className="at-tool t-small"
                aria-label="Import from another manager"
                disabled={working}
                onClick={() => setBringing(true)}
              >
                Import
              </button>
            </Line>
          </>
        )}
        {open === 'Downloads' && (
          <>
            <Nexus nexus={props.nexus} />
            {props.nexus.links === null ? (
              <Line label="Nexus links" about="Atrium can only open them on Windows" />
            ) : (
              <Pair
                label="Nexus links"
                about="What opens after “Mod manager download” on the website"
                options={{ on: 'Atrium', off: 'Other' }}
                value={props.nexus.links ? 'on' : 'off'}
                set={(value) => void props.nexus.act({ type: 'handleLinks', on: value === 'on' })}
              />
            )}
            <Pair
              label="Adult mods"
              options={{ show: 'Show', hide: 'Hide' }}
              value={props.nexus.adult ? 'show' : 'hide'}
              set={(value) => props.nexus.setAdult(value === 'show')}
            />
            <Downloads nexus={props.nexus} />
            <Platforms nexus={props.nexus} />
          </>
        )}
        {open === 'App' && (
          <>
            <Pair
              label="Theme"
              options={{ dark: 'Dark', light: 'Light' }}
              value={theme}
              set={setTheme}
            />
            {size && (
              <Line
                label="Size"
                about="Ctrl with + or − does the same. A larger window has room for larger sizes"
              >
                <select
                  className="t-small"
                  aria-label="Size"
                  value={size}
                  onChange={(e) => setSize(Number(e.currentTarget.value))}
                >
                  {sizes.map((one) => (
                    <option key={one} value={one}>
                      {Math.round(one * 100)}%
                    </option>
                  ))}
                </select>
              </Line>
            )}
            {desk && <Detailed desk={desk} />}
            {desk && <Solved desk={desk} />}
          </>
        )}
      </section>
      {bringing && (
        <BringOver
          {...{ desk: desk!, save, refresh, lock }}
          done={replace}
          close={() => setBringing(false)}
        />
      )}
    </>
  )
}

/** Only shown until the first Start. */
export function FirstStart({ start, ...props }: SetupProps & { start: () => void }) {
  return (
    <div className="at-first">
      <b className="t-title at-lockup">
        <Logo size={38} />
        <span>Atrium</span>
      </b>
      <section className="at-sheet at-set first" aria-label="Set up">
        <Game {...props} find />
        <Nexus nexus={props.nexus} />
      </section>
      <button className="at-btn t-strong primary start" onClick={start}>
        Start
      </button>
    </div>
  )
}
