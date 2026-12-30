import { useCallback, useEffect, useRef, useState } from 'react'
import {
  hasFiles,
  type Change,
  type DeploymentApi,
  type DeploymentPlan,
  type DeploymentState,
} from '../deployment'
import type { Progress, Target } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'
import { count, fileName, list } from './words'

type Kind = 'deploy' | 'purge'
export type Run = {
  kind: Kind | 'recover'
  percent: number
  cancellable: boolean
  cancelling: boolean
  /** Something starts after it, such as Skyrim. */
  before: boolean
  /** The last that Atrium said about it. */
  at?: Progress
}

/** Why no program can start meanwhile. */
export const HOLDS = {
  deploy: 'Wait until the deploy is done',
  purge: 'Wait until the purge is done',
  recover: 'Wait until the last deploy is undone',
}

type Stages = Record<string, [number, number]>
/** Atrium checks all this for the preview, and once more before it changes anything. */
const checks: Stages = {
  'Checking files': [0, 6],
  'Checking deployed files': [6, 5],
  'Checking backups': [11, 1],
}
// Where each stage begins and how much of the whole it is, so that the button only ever fills.
const stages: Stages = {
  ...checks,
  'Checking the folder': [24, 4],
  'Backing up files': [28, 7],
  'Copying files': [35, 40],
  'Moving files into place': [75, 18],
  'Restoring files': [0, 93],
  'Cleaning up': [93, 6],
}
function percent({ stage, done, total }: Progress, again: boolean) {
  const [from, size] = stages[stage] ?? [0, 0]
  const before = again && stage in checks ? 12 : 0
  return Math.floor(before + from + (total ? (done / total) * size : 0))
}

/** Deleted mods that can still be in the game, or files that a mod left there. */
export type Leaving = {
  /** Those that were on at the last deploy, or the files. */
  names: string[]
  what?: 'mod' | 'file'
  /** Their files, by `inGame`. */
  files: Set<string>
}
/** The path of a file without the folders that only some mods name. */
export const inGame = (path: string) => path.toLowerCase().replace(/^(root\/)?(data\/)?/, '')

