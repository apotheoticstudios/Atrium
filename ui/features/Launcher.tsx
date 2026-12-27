import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  CircleCheck,
  FileCog,
  FlaskConical,
  FolderInput,
  FolderOpen,
  FolderOutput,
  FolderSync,
  ListChecks,
  ListOrdered,
  OctagonX,
  PackageOpen,
  Plus,
  Save,
  Search,
  Trash2,
  TriangleAlert,
  Wrench,
} from 'lucide-react'
import type {
  Check,
  Group,
  Installation,
  LaunchAction,
  LauncherProps,
  LaunchState,
  Tool,
} from '../launcher'
import { bytes } from './format'
import './priority.css'
import './Launcher.css'

type Area = 'game' | 'checks' | 'folders' | 'tools'
const tasks: Record<LaunchAction['type'], { area: Area; text: string }> = {
  status: { area: 'game', text: 'Loading launcher status…' },
  choose: { area: 'game', text: 'Waiting for you to choose a folder…' },
  detect: { area: 'game', text: 'Looking in your Steam folders…' },
  demo: { area: 'game', text: 'Creating the demo installation…' },
  bindDemo: { area: 'game', text: 'Setting the Deployment folder…' },
  forget: { area: 'game', text: 'Clearing the saved path…' },
  check: { area: 'checks', text: 'Running checks…' },
  show: { area: 'folders', text: 'Opening the folder…' },
  import: { area: 'folders', text: 'Importing from the folder you choose…' },
  export: { area: 'folders', text: 'Exporting to the folder you choose…' },
  addTool: { area: 'tools', text: 'Waiting for you to choose an app…' },
  runTool: { area: 'tools', text: 'Waiting for your confirmation…' },
  runGame: { area: 'game', text: 'Waiting for your confirmation…' },
  removeTool: { area: 'tools', text: 'Removing the tool from this list…' },
}
const sources: Record<Installation['source'], string> = {
  steam: 'Found in Steam',
  manual: 'Chosen by you',
  demo: 'Offline demo',
}
const groups: { id: Group; label: string; about: string; icon: typeof Save }[] = [
  { id: 'saves', label: 'Saves', about: '.ess and .skse files', icon: Save },
  { id: 'ini', label: 'INI files', about: 'Skyrim, SkyrimPrefs and SkyrimCustom', icon: FileCog },
  {
    id: 'plugins',
    label: 'Plugin lists',
    about: 'plugins.txt and loadorder.txt',
    icon: ListOrdered,
  },
  { id: 'output', label: 'Tool output', about: 'Files made by modding tools', icon: PackageOpen },
]
const levels: Record<Check['level'], { label: string; icon: typeof Save }> = {
  ok: { label: 'OK', icon: CircleCheck },
  warning: { label: 'Warning', icon: TriangleAlert },
  blocked: { label: 'Blocked', icon: OctagonX },
}
const statuses: Record<Tool['status'], string> = {
  ready: 'Ready',
  missing: 'Missing',
  unsupported: 'Cannot run here',
}
const count = (n: number, noun: string) => `${n.toLocaleString()} ${noun}${n === 1 ? '' : 's'}`
const filesIn = (state: LaunchState | null | undefined, group: Group) =>
  state?.data?.groups.find((g) => g.group === group)

function summary({ checks, blockers }: LaunchState) {
  const warnings = checks.filter((c) => c.level === 'warning').length
  if (!blockers && !warnings) return 'No problems found.'
  return [blockers && count(blockers, 'blocker'), warnings && count(warnings, 'warning')]
    .filter(Boolean)
    .join(' · ')
}

