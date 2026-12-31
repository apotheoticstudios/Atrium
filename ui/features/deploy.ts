import { useCallback, useEffect, useRef, useState, type Dispatch, type SetStateAction } from 'react'
import {
  hasFiles,
  type DeploymentApi,
  type DeploymentPlan,
  type DeploymentState,
} from '../deployment'
import type { Updated } from '../requests'
import type { Progress, Target } from '../types'
import { unbuilt } from './builds'
import { failure } from './failure'
import type { Note } from './Notice'
import { people } from './dress'
import { count, fileName, list } from './words'

type Kind = 'deploy' | 'purge'
export type Run = {
  kind: Kind | 'recover'
  percent: number
  cancellable: boolean
  cancelling: boolean
  /** Something starts after it, such as Skyrim. */
  before: boolean
  /** What Atrium makes of the mods meanwhile, such as `Updating`. */
  makes?: string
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

/** Goes on after a deploy, or `bare` without one. */
type Next = (bare?: boolean) => unknown
/** Whether an update builds outfits, which can take long. With `ask` it stops before that. After a
 * `yes` some can be left for BodySlide, which the person allows or does `without`. */
export type Build = 'yes' | 'bodySlide' | 'without' | 'no' | 'ask'
/** Who wants it: a deploy never waits for outfits, Launch asks, and the button Update is a yes. */
type Asker = 'deploy' | 'launch' | 'update'
/** Outfits, clothes and looks are one more round each, and the last one finds nothing. */
const ROUNDS = 6
const MADE = 'outfits, clothes and looks'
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
  update,
  stopUpdate,
  refused,
}: {
  api: DeploymentApi | undefined
  state: DeploymentState | undefined
  onState: (state: DeploymentState) => void
  /** Saves what is open and says which profile that is. */
  save: () => Promise<Target>
  onDone: (state: DeploymentState) => void
  show: Dispatch<SetStateAction<Note | null>>
  /** Offers to move the library. */
  move: () => void
  /** How to make mods of these changed files, if that is possible. It answers with what it did. */
  keep: (paths: string[]) => Promise<(() => Promise<Note>) | undefined>
  /** One step of an update of the open profile. Nothing comes back if the person said no to
   * BodySlide. */
  update: (build: Build) => Promise<Updated | null>
  stopUpdate: () => void
  /** Whether the person did not want to build just these outfits before, and a way to keep that. */
  refused: { has: (reads: string) => boolean; add: (reads: string) => void }
}) {
  const [run, setRun] = useState<Run | null>(null)
  const [stopped, setStopped] = useState<Note | null>(null)
  const running = useRef(false)
  const applying = useRef(false)
  /** What waits for the next deploy, also while a notice asks something. */
  const next = useRef<Next>(undefined)
  const asker = useRef<Asker>('deploy')
  /** What did not work in an update. It matters more than what the next one says. */
  const trouble = useRef<Note>(undefined)
  /** Cancel can come between two steps of an update, when nothing hears it. */
  const cancelled = useRef(false)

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
    trouble.current = undefined
    cancelled.current = false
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
    const { current: wrong } = trouble
    if (wrong) show((now) => (now?.kind === 'cross' ? now : wrong))
  }

  /** Puts the files in place or takes them away. It answers `false` if a notice says why not. */
  async function put(kind: Kind, settled?: Set<string>) {
    const target = kind === 'deploy' ? await save() : null
    let plan = await api!.preview(target)
    while (plan.blockers.length && plan.blockers.every((b) => b.action && settled?.has(b.path))) {
      onState(await api!.resolve(plan.id, null, plan.blockers[0].action!))
      plan = await api!.preview(target)
    }
    if (plan.blockers.length) {
      stop(await blocked(kind, plan))
      return false
    }
    applying.current = true
    const now = await api!.apply(plan.id)
    onState(now)
    onDone(now)
    return true
  }
  /** `settled` has the changed files that the person already decided about. `first` comes before. */
  const start = (kind: Kind, settled?: Set<string>, first?: () => Promise<Note>) =>
    work(kind, async () => {
      const did = await first?.()
      if (!(await put(kind, settled))) return false
      if (did) show(did)
      if (kind === 'deploy') return refresh()
    })

  /** What is deployed has new mods for outfits, clothes and looks, so Atrium makes these again and
   * deploys once more. It answers `false` if a notice asks something first. */
  async function refresh(build: Build = asker.current === 'deploy' ? 'no' : 'ask') {
    const making = (build: Build) =>
      setRun(
        (now) =>
          now && {
            ...now,
            makes: build === 'yes' ? 'Building outfits' : 'Updating',
            cancellable: true,
          },
      )
    const made: string[] = []
    let [changed, lost, left] = [false, 0, 0]
    let news: Updated['news'] = null
    const make = async () => {
      const step = await update(build)
      if (build !== 'yes' || !step?.outfits || cancelled.current) return step
      const all = await update('bodySlide')
      if (all) return all
      left = step.outfits.count
      return update('without')
    }
    let failed: Updated['failed'] = null
    for (let round = 0; round < ROUNDS && !failed; round++) {
      making(build)
      let step: Updated | null
      try {
        step = await make()
      } catch (err) {
        const { code, message } = failure(err)
        if (code === 'CANCELLED') throw err
        // The person changed the profile meanwhile.
        if (code === 'STALE_PROFILE') continue
        step = {
          made: null,
          outfits: null,
          news: null,
          lost: 0,
          failed: { makes: MADE, message, off: false },
        }
      }
      if (cancelled.current) throw { code: 'CANCELLED', message: 'Cancelled.' }
      const outfits = step?.outfits
      if (build === 'ask' && outfits) {
        if (asker.current === 'launch' && !refused.has(outfits.reads)) {
          show(question(outfits.count, outfits.reads))
          return false
        }
        build = asker.current === 'update' ? 'yes' : 'no'
        continue
      }
      const last = !step?.made && build !== 'yes'
      build = 'no'
      lost += step?.lost ?? 0
      news = step?.news ?? news
      failed = step?.failed ?? null
      if (step?.made) made.push(step.made)
      changed ||= !!step?.made || !!failed?.off
      if (last) break
    }
    if (failed) {
      const { makes, message, off } = failed
      const then = off
        ? `The last ${makes} are disabled for now, because Skyrim would not start with them.`
        : `The last ${makes} stay as they are.`
      const title = `Can’t update the ${makes}`
      trouble.current = { kind: 'warning', title, text: `${message} ${then}` }
    } else if (lost) {
      const title = `${count(lost, 'outfit')} failed`
      const text = 'Open the Outfit builder in Tools to see why.'
      trouble.current = { kind: 'warning', title, text }
    } else if (left) {
      trouble.current = unbuilt(left, 'Open the Outfit builder in Tools to start it.')
    }
    if (changed) {
      applying.current = false
      begin('deploy')
      if (!(await put('deploy'))) return false
    }
    if (trouble.current) show(trouble.current)
    else if (made.length) {
      const title = `Updated the ${list(made)}`
      const text = news
        ? news.people
          ? `${people(news.people)} now ${news.people === 1 ? 'wears' : 'wear'} something from ${list(news.mods)}.`
          : 'Nobody gets new clothes any more. Open NPC clothing to see why.'
        : 'They fit the mods of this profile again.'
      show((now) => now ?? { kind: 'check', title, text })
    }
  }
  /** Before Skyrim starts without the newest outfits. */
  function question(news: number, reads: string): Note {
    const go = (build: Build) => () => void work('deploy', () => refresh(build))
    return {
      kind: 'warning',
      title: news
        ? `${count(news, 'outfit')} ${news === 1 ? 'is' : 'are'} new`
        : 'Outfits are out of date',
      text: news
        ? 'Build them now so they fit your body?'
        : 'They no longer match your mods. Update them now?',
      actions: [
        { label: news ? 'Build first' : 'Update first', go: go('yes') },
        {
          label: 'Launch anyway',
          go: () => {
            refused.add(reads)
            go('no')()
          },
        },
      ],
    }
  }

  async function blocked(kind: Kind, { blockers }: DeploymentPlan): Promise<Note> {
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
            ? `Which ${one ? 'one' : 'ones'} do you want in the game?`
            : `Atrium can put the original ${files} back and keep a copy of the change.`
    const original = { label: lost ? `Put ${them} back` : `Use the original ${files}`, go }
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
          : make
            ? [changed, original]
            : [original],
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
      if (!running.current) {
        next.current = undefined
        asker.current = 'deploy'
      }
      return go(...args)
    }
  return {
    run,
    /** A notice says why, and `press` shows it again. */
    stopped,
    folder: state?.folder,
    press: alone(() => (stopped ? show(stopped) : start('deploy'))),
    purge: alone(() => start('purge')),
    check: alone(check),
    /** Makes everything again that Atrium made of the mods, and then does this. The profile has to
     * be deployed. */
    async update(by: Asker, go?: Next) {
      if (running.current) return
      next.current = go
      asker.current = by
      await work('deploy', () => refresh())
    },
    /** Deploys, and then does this. A notice in between only holds it up. */
    async before(go: Next, by: Asker = 'deploy') {
      next.current = go
      asker.current = by
      begin('deploy')
      if (!(await check())) await start('deploy')
      else if (!running.current) setRun(null)
    },
    /** Deploys after this, unless that answers false. What goes wrong with it is for the caller, who
     * also makes sure that nothing works yet. */
    async after(first: () => Promise<boolean>) {
      next.current = undefined
      asker.current = 'deploy'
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
      cancelled.current = true
      setRun((now) => now && { ...now, cancelling: true, before: false })
      if (run?.makes) stopUpdate()
      else void api!.cancel()
    },
  }
}
export type Deploy = ReturnType<typeof useDeploy>
