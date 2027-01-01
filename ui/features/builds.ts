import { useCallback, useEffect, useRef, useState, type Dispatch, type SetStateAction } from 'react'
import { useKept } from '../kept'
import type { Choice, OutfitAnswers, Outfits } from '../outfits'
import type { Desk } from '../requests'
import type { Progress, Target } from '../types'
import { failure, type Failure } from './failure'
import type { Note } from './Notice'
import { useTask } from './task'
import { count, lasted } from './words'

/** Why nothing else can change the game folder meanwhile. */
export const BUILDING = 'Wait until the outfits are built'
/** After a no to BodySlide. */
export const unbuilt = (left: number, then: string): Note => ({
  kind: 'warning',
  title: `${count(left, 'outfit')} not built`,
  text: `Only BodySlide can build ${left === 1 ? 'it' : 'these'}. ${then}`,
})
const NONE: Choice = { bodies: [], presets: {} }
const isEmpty = ({ presets, ...lists }: Choice) =>
  !Object.keys(presets).length && Object.values(lists).every((all) => !all?.length)
// Presets of several bodies often have the same name, so each says for which one it is.
const sent = ({ presets, ...rest }: Choice): OutfitAnswers => ({
  ...rest,
  presets: Object.entries(presets).map(([body, preset]) => `${body}=${preset}`),
})

const read = ({ presets, ...rest }: OutfitAnswers): Choice => ({
  ...rest,
  presets: Object.fromEntries(
    presets.map((one) => [one.split('=', 1)[0], one.slice(one.indexOf('=') + 1)]),
  ),
})

const RESTORED = 'Previous build restored'
const BACK = 'Its outfits and choices are back.'

/** The same choices always give the same text. */
const written = ({ sets = [], prefer = [], leave = [], off = [], ...rest }: Choice) => {
  const { bodies, presets } = sent(rest)
  return JSON.stringify([bodies, presets, sets, prefer, leave, off].map((all) => [...all].sort()))
}

type Several = Outfits['choices'][number]
/**
 * Mods often have the same versions of many outfits, such as each one with and without physics. One
 * answer is enough for all of these. `sets` has one outfit for each of the `versions`.
 */
export function together(choices: Several[]) {
  const all = new Map<string, { mod?: string; versions: string[]; of: Several[] }>()
  for (const one of choices) {
    const names = one.versions
    const order = names.map((_, i) => i).sort((a, b) => (names[a]! < names[b]! ? -1 : 1))
    const versions = order.map((i) => names[i]!)
    const mod = one.from[one.sets[0]!]
    const same = mod && one.sets.every((set) => one.from[set] === mod)
    const key = JSON.stringify([same ? mod : [one.mesh], versions])
    const group = all.get(key) ?? { mod: same ? mod : undefined, versions, of: [] }
    group.of.push({ ...one, versions, sets: order.map((i) => one.sets[i]!) })
    all.set(key, group)
  }
  return [...all.values()]
}

/** How far a build is, and once that can be said, how long it still takes. */
function useFar(progress: Progress | undefined) {
  const first = useRef<{ at: number; done: number }>(undefined)
  const { done = 0, total = 0 } = progress ?? {}
  if (!done) first.current = undefined
  else first.current ??= { at: Date.now(), done }
  if (!progress || !total) return
  const { at, done: before } = first.current ?? { at: 0, done }
  const [time, built] = [Date.now() - at, done - before]
  const left = built >= 5 && time >= 5000 ? (time / built) * (total - done) : 0
  return { done, total, left: left >= 1000 ? `${lasted(left)} left` : undefined }
}