export function Launcher({ api, selected, dirty, onBusy, goToDeployment }: LauncherProps) {
  const target = selected && { id: selected.id, revision: selected.revision }
  const key = JSON.stringify(target)
  const [view, setView] = useState<{ key: string; state: LaunchState }>()
  const [error, setError] = useState<{ key: string; area?: Area; text: string }>()
  const [done, setDone] = useState<{ key: string; area: Area; text: string }>()
  const [task, setTask] = useState<LaunchAction['type']>()
  const [reload, setReload] = useState(0)
  const serial = useRef(0)
  const pending = useRef(false)
  const origin = useRef<{ element: Element | null; area: Area }>(null)

  const fail = (err: unknown, area?: Area) => {
    const text =
      (err as { message?: string })?.message || 'Atrium could not finish that. Try again.'
    // A failed action says more than the failed status request that follows it.
    setError((now) => (!area && now?.key === key ? now : { key, area, text }))
  }
  // Only a new profile or revision reloads. A parent may pass a new api object on each render.
  useEffect(() => {
    const ticket = ++serial.current
    api(target, { type: 'status' })
      .then((state) => {
        if (ticket !== serial.current) return
        if (!state) throw new Error('Atrium could not read the launcher status.')
        setView({ key, state })
      })
      .catch((err) => {
        if (ticket !== serial.current) return
        setView(undefined)
        fail(err)
      })
    return () => {
      serial.current++
    }
  }, [key, reload])

  // A disabled or removed button loses focus. Return it to the button or its section.
  useEffect(() => {
    if (task || !origin.current) return
    const { element, area } = origin.current
    origin.current = null
    if (element === document.body || document.activeElement !== document.body) return
    ;(element as HTMLElement | null)?.focus()
    if (document.activeElement === document.body) document.getElementById('ln-' + area)?.focus()
  }, [task])

  async function run(
    action: LaunchAction,
    notice: (next: LaunchState | null) => string = () => '',
  ) {
    if (pending.current) return
    pending.current = true
    const { area } = tasks[action.type]
    const ticket = ++serial.current
    let settled = false
    origin.current = { element: document.activeElement, area }
    setTask(action.type)
    setError(undefined)
    setDone(undefined)
    onBusy(true)
    try {
      const next = await api(target, action)
      if (ticket === serial.current) {
        settled = true
        if (next) setView({ key, state: next })
        // Null means a cancelled dialog. Detect opens none, so there it means nothing was found.
        if (next || action.type === 'detect') setDone({ key, area, text: notice(next) })
      }
    } catch (err) {
      fail(err, area)
    } finally {
      pending.current = false
      setTask(undefined)
      onBusy(false)
      // Some files may be copied before a failure, or the profile may have changed. Read again.
      if (!settled) setReload((n) => n + 1)
    }
  }

  const problem = error?.key === key ? error : undefined
  if (!view)
    return (
      <div className="ln">
        <Intro />
        {problem ? (
          <div className="priority-warning" role="alert">
            {problem.text}
            <button
              onClick={() => {
                setError(undefined)
                setReload((n) => n + 1)
              }}
            >
              Retry
            </button>
          </div>
        ) : (
          <p role="status">{tasks.status.text}</p>
        )}
      </div>
    )

  // Until the new status arrives, the last one describes another profile or revision.
  const { state } = view
  const fresh = view.key === key
  const ready = fresh && !task
  const { game, platform, tools } = state
  const { checks, report } = fresh ? state : { checks: [], report: null }
  const data = fresh && selected ? state.data : null
  const mac = platform === 'macOS'
  const manager = mac ? 'Finder' : platform === 'Windows' ? 'Explorer' : 'the file manager'
  const blocked = !selected
    ? 'Create or select a profile first.'
    : dirty
      ? 'Save or discard your changes first. Checks use the saved profile.'
      : !game
        ? 'Choose a game folder or create the demo first.'
        : !game.valid
          ? 'Choose a working game folder before running checks.'
          : ''
  const feedback = (area: Area, idle = '') => (
    <>
      <p role="status" className="ln-status">
        {task && tasks[task].area === area
          ? tasks[task].text
          : (done?.key === key && done.area === area && done.text) || idle}
      </p>
      {problem?.area === area && (
        <div className="priority-warning" role="alert">
          {problem.text}
        </div>
      )}
    </>
  )

  function transfer(type: 'import' | 'export', group: Group, label: string) {
    const before = filesIn(state, group)
    void run({ type, group }, (next) => {
      if (type === 'export') return `Exported a copy of ${label} to a new folder.`
      // A blocked folder was not counted, so the number of new files is unknown.
      if (before?.problem) return `The import into ${label} finished.`
      const added = (filesIn(next, group)?.files ?? 0) - (before?.files ?? 0)
      return added > 0
        ? `Imported ${count(added, 'file')} into ${label}.`
        : `Nothing new to import into ${label}. Atrium skips other file types and files you already have.`
    })
  }
  const addTool = () =>
    void run({ type: 'addTool' }, (next) => {
      const added = next?.tools.find((tool) => !tools.some(({ id }) => id === tool.id))
      return added ? `Added ${added.name}.` : 'That app is already in the list.'
    })

  return (
    <div className="ln" aria-busy={!ready}>
      <Intro>
        <button disabled={!!task} onClick={goToDeployment}>
          <FolderSync /> Open Deployment
        </button>
      </Intro>
      <div className="ln-top">
        <section className="setting" aria-labelledby="ln-game">
          <div className="ln-head">
            <h2 id="ln-game" tabIndex={-1}>
              Game
            </h2>
            {game && (
              <span className={'ln-chip ' + (game.valid ? game.source : 'blocked')}>
                {game.valid ? sources[game.source] : 'Needs attention'}
              </span>
            )}
          </div>
          {game ? (
            <>
              {!game.valid && (
                <p className="ln-bad">
                  This is not a working Skyrim Special Edition folder. Choose it again or forget it.
                </p>
              )}
              <code>{game.folder}</code>
              {game.source === 'demo' ? (
                <p>
                  Use this test folder without Skyrim. Review and confirm file changes in
                  Deployment.
                </p>
              ) : (
                <dl>
                  <div>
                    <dt className="label">Version</dt>
                    <dd>{game.runtime ?? 'Unknown'}</dd>
                  </div>
                  <div>
                    <dt className="label">SKSE</dt>
                    <dd>{game.skse ? 'Found' : 'Not found'}</dd>
                  </div>
                </dl>
              )}
            </>
          ) : (
            <p>
              No game folder yet.{' '}
              {mac
                ? 'Choose a copy of your Windows installation'
                : 'Choose your Skyrim Special Edition folder'}
              , or use a local demo to try Atrium without the game.
            </p>
          )}
          {/* Each button keeps its own slot, so focus never lands on a different action. */}
          <div className="ln-buttons">
            <button
              className={game || mac ? undefined : 'primary'}
              disabled={!ready}
              onClick={() =>
                void run({ type: 'choose' }, (next) =>
                  next?.game?.valid ? 'Game folder saved.' : 'This folder needs attention.',
                )
              }
            >
              <FolderOpen /> {game ? 'Change folder' : 'Choose folder'}
            </button>
            <button
              disabled={!ready}
              onClick={() =>
                void run({ type: 'detect' }, (next) =>
                  next?.game?.source === 'steam'
                    ? 'Found Skyrim Special Edition in Steam.'
                    : 'Skyrim Special Edition is not in your local Steam folders.',
                )
              }
            >
              <Search /> Detect in Steam
            </button>
            {!game && (
              <button
                disabled={!ready}
                className={mac ? 'primary' : undefined}
                onClick={() =>
                  void run(
                    { type: 'demo' },
                    () => 'Demo selected. Run checks or use its Data folder for a test deployment.',
                  )
                }
              >
                <FlaskConical /> Use demo
              </button>
            )}
            {game?.source === 'demo' && (
              <button
                disabled={!ready || !game.valid}
                onClick={() =>
                  void run({ type: 'bindDemo' }, () => 'Deployment now uses the demo folder.')
                }
              >
                <FolderSync /> Use demo for deployment
              </button>
            )}
            {game && (
              <button
                disabled={!ready}
                title="Clears the saved path. Atrium does not delete any files."
                onClick={() =>
                  void run(
                    { type: 'forget' },
                    () => 'Path cleared. Atrium did not delete any files.',
                  )
                }
              >
                Forget
              </button>
            )}
          </div>
          {feedback('game')}
        </section>

        <section className="setting" aria-labelledby="ln-checks">
          <div className="ln-head">
            <h2 id="ln-checks" tabIndex={-1}>
              Launch checks
            </h2>
            <button
              className={game ? 'primary' : undefined}
              disabled={!ready || !!blocked}
              aria-describedby="ln-hint"
              onClick={() => void run({ type: 'check' })}
            >
              <ListChecks /> Run checks
            </button>
          </div>
          <p id="ln-hint">{blocked || 'Checks only read files. They never start the game.'}</p>
          {feedback('checks', checks.length ? summary(state) : '')}
          {checks.length > 0 && (
            <ul>
              {checks.map(({ label, detail, level }, i) => {
                const { label: name, icon: Icon } = levels[level]
                return (
                  <li key={i}>
                    <span className={'ln-chip ' + level}>
                      <Icon /> {name}
                    </span>
                    <div>
                      <b>{label}</b>
                      <small>{detail}</small>
                    </div>
                  </li>
                )
              })}
            </ul>
          )}
          {report && (
            <details open>
              <summary>Full report</summary>
              <pre tabIndex={0} role="region" aria-label="Full report">
                {report}
              </pre>
            </details>
          )}
        </section>
      </div>

      <section className="setting" aria-labelledby="ln-folders">
        <div className="ln-head">
          <h2 id="ln-folders" tabIndex={-1}>
            Profile folders
          </h2>
          {data && <span className="ln-dim">{selected?.name}</span>}
        </div>
        {!selected ? (
          <p>Create or select a profile to keep separate saves and settings for it.</p>
        ) : !fresh ? (
          <p>Loading folders…</p>
        ) : !data ? (
          <p>Atrium has no folders for this profile.</p>
        ) : (
          <>
            <p>
              Offline copies for this profile. Skyrim does not use them yet. Import never replaces a
              file.
            </p>
            <code>{data.folder}</code>
          </>
        )}
        {feedback('folders')}
        {data && (
          <ul>
            {groups.map(({ id, label, about, icon: Icon }) => {
              const info = filesIn(state, id)
              const show = `Show ${label} in ${manager}`
              return (
                <li key={id}>
                  <span className="tile">
                    <Icon />
                  </span>
                  <div>
                    <b>{label}</b>
                    <small>{info?.problem ?? about}</small>
                  </div>
                  {info?.problem ? (
                    <span className="ln-chip blocked">
                      <OctagonX /> Blocked
                    </span>
                  ) : (
                    <span className="ln-dim">
                      {info?.files
                        ? `${count(info.files, 'file')} · ${bytes(info.bytes)}`
                        : 'Empty'}
                    </span>
                  )}
                  <div className="actions">
                    <button
                      aria-label={'Import ' + label}
                      disabled={!ready}
                      onClick={() => transfer('import', id, label)}
                    >
                      <FolderInput /> Import
                    </button>
                    <button
                      aria-label={'Export ' + label}
                      disabled={!ready || !(info?.files || info?.problem)}
                      onClick={() => transfer('export', id, label)}
                    >
                      <FolderOutput /> Export
                    </button>
                    <button
                      className="icon"
                      aria-label={show}
                      title={show}
                      disabled={!ready}
                      onClick={() => void run({ type: 'show', group: id })}
                    >
                      <FolderOpen />
                    </button>
                  </div>
                </li>
              )
            })}
          </ul>
        )}
      </section>

      <section className="setting" aria-labelledby="ln-tools">
        <div className="ln-head">
          <h2 id="ln-tools" tabIndex={-1}>
            Tools
          </h2>
          {(mac || platform === 'Windows') && (
            <button disabled={!ready} onClick={addTool}>
              <Plus /> Add tool
            </button>
          )}
        </div>
        <p>
          {mac
            ? 'Add the Mac apps you mod with. You confirm each time before one opens. Windows programs only run on Windows.'
            : platform === 'Windows'
              ? 'Add the programs you mod with, such as LOOT or xEdit. You confirm each time before one starts.'
              : 'Atrium can only add tools on macOS and Windows so far.'}
        </p>
        {feedback('tools')}
        {tools.length > 0 ? (
          <ul>
            {tools.map(({ id, name, path, status }) => (
              <li key={id}>
                <span className="tile">
                  <Wrench />
                </span>
                <div>
                  <b>{name}</b>
                  <code>{path}</code>
                </div>
                <span className={'ln-chip ' + status}>{statuses[status]}</span>
                <div className="actions">
                  <button
                    aria-label={'Open ' + name}
                    disabled={!ready || status !== 'ready'}
                    onClick={() => void run({ type: 'runTool', id }, () => `Opened ${name}.`)}
                  >
                    Open
                  </button>
                  <button
                    className="icon remove"
                    aria-label={`Remove ${name} from this list`}
                    title="Remove from this list. Atrium does not delete the app."
                    disabled={!ready}
                    onClick={() =>
                      void run(
                        { type: 'removeTool', id },
                        () => `Removed ${name} from this list. Atrium did not delete the app.`,
                      )
                    }
                  >
                    <Trash2 />
                  </button>
                </div>
              </li>
            ))}
          </ul>
        ) : (
          <p className="ln-dim">No tools added.</p>
        )}
      </section>
    </div>
  )
}

function Intro({ children }: { children?: ReactNode }) {
  return (
    <div className="intro">
      <div>
        <h1>Launcher</h1>
        <p>
          Set up Skyrim and check your profile. Then start it, or a tool, from the Run box in Mod
          Organizer.
        </p>
      </div>
      {children}
    </div>
  )
}
