import type { CSSProperties, ReactNode } from 'react'
import type { OpenRun } from '../history'
import { Icon, Logo, type IconName } from '../icons'
import type { Run } from './deploy'
import { hint } from './Hint'
import { count } from './words'

export const pages = {
  library: 'Library',
  browse: 'Browse',
  downloads: 'Downloads',
  collections: 'Collections',
  profiles: 'Profiles',
  mods: 'Mods',
  plugins: 'Plugins',
  conflicts: 'Conflicts',
  problems: 'Problems',
  tools: 'Tools',
  logs: 'Logs',
  settings: 'Settings',
}
export type Page = keyof typeof pages
const shared: Page[] = ['library', 'browse', 'downloads', 'collections', 'profiles']
const own: Page[] = ['mods', 'plugins', 'conflicts', 'problems', 'tools', 'logs']

export type Pin = {
  id: string
  name: string
  mark: ReactNode
  busy: boolean
  go: () => void
  off?: string
}

export function Sidebar({
  page,
  go,
  profile,
  unresolved,
  stopping,
  deploy,
  pins,
  launch,
}: {
  page: Page
  go: (page: Page) => void
  profile: string | undefined
  unresolved: number
  /** How many problems keep Skyrim from starting. */
  stopping: number
  deploy: {
    run: Run | null
    stopped: boolean
    /** The folder matches the profile. */
    done: boolean
    /** Why there is nothing to deploy. */
    off?: string
    changes: number
    press: () => void
    cancel: () => void
  }
  pins: Pin[]
  launch: { busy: boolean; running?: OpenRun; title: string; go: () => void }
}) {
  const link = (key: Page) => {
    const number = { conflicts: unresolved, problems: stopping }[key as string]
    const words = key === 'conflicts' ? 'to resolve' : `stop${number === 1 ? 's' : ''} Skyrim`
    const left = number ? `${number.toLocaleString('en-US')} ${words}` : undefined
    const gear = key === 'settings'
    return (
      <a
        key={key}
        href={'#' + key}
        className={gear ? 'gear' : 't-strong' + (left ? ' alert' : '')}
        aria-current={key === page ? 'page' : undefined}
        aria-label={gear ? 'Settings' : left && `${pages[key]}, ${left}`}
        {...hint(gear ? 'Settings' : left)}
        onClick={(e) => {
          e.preventDefault()
          go(key)
        }}
      >
        <Icon name={key === 'problems' ? 'warning' : key} />
        {!gear && ' ' + pages[key]}
      </a>
    )
  }
  return (
    <nav className="at-court" aria-label="Main">
      <div className="top">
        <b className="t-title at-lockup">
          <Logo size={22} />
          <span>Atrium</span>
        </b>
        {link('settings')}
      </div>
      {shared.map(link)}
      <hr />
      {profile !== undefined && (
        <p className="at-who t-small" data-hint={profile}>
          <span className="sr">Active profile: </span>
          {profile}
        </p>
      )}
      {own.map(link)}
      <DeployButton {...deploy} />
      <div className="at-pins" role="group" aria-label="Tools">
        {pins.map((pin) => (
          <button
            key={pin.id}
            {...hint(pin.off ?? pin.name)}
            aria-label={pin.id === 'purge' ? pin.name : 'Run ' + pin.name}
            aria-busy={pin.busy}
            disabled={!!pin.off}
            onClick={pin.go}
          >
            {pin.mark}
          </button>
        ))}
      </div>
      <button
        className="at-launch t-strong"
        disabled={launch.busy}
        {...hint(
          launch.running
            ? launch.running.hung
              ? 'Skyrim does not respond'
              : 'Skyrim is running'
            : launch.busy
              ? 'Skyrim starts after that'
              : launch.title,
        )}
        onClick={launch.go}
      >
        <Icon name="run" />
        <span>{launch.running ? 'Running' : launch.busy ? CHECKING : 'Launch'}</span>
      </button>
    </nav>
  )
}

const doing = { deploy: 'Deploying', purge: 'Purging', recover: 'Undoing' }
/** Large profiles take a while, and only one check runs at a time. */
const CHECKING = 'Checking files'

function DeployButton({
  run,
  stopped,
  done,
  off,
  changes,
  press,
  cancel,
}: Parameters<typeof Sidebar>[0]['deploy']) {
  const button = (
    icon: IconName,
    label: string,
    title: string,
    { state = '', disabled = false, go = press, style = {} as CSSProperties } = {},
  ) => (
    <button
      className={`at-deploy ${state} t-strong`}
      {...hint(title)}
      disabled={disabled}
      style={style}
      onClick={go}
    >
      <Icon name={icon} />
      <span>{label}</span>
    </button>
  )
  if (run) {
    const canStop = run.cancellable && !run.cancelling
    return button(
      run.kind === 'purge' ? 'purge' : 'deployment',
      run.cancelling
        ? 'Cancelling'
        : run.percent || run.kind === 'recover'
          ? `${doing[run.kind]} ${run.percent}%`
          : CHECKING,
      canStop ? 'Press to cancel' : 'Atrium has to finish this step',
      {
        state: 'busy',
        disabled: !canStop,
        go: cancel,
        style: { '--at': run.percent + '%' } as CSSProperties,
      },
    )
  }
  if (stopped) return button('cross', 'Can’t deploy', 'Show why', { state: 'stop' })
  if (done)
    return button('check', 'Deployed', 'The folder matches this profile', { disabled: true })
  if (off) return button('deployment', 'Deploy', off, { disabled: true })
  return button('deployment', 'Deploy', changes ? 'Deploy ' + count(changes, 'change') : '')
}