/** Goes on after a deploy, or `bare` without one. */
type Next = (bare?: boolean) => unknown
/** Deploys and purges in one press. What gets in the way becomes a notice. */
export function useDeploy({
  api,
  state,
  onState,
  save,
  onDone,
  show,
  move,
  keep,
}: {
  api: DeploymentApi | undefined
  state: DeploymentState | undefined
  onState: (state: DeploymentState) => void
  /** Saves what is open and says which profile that is. */
  save: () => Promise<Target>
  onDone: (state: DeploymentState) => void
  show: (note: Note | null) => void
  /** Offers to move the library. */
  move: () => void
  /** How to make mods of these changed files, if that is possible. It answers with what it did. */
  keep: (paths: string[]) => Promise<(() => Promise<Note>) | undefined>
}) {
  const [run, setRun] = useState<Run | null>(null)
  const [stopped, setStopped] = useState<Note | null>(null)
  const running = useRef(false)
  const applying = useRef(false)
  /** What waits for the next deploy, also while a notice asks something. */
  const next = useRef<Next>(undefined)

  useEffect(() => {
    if (!api) return
    const sub = api.progress((update) =>
      setRun(
        (now) =>
          now && {
            ...now,
            percent: Math.max(now.percent, percent(update, applying.current)),
            cancellable: update.cancellable,
            at: update,
          },
      ),
    )
    return () => void sub.then((stop) => stop())
  }, [api])

  /** Files can only be linked within one drive. */
  const moving = { label: 'Move library', go: move }
  const stop = (note: Note) => {
    setStopped(note)
    show(note)
  }
  const begin = (kind: Run['kind']) =>
    setRun({
      ...{ kind, percent: 0, cancellable: false, cancelling: false },
      before: !!next.current,
    })
  /** The task answers `false` if a notice asks something first. */
  async function work(kind: Run['kind'], task: () => Promise<unknown>): Promise<void> {
    if (running.current) return
    running.current = true
    applying.current = false
    begin(kind)
    setStopped(null)
    show(null)
    let over = false
    try {
      over = (await task()) !== false
    } catch (err) {
      const { code, message } = failure(err)
      const now = await api!.status().catch(() => undefined)
      if (now) onState(now)
      if (code === 'CANCELLED') return void (next.current = undefined)
      const again = {
        label: 'Try again',
        go: () => void (kind === 'recover' ? recover(now!) : start(kind)),
      }
      if (now?.missing) stop(missing(now))
      else if (now?.recovery) stop(unfinished(now, message))
      else if (code === 'NO_TARGET') {
        const actions = [{ label: 'Choose folder', go: () => void choose() }]
        const note: Note = {
          kind: 'cross',
          title: 'Can’t deploy',
          text: 'Choose an empty folder to try it out. Only test builds of Atrium can deploy to Skyrim itself.',
          actions,
        }
        stop(note)
        const go = next.current
        const bare = () => {
          next.current = undefined
          void go!(true)
        }
        // The button Deploy shows the one above again, which starts nothing.
        if (go) show({ ...note, actions: [...actions, { label: 'Launch without mods', go: bare }] })
      } else {
        const actions = code === 'OTHER_DRIVE' ? [moving, again] : [again]
        stop({ kind: 'cross', title: `Can’t ${kind}`, text: message, actions })
      }
    } finally {
      running.current = false
      setRun(null)
    }
    if (!over || !next.current) return
    if (kind !== 'deploy') return start('deploy')
    const go = next.current
    next.current = undefined
    await go()
  }

  /** `settled` has the changed files that the person already decided about. `first` comes before.
   * With `leaving`, it only takes these mods out, or says that they are still there. */
  const start = (
    kind: Kind,
    settled?: Set<string>,
    first?: () => Promise<Note>,
    leaving?: Leaving,
  ) =>
    work(kind, async () => {
      const did = await first?.()
      const target = kind === 'deploy' ? await save() : null
      let plan = await api!.preview(target)
      const other = (c: Change) => c.before !== c.after && !leaving!.files.has(inGame(c.path))
      if (leaving && plan.changes.some(other)) {
        stays(leaving)
        return false
      }
      while (plan.blockers.length && plan.blockers.every((b) => b.action && settled?.has(b.path))) {
        onState(await api!.resolve(plan.id, null, plan.blockers[0].action!))
        plan = await api!.preview(target)
      }
      if (plan.blockers.length) {
        stop(await blocked(kind, plan))
        return false
      }
      applying.current = true
      const now = await api!.apply(plan.id).catch((err) => {
        if (!leaving || failure(err).code !== 'GAME_RUNNING') throw err
      })
      if (!now) {
        stays(leaving!, true)
        return false
      }
      onState(now)
      onDone(now)
      if (did) show(did)
    })

  function stays({ names, what = 'mod' }: Leaving, playing = false) {
    const one = names.length === 1
    const [is, them] = one ? ['is', 'it'] : ['are', 'them']
    if (!names.length) return
    show({
      kind: 'warning',
      title: `${one ? names[0] : count(names.length, what)} ${is} still in the game`,
      text: playing
        ? `Skyrim is running. The next Deploy or Launch takes ${them} out.`
        : `Deploy takes ${them} out, together with your other changes.`,
      actions: playing ? [] : [{ label: 'Deploy', go: () => void start('deploy') }],
    })
  }
  async function blocked(kind: Kind, { blockers, changes }: DeploymentPlan): Promise<Note> {
    const problems = blockers.filter((b) => !b.action)
    if (problems.length) {
      const [{ path, message }] = problems
      const more = problems.length > 1 ? ` ${count(problems.length - 1, 'more problem')}.` : ''
      return {
        kind: 'cross',
        title: `Can’t ${kind}`,
        text: (path ? path + ': ' : '') + message + more,
        actions: [{ label: 'Try again', go: () => void start(kind) }],
      }
    }
    const paths = blockers.map((b) => b.path)
    const one = paths.length === 1
    // The person left these in the folder with a purge, so the deploy has to manage them again.
    const left = blockers.filter((b) => b.code === 'RELEASED').map((b) => b.path)
    const gone = blockers.filter((b) => !b.actual && !left.includes(b.path)).length
    const make = kind === 'deploy' && !gone ? await keep(paths) : undefined
    const go = () => void start(kind, new Set(paths))
    const lost = gone === paths.length
    // Their mod is off or deleted, and nothing was there before it.
    const over = changes.filter((c) => c.operation === 'remove').map((c) => c.path)
    const unused = paths.every((path) => over.includes(path))
    const names = list(paths.map(fileName))
    const [is, them] = one ? ['is', 'it'] : ['are', 'them']
    const files = one ? 'file' : 'files'
    const what = lost
      ? `${names} ${one ? 'was' : 'were'} deleted from the game folder.`
      : `${names} ${is} different from when you last deployed.`
    const then =
      kind === 'purge'
        ? `Atrium will ${lost ? '' : `leave ${them} in the game folder and `}remove the rest.`
        : lost
          ? `Atrium can put ${them} back.`
          : make
            ? unused
              ? `Do you still want ${them} in the game?`
              : `Which ${one ? 'one' : 'ones'} do you want in the game?`
            : unused
              ? `Atrium can remove ${them} and keep a copy.`
              : `Atrium can put the original ${files} back and keep a copy of the change.`
    const label = lost
      ? `Put ${them} back`
      : unused
        ? `Remove ${them}`
        : `Use the original ${files}`
    const original = { label, go }
    const changed = {
      label: `Keep the changed ${files}`,
      go: () => void start(kind, new Set(left), make),
    }
    return {
      kind: 'warning',
      title: `${one ? 'A mod file' : count(paths.length, 'mod file')} ${lost ? is : one ? 'was' : 'were'} ${lost ? 'missing' : 'changed'}`,
      text: `${what} ${then}`,
      actions:
        kind === 'purge'
          ? [{ label: 'Purge the rest', go }]
          : !make
            ? [original]
            : unused
              ? [original, changed]
              : [changed, original],
      files: paths.length > 3 ? paths : undefined,
    }
  }

  const missing = ({ folder }: DeploymentState): Note => ({
    kind: 'cross',
    title: 'The deploy folder is gone',
    text: `Put ${folder} back, then try again. If you stop using it, Atrium forgets what it deployed there.`,
    actions: [
      {
        label: 'Try again',
        go: async () => {
          if (!(await check()) && next.current) await start('deploy')
        },
      },
      {
        label: 'Stop using it',
        go: () => void work('purge', async () => onState(await api!.forget())),
      },
    ],
  })
  const last = ({ recovery }: DeploymentState) => (recovery?.purge ? 'purge' : 'deploy')
  const unfinished = (now: DeploymentState, message: string): Note => ({
    kind: 'cross',
    title: `The last ${last(now)} is not undone yet`,
    text: message,
    actions: [{ label: 'Try again', go: () => void recover(now) }],
    files: now.recovery!.review ? now.recovery!.paths : undefined,
  })

  /** A deploy or purge that Atrium did not finish is undone before anything else. */
  const recover = (from: DeploymentState) =>
    work('recover', async () => {
      onState(await api!.recover(from.recovery!.id))
      show({
        kind: 'check',
        title: `The last ${last(from)} was interrupted`,
        text: 'Atrium put the folder back to how it was before.',
      })
    })
  /** Looks at the folder and puts right what it can. Answers whether there was anything to say. */
  async function check() {
    try {
      const now = await api!.status()
      onState(now)
      show(null)
      setStopped(null)
      if (now.missing && (hasFiles(now) || now.recovery)) stop(missing(now))
      else if (now.recovery?.review)
        stop(unfinished(now, 'Some files could not be put back. Close the programs that use them.'))
      else if (now.recovery) await recover(now)
      else return false
    } catch (err) {
      stop({ kind: 'cross', title: 'Can’t check the folder', text: failure(err).message })
    }
    return true
  }
  async function choose() {
    try {
      const now = await api!.choose()
      if (!now) return
      onState(now)
      await start('deploy')
    } catch (err) {
      const { code, message } = failure(err)
      const other = { label: 'Choose another', go: () => void choose() }
      const actions = code === 'OTHER_DRIVE' ? [moving, other] : [other]
      stop({ kind: 'cross', title: 'Can’t use this folder', text: message, actions })
    }
  }

  /** The person wants something else now, so nothing starts after it any more. */
  const alone =
    <A extends unknown[]>(go: (...args: A) => unknown) =>
    (...args: A) => {
      if (!running.current) next.current = undefined
      return go(...args)
    }
  return {
    run,
    /** A notice says why, and `press` shows it again. */
    stopped,
    folder: state?.folder,
    press: alone(() => (stopped ? show(stopped) : start('deploy'))),
    purge: alone(() => start('purge')),
    /** Takes deleted mods out of the game, but deploys no other changes that wait. */
    without: alone((leaving: Leaving, others: boolean) =>
      others ? stays(leaving) : start('deploy', undefined, undefined, leaving),
    ),
    check: alone(check),
    /** Deploys, and then does this. A notice in between only holds it up. */
    async before(go: Next) {
      next.current = go
      begin('deploy')
      if (!(await check())) await start('deploy')
      else if (!running.current) setRun(null)
    },
    /** Deploys after this, unless that answers false. What goes wrong with it is for the caller, who
     * also makes sure that nothing works yet. */
    async after(first: () => Promise<boolean>) {
      next.current = undefined
      running.current = true
      begin('deploy')
      setStopped(null)
      show(null)
      let goes = false
      try {
        goes = await first()
      } finally {
        running.current = false
        if (!goes) setRun(null)
      }
      if (goes) await start('deploy')
    },
    /** Whether it works right now, also before the page shows it. */
    works: () => running.current,
    /** A change to the profile may have solved it. */
    forgive: useCallback(() => setStopped(null), []),
    cancel: () => {
      next.current = undefined
      setRun((now) => now && { ...now, cancelling: true, before: false })
      void api!.cancel()
    },
  }
}
export type Deploy = ReturnType<typeof useDeploy>
