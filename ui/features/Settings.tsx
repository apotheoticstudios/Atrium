import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import type { DeploymentState } from '../deployment'
import { Logo } from '../icons'
import type { LaunchAction, LaunchState } from '../launcher'
import type { Desk } from '../requests'
import { failure } from './failure'
import { hint } from './Hint'
import type { Nexus as NexusState } from './nexus'

export type Theme = 'dark' | 'light'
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

function Game({ launch, act, onGame, move, find }: SetupProps & { find?: boolean }) {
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
          : [game.runtime, game.skse ? 'SKSE' : 'no SKSE'].filter(Boolean).join(', ')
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
const Downloads = () => <Line label="Downloads" about="Atrium cannot watch a folder yet" />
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
            {...hint('Deletes your key from this computer')}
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
        {...hint('Opens your account page on Nexus Mods. The personal key is at the bottom')}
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
const Pair = <T extends string>(props: Parameters<typeof Two<T>>[0]) => (
  <div className="row">
    <span className="k t-small muted">{props.label}</span>
    <div />
    <Two {...props} />
  </div>
)

export function Settings({
  theme,
  setTheme,
  ...props
}: SetupProps & { theme: Theme; setTheme: (theme: Theme) => void }) {
  const { installed, choose, purge, working, desk, move } = props
  const [message, setMessage] = useState<ReactNode>()
  const deployed = !!installed?.deployed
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
  return (
    <section className="at-sheet at-set" aria-label="Settings">
      <Game {...props} />
      {desk && <Place {...{ desk, move, working }} />}
      <Line
        label="Deploy to"
        path={installed?.folder ?? undefined}
        about={
          installed?.folder
            ? 'A test folder on the drive of the library. Atrium cannot deploy to Skyrim itself yet'
            : 'Choose an empty test folder on the drive of the library. Atrium cannot deploy to Skyrim itself yet'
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
      <Downloads />
      <Nexus nexus={props.nexus} />
      {props.nexus.links === null ? (
        <Line label="Nexus links" about="Atrium can only open them on Windows" />
      ) : (
        <Pair
          label="Nexus links"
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
      <Pair label="Theme" options={{ dark: 'Dark', light: 'Light' }} value={theme} set={setTheme} />
    </section>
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
        <Downloads />
        <Nexus nexus={props.nexus} />
      </section>
      <button className="at-btn t-strong primary start" onClick={start}>
        Start
      </button>
    </div>
  )
}
