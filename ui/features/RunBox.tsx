import { useEffect, useState } from 'react'
import { ChevronDown, Play, Settings2 } from 'lucide-react'
import type { LaunchAction, LauncherApi, LaunchState, Tool } from '../launcher'
import type { Target } from '../types'

type Program = { id: string; name: string; action: LaunchAction; problem: string }
const problems: Record<Tool['status'], string> = {
  ready: '',
  missing: 'This program was moved or deleted. Add it again in Launcher.',
  unsupported: 'This program does not run on this computer.',
}

function list({ game, platform, tools, checks }: LaunchState, dirty: boolean): Program[] {
  const blocked = checks.find((c) => c.level === 'blocked')
  const problem =
    platform !== 'Windows'
      ? 'Skyrim only runs on Windows.'
      : dirty
        ? 'Save or discard your changes first. The launch checks use the saved profile.'
        : blocked
          ? `A launch check failed. ${blocked.label}: ${blocked.detail}`
          : ''
  const play = (id: string, name: string, skse: boolean): Program[] => [
    { id, name, action: { type: 'runGame', skse }, problem },
  ]
  const installed = game?.valid && game.source !== 'demo'
  return [
    ...(installed && game.skse ? play('skse', 'SKSE', true) : []),
    ...(installed ? play('skyrim', 'Skyrim Special Edition', false) : []),
    ...tools.map(({ id, name, status }) => ({
      id,
      name,
      action: { type: 'runTool' as const, id },
      problem: problems[status],
    })),
  ]
}

// The program someone picked, for the next time this page opens.
let last = ''

export type RunBoxProps = {
  api: LauncherApi
  onBusy: (busy: boolean) => void
  setUp: () => void
}

export function RunBox({
  api,
  onBusy,
  setUp,
  target,
  dirty,
}: RunBoxProps & { target: Target; dirty: boolean }) {
  const { id, revision } = target
  const [state, setState] = useState<LaunchState>()
  const [picked, setPicked] = useState(last)
  const [status, setStatus] = useState('')
  const [error, setError] = useState('')
  const [running, setRunning] = useState(false)
  const [retry, setRetry] = useState(0)
  const explain = (err: unknown) =>
    setError((err as { message?: string })?.message || 'Atrium could not finish that. Try again.')

  useEffect(() => {
    let current = true
    setError('')
    api({ id, revision }, { type: 'status' })
      .then((next) => current && next && setState(next))
      .catch((err) => {
        if (!current) return
        setState(undefined)
        explain(err)
      })
    return () => {
      current = false
    }
  }, [api, id, revision, retry])

  const programs = state ? list(state, dirty) : []
  const program = programs.find((p) => p.id === picked) ?? programs[0]

  async function run({ name, action }: Program) {
    if (running) return
    setRunning(true)
    setError('')
    setStatus(
      action.type === 'runGame'
        ? 'Waiting for your confirmation. Atrium then checks every file, which can take minutes with a big mod list.'
        : 'Waiting for your confirmation…',
    )
    onBusy(true)
    let result = ''
    try {
      const next = await api({ id, revision }, action)
      if (next) {
        setState(next)
        result = `Started ${name}.`
      }
    } catch (err) {
      explain(err)
    }
    setStatus(result)
    setRunning(false)
    onBusy(false)
  }

  return (
    <div className="mo-run">
      <div className="mo-bar">
        <div className="profile-picker">
          <select
            className="profile-select"
            aria-label="Program to run"
            value={program?.id ?? ''}
            disabled={!program || running}
            onChange={(e) => {
              last = e.currentTarget.value
              setPicked(last)
              setStatus('')
              setError('')
            }}
          >
            {!program && <option value="">{state ? 'No programs yet' : 'Loading…'}</option>}
            {programs.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <ChevronDown size={14} aria-hidden="true" />
        </div>
        <button
          className="primary"
          aria-describedby="mo-run-note"
          disabled={!program || !!program.problem}
          // Disabling it for good would drop the focus while a dialog is open.
          aria-disabled={running}
          onClick={() => void run(program!)}
        >
          <Play /> Run
        </button>
        <button title="Choose the game folder and tools in Launcher" onClick={setUp}>
          <Settings2 /> Set up…
        </button>
      </div>
      <p className="mo-note" id="mo-run-note">
        {state && !program && 'Choose your Skyrim folder or add a tool to run it from here.'}
        {program?.action.type === 'runGame' &&
          'Atrium does not put your mods into the game folder yet. Skyrim starts with the files that are already there. '}
        {program?.problem && <b>{program.problem}</b>}
      </p>
      <p className="mo-note" role="status">
        {status}
      </p>
      {error && (
        <div className="priority-warning" role="alert">
          {error}
          {!state && <button onClick={() => setRetry(retry + 1)}>Retry</button>}
        </div>
      )}
    </div>
  )
}
