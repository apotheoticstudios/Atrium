import type { CSSProperties, ReactNode } from 'react'
import type { OpenRun } from '../history'
import { Icon, Logo, type IconName } from '../icons'
import { HOLDS, type Run } from './deploy'
import type { Note } from './Notice'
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
  menus: 'Mod settings',
  outfits: 'Outfits',
  clothing: 'NPC clothing',
  conflicts: 'Conflicts',
  problems: 'Problems',
  tools: 'Tools',
  logs: 'Logs',
  settings: 'Settings',
}
export type Page = keyof typeof pages
const shared: Page[] = ['library', 'browse', 'downloads', 'collections', 'profiles']
const own: Page[] = [
  'mods',
  'plugins',
  'menus',
  'outfits',
  'clothing',
  'conflicts',
  'problems',
  'tools',
  'logs',
]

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
  covered,
  menus,
  outfits,
  clothing,
  unresolved,
  stopping,
  halted,
  deploy,
  pins,
  launch,
}: {
  page: Page
  go: (page: Page) => void
  profile: string | undefined
  /** Another profile opens in place of the pages, so none of them can. */
  covered: boolean
  /** The program for the settings of mods is there. */
  menus: boolean
  /** Nothing if the program for them is not there, and otherwise whether some have to be built. */
  outfits: boolean | undefined
  /** The same for the clothing of NPCs. */
  clothing: boolean | undefined
  unresolved: number
  /** How many problems keep Skyrim from starting. */
  stopping: number
  /** How many collections are not installed completely, and wait. */
  halted: number
  deploy: {
    run: Run | null
    /** What kind of note says why. A warning only has a question. */
    stopped?: Note['kind']
    /** The folder matches the profile. */
    done: boolean
    /** Why there is nothing to deploy. */
    off?: string
    /** Unknown at first, and 0 if Atrium cannot count them. */
    changes: number | undefined
    press: () => void
    cancel: () => void
  }
  pins: Pin[]
  launch: {
    busy: boolean
    /** Nothing is in the way any more. */
    ready: boolean
    running?: OpenRun
    title: string
    go: () => void
  }
}) {
  const link = (key: Page) => {
    const waits = ['collections', 'outfits', 'clothing'].includes(key)
    const number = { conflicts: unresolved, problems: stopping, collections: halted }[key as string]
    const words = waits
      ? 'not finished'
      : key === 'conflicts'
        ? 'to resolve'
        : `stop${number === 1 ? 's' : ''} Skyrim`
    const left =
      key === 'outfits' && outfits
        ? 'new ones to build'
        : key === 'clothing' && clothing
          ? 'not saved yet'
          : number
            ? `${number.toLocaleString('en-US')} ${words}`
            : undefined
    const gear = key === 'settings'
    return (
      <a
        key={key}
        href={'#' + key}
        className={gear ? 'gear' : 't-strong' + (left && !waits ? ' alert' : '')}
        aria-current={key === page ? 'page' : undefined}
        aria-label={gear ? 'Settings' : left && `${pages[key]}, ${left}`}
        aria-disabled={covered || undefined}
        {...hint(covered ? HOLDS.deploy : gear ? 'Settings' : left)}
        onClick={(e) => {
          e.preventDefault()
          if (!covered) go(key)
        }}
      >
        <Icon name={key === 'problems' ? 'warning' : key} />
        {!gear && ' ' + pages[key]}
        {waits && left && <i className="news" />}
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
      {own
        .filter(
          (key) =>
            (key !== 'menus' || menus) &&
            (key !== 'outfits' || outfits !== undefined) &&
            (key !== 'clothing' || clothing !== undefined),
        )
        .map(link)}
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
      <LaunchButton {...launch} run={deploy.run} />
    </nav>
  )
}

const doing = { deploy: 'Deploying', purge: 'Purging', recover: 'Undoing' }
/** Large profiles take a while, and only one check runs at a time. */
const CHECKING = 'Checking files'
const far = (run: Run) =>
  run.percent || run.kind === 'recover' ? `${doing[run.kind]} ${run.percent}%` : CHECKING
const filled = (run: Run) => ({ '--at': run.percent + '%' }) as CSSProperties

function LaunchButton({
  run,
  busy,
  ready,
  running,
  title,
  go,
}: Parameters<typeof Sidebar>[0]['launch'] & { run: Run | null }) {
  const first = run?.before ? run : undefined
  const said = running
    ? running.hung
      ? 'Skyrim does not respond'
      : 'Skyrim is running'
    : run?.cancelling
      ? 'Atrium stops the deploy first'
      : busy || first
        ? 'Skyrim starts after that'
        : run
          ? HOLDS[run.kind]
          : title
  return (
    <button
      className={`at-launch ${first ? 'busy' : ''} t-strong`}
      disabled={busy || !!run}
      {...hint(said)}
      style={first && filled(first)}
      onClick={go}
    >
      <Icon name="run" />
      <span>
        {running
          ? 'Running'
          : first
            ? far(first)
            : ready
              ? 'Launching'
              : busy
                ? CHECKING
                : 'Launch'}
      </span>
    </button>
  )
}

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
    {
      state = '',
      disabled = false,
      go = press,
      style = {} as CSSProperties,
      // What is new, as a number or without one.
      news = undefined as string | undefined,
    } = {},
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
      {news !== undefined && <i data-news={news} aria-hidden />}
    </button>
  )
  if (run) {
    const canStop = run.cancellable && !run.cancelling
    // Launch says how far it is then.
    const word = run.before ? (canStop ? 'Cancel' : doing[run.kind]) : far(run)
    return button(
      run.kind === 'purge' ? 'purge' : 'deployment',
      run.cancelling ? 'Cancelling' : word,
      canStop ? 'Press to cancel' : 'Atrium has to finish this step',
      {
        state: run.before ? '' : 'busy',
        disabled: !canStop,
        go: cancel,
        style: filled(run),
      },
    )
  }
  if (stopped === 'warning')
    return button('warning', 'Deploy', 'Atrium has a question first', { state: 'ask' })
  if (stopped) return button('cross', 'Can’t deploy', 'Show why', { state: 'stop' })
  if (done)
    return button('check', 'Deployed', 'The folder matches this profile', { disabled: true })
  if (off) return button('deployment', 'Deploy', off, { disabled: true })
  if (changes === undefined) return button('deployment', 'Deploy', '')
  return button(
    'deployment',
    'Deploy',
    changes ? 'Deploy ' + count(changes, 'change') : 'The folder does not match this profile yet',
    { news: changes ? changes.toLocaleString('en-US') : '' },
  )
}