/** Keeps clothing in the shape of the body, with the program for that. */
export function useOutfits({
  there,
  desk,
  profile,
  deployed,
  busy,
  done,
  save,
  newest,
  added,
  deploy,
  show,
}: {
  /** It is one of the tools, and its program is where it should be. */
  there: boolean
  desk: Desk | undefined
  profile: string | undefined
  /** Another object after each deploy, and nothing if another profile is deployed. */
  deployed: object | undefined
  /** A deploy or purge goes on. */
  busy: boolean
  /** The folder of the game matches the profile. */
  done: boolean
  save: () => Promise<Target>
  /** Saves too, and says what the revision of this profile is, which may not be open any more. */
  newest: (id: string) => Promise<{ target: Target; open: boolean; name: string } | undefined>
  /** The library has another version of the mod with the outfits. */
  added: () => Promise<unknown>
  /** Deploys, and then does this. */
  deploy: (after: () => unknown) => Promise<unknown>
  show: Dispatch<SetStateAction<Note | null>>
}) {
  const [plan, setPlan] = useState<{ profile: string; is: Outfits; choice: Choice; of: object }>()
  const [error, setError] = useState<Failure>()
  /** While outfits are built and become a mod, or while the build before comes back. */
  const [building, setBuilding] = useState<'new' | 'end' | 'old'>()
  const [turn, setTurn] = useState(0)
  const [kept, setKept] = useKept<Record<string, Choice>>('outfits', {})
  const choice = (profile && kept[profile]) || NONE
  const works = useRef(false)
  /** The last question to the program. */
  const asked = useRef<Promise<unknown>>(Promise.resolve())
  const task = useTask(desk)
  const at = useFar(task.progress)
  const latest = useRef({ choice, plan })
  latest.current = { choice, plan }

  /** What the last build said, which is not true any more after a change. */
  const said = useRef<Note>(undefined)
  const put = (choice: Choice) => setKept({ ...kept, [profile!]: choice })
  const choose = (choice: Choice) => {
    show((now) => (now && now === said.current ? null : now))
    put(choice)
  }
  const free = there && !!desk && !!deployed && !busy && !building
  const about = [free, profile, deployed, choice]
  const open = useRef(about)
  open.current = about
  useEffect(() => {
    if (!free || !profile) return
    let wanted = true
    // It can be about another profile.
    setError(undefined)
    // It only looks at what is deployed, so no change has to be saved first.
    const target = { id: profile, revision: 0 }
    // One after the other, and after several quick choices only for the last one.
    const answer = asked.current.then(() =>
      wanted ? desk!.ask('outfits', { target, answers: sent(choice) }) : undefined,
    )
    asked.current = answer.catch(() => {})
    answer.then(
      (is) => {
        // An answer to the same question is still right when it is asked again meanwhile.
        if (!is || about.some((one, i) => one !== open.current[i])) return
        setError(undefined)
        // A copy of a profile starts with the answers of the first one.
        if (choice === NONE && is.saved) return put(read(is.saved))
        setPlan({ profile, is, choice, of: deployed! })
        // Answers from the time of another body would build for that one.
        const bodies = choice.bodies.filter((body) => is.installed.flat().includes(body))
        if (bodies.length < choice.bodies.length) put({ ...choice, bodies })
      },
      (err) => {
        if (!wanted) return
        setPlan(undefined)
        setError(failure(err))
      },
    )
    return () => {
      wanted = false
    }
  }, [desk, free, profile, deployed, choice, turn])

  /** `old` are the choices of the build before the last one, which comes back this way. */
  async function work(old?: Choice) {
    if (works.current) return
    works.current = true
    setBuilding('new')
    show(null)
    try {
      const target = await save()
      const { plan } = latest.current
      const choice = old ?? latest.current.choice
      const isFirst = plan && !plan.is.saved
      // The plan is about other choices then.
      const changed = old ? [] : (plan?.is.builds ?? [])
      const new_ = changed.reduce((sum, { changed }) => sum + changed, 0)
      const build = async (bodySlide: boolean) => {
        const is = await task.run(() =>
          desk!.ask('buildOutfits', { target, answers: sent(choice), bodySlide }),
        )
        if (is && deployed) setPlan({ profile: target.id, is, choice, of: deployed })
        return is
      }
      let built = (await build(false))!
      // After a no to BodySlide, all others are still good.
      if (built.bodySlide) built = (await build(true)) ?? built
      setBuilding('end')
      const {
        failed,
        causes: [first],
      } = built
      const own = await newest(target.id)
      if (!own) return
      const { name, made } = await desk!.ask('keepOutfits', { target: own.target })
      const say = (text: string) =>
        show(
          failed.length
            ? {
                kind: 'warning',
                title: `${count(failed.length, 'outfit')} failed`,
                text: first
                  ? `${first.why} ${first.fix}`
                  : 'Open the Outfit builder in Tools to see why.',
              }
            : built.bodySlide
              ? unbuilt(built.bodySlide, 'Build again to start it.')
              : (said.current = {
                  kind: 'check',
                  title: old ? RESTORED : 'Outfits are up to date',
                  text,
                }),
        )
      if (made === 'same') return say('Nothing to change.')
      await added()
      const after = new_ ? `${count(new_, 'outfit')} built.` : ''
      if (!own.open) return say(`${after} Deploy ${own.name} to use ${name}.`.trim())
      works.current = false
      setBuilding(undefined)
      const then = isFirst ? ' From now on, Deploy and Launch build new ones.' : ''
      const done = old ? BACK : 'Your changes are in the game.'
      await deploy(() => say(after ? after + then : done))
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED') show({ kind: 'cross', title: 'Can’t build outfits', text: message })
      // Some can be built now, so the last answer is not true any more.
      setPlan((now) => now && { ...now, of: {} })
    } finally {
      works.current = false
      setBuilding(undefined)
    }
  }
  /** Brings back the build before the last one, with what was chosen for it. */
  async function back() {
    if (works.current) return
    works.current = true
    setBuilding('old')
    show(null)
    try {
      const target = await save()
      const last = await task.run(() => desk!.ask('lastOutfits', { target }))
      if (!last) return
      const choice = read(last.answers)
      put(choice)
      if (last.build) {
        works.current = false
        return await work(choice)
      }
      await added()
      const own = await newest(target.id)
      if (!own) return
      const say = (text: string) => show((said.current = { kind: 'check', title: RESTORED, text }))
      if (!own.open) return say(`Deploy ${own.name} to use it.`)
      works.current = false
      setBuilding(undefined)
      await deploy(() => say(BACK))
    } catch (err) {
      const text = failure(err).message
      show({ kind: 'cross', title: 'Can’t restore the previous build', text })
    } finally {
      works.current = false
      setBuilding(undefined)
    }
  }
  const is = there && deployed && plan?.profile === profile ? plan?.is : undefined
  const lost = is?.failed.length
  const built = is?.saved ? read(is.saved) : NONE
  // A body that is not there any more cannot come back.
  const bodies = built.bodies.filter((body) => is!.installed.flat().includes(body))
  const before = { ...built, bodies }
  return {
    plan: is,
    /** Something was built in this profile. */
    used: is && !!is.saved,
    /** Something has changed since the program looked. */
    looking: !!is && !building && (plan!.choice !== choice || plan!.of !== deployed),
    /** What Tools says about it. */
    waits: building
      ? {
          status: building === 'old' ? 'Restoring' : 'Building',
          text: 'Open it to see the progress',
        }
      : is?.needed
        ? {
            status: 'Build needed',
            text: 'Some outfits are new or changed',
            news: 'new outfits to build',
          }
        : lost
          ? { status: `${lost.toLocaleString('en-US')} failed`, text: 'Open it to see why' }
          : undefined,
    error,
    building: !!building,
    /** It is the build before the last one that comes back. */
    restoring: building === 'old',
    /** All is built, so there is nothing to stop. */
    finishing: building === 'end',
    /** How far that is. */
    at,
    choice,
    choose,
    /** Back to the choices of the last build, if there are others now. */
    undo:
      is && !busy && plan!.of === deployed && written(before) !== written(choice)
        ? () => choose(before)
        : undefined,
    /** Back to what Atrium chooses, if there is anything else. */
    clear: isEmpty(choice)
      ? undefined
      : // Another object than for a new profile, which starts with the answers of the last build.
        () => choose({ ...NONE }),
    /** Reads everything again, since BodySlide can have changed it. */
    again: useCallback(() => setTurn((n) => n + 1), []),
    /** An outfit in 3D as the next build makes it. */
    model: (mesh: string) =>
      desk!.ask('outfitModel', {
        target: { id: profile!, revision: 0 },
        answers: sent(choice),
        mesh,
      }),
    /** What these shapes look like, each a body and a preset. */
    figures: (shapes: [string, string][], turns: boolean) =>
      desk!.ask('outfitFigures', {
        target: { id: profile!, revision: 0 },
        answers: sent(choice),
        shapes,
        turns,
      }),
    /** What they are called in the game, by their meshes. */
    names: useCallback(
      () => desk!.ask('outfitNames', { target: { id: profile!, revision: 0 } }),
      // Only a deploy can change them.
      [desk, profile, deployed],
    ),
    build: () => void (done ? work() : deploy(work)),
    restore: () => void (done ? back() : deploy(back)),
    /** What is finished stays, so the next build only does the rest. */
    stop: task.stop,
  }
}
export type OutfitShelf = ReturnType<typeof useOutfits>
