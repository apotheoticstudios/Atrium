import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import type { DeploymentState } from '../deployment'
import { Logo } from '../icons'
import type { LaunchAction, LaunchState } from '../launcher'
import { failure } from './failure'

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
}

function Line({
  label,
  path,
  about,
  message,
  children,
}: {
  label: string
  path?: string
  about?: string
  message?: ReactNode
  children?: ReactNode
}) {
  return (
    <div className="row">
      <span className="k t-small muted">{label}</span>
      <div className="v">
        {path && (
          <span className="t-path" title={path}>
            {path}
          </span>
        )}
        {about && <span className="t-small muted">{about}</span>}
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

function Game({ launch, act, onGame, find }: SetupProps & { find?: boolean }) {
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  const game = launch?.game
  async function change(...actions: LaunchAction['type'][]) {
    setBusy(true)
    setMessage('')
    try {
      let done: LaunchState | null = null
      for (const type of actions) done = await act({ type } as LaunchAction)
      if (done) onGame()
    } catch (err) {
      setMessage(failure(err).message)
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
          title="Use a made-up game folder to try Atrium out"
          disabled={busy}
          onClick={() => void change('demo', 'bindDemo')}
        >
          Use demo
        </button>
      )}
      <button
        className="at-tool t-small"
        title="Look in the Steam libraries"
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
        Change…
      </button>
    </Line>
  )
}
const Downloads = () => <Line label="Downloads" about="Atrium cannot watch a folder yet" />
const Nexus = () => <Line label="Nexus Mods" about="Atrium cannot sign in yet" />

export function Settings({
  theme,
  setTheme,
  ...props
}: SetupProps & { theme: Theme; setTheme: (theme: Theme) => void }) {
  const { installed, choose, purge, working } = props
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
    choose!().catch((err) => setMessage(failure(err).message))
  }
  const themes: [Theme, string][] = [
    ['dark', 'Dark'],
    ['light', 'Light'],
  ]
  return (
    <section className="at-sheet at-set" aria-label="Settings">
      <Game {...props} />
      <Line
        label="Deploy to"
        path={installed?.folder ?? undefined}
        about={
          installed?.folder
            ? 'A test folder. Atrium cannot deploy to Skyrim itself yet'
            : 'Choose an empty test folder. Atrium cannot deploy to Skyrim itself yet'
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
            {installed?.folder ? 'Change…' : 'Choose…'}
          </button>
        )}
      </Line>
      <Downloads />
      <Nexus />
      <Line label="Nexus links" about="Atrium cannot open Nexus links yet" />
      <div className="row">
        <span className="k t-small muted">Theme</span>
        <div />
        <div
          className="pair"
          role="radiogroup"
          aria-label="Theme"
          onKeyDown={(e: KeyboardEvent<HTMLElement>) => {
            if (!e.key.startsWith('Arrow')) return
            e.preventDefault()
            const other = theme === 'dark' ? 'light' : 'dark'
            setTheme(other)
            e.currentTarget.querySelector<HTMLElement>(`[value=${other}]`)!.focus()
          }}
        >
          {themes.map(([value, label]) => (
            <button
              key={value}
              className="t-small"
              role="radio"
              value={value}
              aria-checked={theme === value}
              tabIndex={theme === value ? 0 : -1}
              onClick={() => setTheme(value)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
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
        <Nexus />
      </section>
      <button className="at-btn t-strong primary start" onClick={start}>
        Start
      </button>
    </div>
  )
}
