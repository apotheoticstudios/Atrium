import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from 'react'
import type { Clothing, ClothingRules } from '../clothing'
import { useKept } from '../kept'
import type { Looks, LooksPlayed as Played, LooksRules, Sex } from '../looks'
import type { People, Said } from '../people'
import type { Desk, MadeMod } from '../requests'
import type { Target } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'
import { count, list } from './words'

/** What a program beside Atrium makes a mod of, by the rules of the user. */
type Craft<Rules, Is> = {
  /** Where the rules of all profiles are kept. */
  key: string
  none: Rules
  look: (desk: Desk, of: { target: Target; rules: Rules }) => Promise<Is>
  keep: (desk: Desk, of: { target: Target; rules: Rules }) => Promise<MadeMod>
  /** What it did in the last game. */
  played: (desk: Desk) => Promise<Played | null>
  /** Whether anybody in the game is not as before. */
  gives: (is: Is, rules: Rules) => boolean
  words: { saved: string; failed: string; gone: string; used: string; nobody: string }
}
const CLOTHES: Craft<ClothingRules, Clothing> = {
  key: 'clothing',
  none: { rules: [], clothes: {} },
  look: (desk, of) => desk.ask('clothing', of),
  keep: (desk, of) => desk.ask('keepClothing', of),
  played: (desk) => desk.ask('clothingPlayed', {}),
  gives: ({ plan }) => !!plan?.npcs.length,
  words: {
    nobody: 'Nobody can wear them now. The rules wait.',
    saved: 'The clothes are saved',
    failed: 'Can’t save the clothes',
    gone: 'Everybody wears their own clothes again.',
    used: 'People wear them from the next start of Skyrim. In an old save, some only change later. To go back, turn it off here and save.',
  },
}
const LOOKS: Craft<LooksRules, Looks> = {
  key: 'looks',
  none: { everybody: false, rules: [], player: null },
  look: (desk, of) => desk.ask('looks', of),
  keep: (desk, of) => desk.ask('keepLooks', of),
  played: (desk) => desk.ask('looksPlayed', {}),
  gives: ({ plan }, { player, heights }) =>
    player !== null ||
    !!heights ||
    !!plan?.npcs.some(({ shape, skin, paints }) => shape || skin || paints.length),
  words: {
    nobody: 'Nobody can have them now. The rules wait.',
    saved: 'The looks are saved',
    failed: 'Can’t save the looks',
    gone: 'Everybody looks as before again.',
    used: 'People have them from the next start of Skyrim. To go back, turn it off here and save.',
  },
}
/** Somebody who changes several things does not wait for each of them. */
const PAUSE = 250

type Maker = {
  desk: Desk | undefined
  /** It is one of the tools, and its program is where it should be. */
  there: boolean
  profile: string | undefined
  /** Another object after each deploy, and nothing if another profile is deployed. */
  deployed: object | undefined
  /** Another one after each change of the profile, and of who never changes. */
  version: string
  /** Who never changes is not the same any more, for both programs. */
  told: () => void
  /** A deploy or purge goes on. */
  busy: boolean
  /** Skyrim runs. */
  playing: boolean
  /** The folder of the game matches the profile. */
  done: boolean
  save: () => Promise<Target>
  /** Saves too, and says what the revision of this profile is, which may not be open any more. */
  newest: (id: string) => Promise<{ target: Target; open: boolean; name: string } | undefined>
  /** The library has another version of the mod that was made. */
  added: () => Promise<unknown>
  turnOff: (variantId: string) => void
  /** Deploys, and then does this. */
  deploy: (after: () => unknown) => Promise<unknown>
  show: Dispatch<SetStateAction<Note | null>>
}

/** Dresses people by rules, with the program for that. */
export const useClothing = (maker: Maker, open: boolean) => useCraft(CLOTHES, maker, open)
/** The same for their shapes, skins and paints. */
export const useLooks = (maker: Maker, open: boolean) => useCraft(LOOKS, maker, open)

function useCraft<
  Rules,
  Is extends { saved: Rules | null; people: People; people_before?: People | null },
>(
  craft: Craft<Rules, Is>,
  maker: Maker,
  /** Its window is open. */
  open: boolean,
) {
  const { none, words } = craft
  const { desk, there, profile, deployed, version, told, busy, playing, done } = maker
  const { save, newest, added, turnOff, deploy, show } = maker
  const [now, setNow] = useState<{
    profile: string
    is: Is
    rules: Rules
    turn: number
    of: object
  }>()
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const [turn, setTurn] = useState(0)
  const [kept, setKept] = useKept<Record<string, Rules>>(craft.key, {})
  const rules = (profile && kept[profile]) || none
  /** What the last save said, which is not true any more after a change. */
  const said = useRef<Note>(undefined)
  const unsay = () => show((now) => (now && now === said.current ? null : now))
  const put = (rules: Rules) => setKept({ ...kept, [profile!]: rules })
  const choose = (rules: Rules) => {
    unsay()
    put(rules)
  }
  const memory = useRef<Record<string, object>>({})
  const works = useRef(false)
  const latest = useRef(rules)
  latest.current = rules
  const asked = useRef('')

  const free = there && !!desk && !!deployed && !busy && !saving
  useEffect(() => {
    if (!free || !profile) return
    asked.current = version
    let wanted = true
    // It can be about another profile.
    setError('')
    const ask = () =>
      craft.look(desk!, { target: { id: profile, revision: 0 }, rules }).then(
        (is) => {
          if (!wanted) return
          setError('')
          // A copy of a profile starts with the list of the first one.
          if (rules === none && is.saved) return put(is.saved)
          setNow({ profile, is, rules, turn, of: deployed! })
        },
        (err) => {
          if (!wanted) return
          setNow(undefined)
          setError(failure(err).message)
        },
      )
    const timer = setTimeout(() => void ask(), PAUSE)
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [craft, desk, free, profile, deployed, rules, turn])
  // The programs see mods that are not deployed yet. They can take seconds, so they only look again
  // for somebody who looks at the window.
  useEffect(() => {
    if (open && asked.current !== version) setTurn((n) => n + 1)
  }, [open, version])

  async function work() {
    if (works.current) return
    works.current = true
    setSaving(true)
    show(null)
    try {
      const target = await save()
      const rules = latest.current
      const used = now && !craft.gives(now.is, rules) ? words.nobody : words.used
      const { name, made, id } = await craft.keep(desk!, { target, rules })
      const own = await newest(target.id)
      if (!own) return
      const say = (text: string) =>
        show((said.current = { kind: 'check', title: words.saved, text }))
      if (made === 'same') return say('Nothing had to change.')
      if (made === 'nothing' && id && own.open) turnOff(id)
      if (made !== 'nothing') {
        setSince(Date.now())
        await added()
      }
      if (!own.open) return say(`Deploy ${own.name} to use ${name}.`)
      works.current = false
      setSaving(false)
      await deploy(() => say(made === 'nothing' ? words.gone : used))
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED') show({ kind: 'cross', title: words.failed, text: message })
    } finally {
      works.current = false
      setSaving(false)
    }
  }
  /** Keeps something that Atrium adds to the rules itself, so the program has to look again. The
   * window already shows it while that goes on. */
  async function tell(
    what: 'neverChange' | 'followersToo' | 'tagPeople' | 'setPeople',
    of: object,
    next: (people: People) => People,
  ) {
    setNow((now) => now && { ...now, is: { ...now.is, people: next(now.is.people) } })
    try {
      await desk!.ask(what, { profileId: profile!, ...of })
      unsay()
      told()
    } catch (err) {
      setNow(undefined)
      setError(failure(err).message)
    }
  }
  const is = deployed && now?.profile === profile ? now?.is : undefined
  const before = is?.people_before
  const isOther = !!is && !same(rules, is.saved ?? none)

  /** Nothing until the program has answered. */
  const [played, setPlayed] = useState<Played | null>()
  /** Which game somebody has seen that for. */
  const [seen, setSeen] = useKept(craft.key + 'Seen', 0)
  const on = !!is?.saved
  useEffect(() => {
    if (!desk || playing || !(on || open)) return
    let wanted = true
    // An older program does not know it.
    craft.played(desk).then(
      (is) => wanted && setPlayed(is),
      () => wanted && setPlayed(null),
    )
    return () => {
      wanted = false
    }
  }, [craft, desk, playing, on, open])
  useEffect(() => {
    if (open && played) setSeen(played.at)
  }, [open, played])
  const failed = on && played && !played.people && played.at > seen
  /** When something was saved that no game has been seen with. */
  const [since, setSince] = useKept(craft.key + 'Since', 0)
  const waits = on && since > 0
  return {
    is,
    /** Something was chosen in this profile, and saved. */
    used: is && !!is.saved,
    /** What it did in the last game. */
    played: played ?? null,
    /** The same for the first game after a save. It says that once. Nothing if it is not known yet. */
    news: waits ? played && (played.at > since ? played : null) : null,
    heard: () => setSince(0),
    /** What went wrong there, until somebody has seen it. */
    failed: failed ? played.problems[0] : undefined,
    /** The rules have changed since the program looked at them. */
    looking: !!is && (now!.rules !== rules || now!.turn !== turn || now!.of !== deployed),
    /** Back to what was saved last, if there is anything else now. */
    undo:
      is && !busy && now!.of === deployed && (isOther || before)
        ? () => {
            if (before) void tell('setPeople', { people: before }, () => before)
            if (isOther) choose(is.saved ?? none)
          }
        : undefined,
    error,
    saving,
    /** A deploy or purge goes on. */
    busy,
    rules,
    choose,
    /** What the window still knows about this profile when it opens again. At first it is this. */
    memory: <Past extends object>(first: Past) => (memory.current[profile!] ??= first) as Past,
    neverChange: (ids: string[], on: boolean) =>
      void tell('neverChange', { ids, on }, (now) => {
        const others = now.never.filter((id) => !ids.includes(id))
        return { ...now, never: on ? [...others, ...ids] : others }
      }),
    followersToo: (on: boolean) =>
      void tell('followersToo', { on }, (now) => ({ ...now, followers: on })),
    tagPeople: (ids: string[], said: Said) =>
      void tell('tagPeople', { ids, said }, (now) => {
        const others = Object.entries(now.tags ?? {}).filter(([id]) => !ids.includes(id))
        const own = same(said, {}) ? [] : ids.map((id) => [id, said] as const)
        return { ...now, tags: Object.fromEntries([...others, ...own]) }
      }),
    /** Who decides the clothes, the shape and so on of somebody. */
    person: (id: string) => desk!.ask('person', { target: { id: profile!, revision: 0 }, id }),
    pictures: (things: string[]) =>
      desk!.ask('clothingPictures', { target: { id: profile!, revision: 0 }, things }),
    model: (thing: string, woman: boolean) =>
      desk!.ask('clothingModel', { target: { id: profile!, revision: 0 }, thing, woman }),
    tattoos: (textures: string[]) =>
      desk!.ask('tattooPictures', { target: { id: profile!, revision: 0 }, textures }),
    figures: (
      shapes: { name: string; sex: Sex; file: string; weight?: number }[],
      turns: boolean,
    ) => desk!.ask('shapeFigures', { target: { id: profile!, revision: 0 }, shapes, turns }),
    /** Who the user plays, which a game can change. */
    ownSex: () => desk!.ask('ownSex', { target: { id: profile!, revision: 0 } }),
    again: () => setTurn((n) => n + 1),
    save: () => void (done ? work() : deploy(work)),
  }
}
export type Wardrobe = ReturnType<typeof useClothing>
export type Mirror = ReturnType<typeof useLooks>
/** "412 people" */
export const people = (n: number) => count(n, 'person', 'people')

/** Whether two lists of rules say the same. What Atrium saved has its parts in another order, and
 * nothing for what is undefined. */
export function same(a: unknown, b: unknown): boolean {
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b) return a === b
  const [mine, others] = [a, b].map((one) =>
    Object.entries(one).filter(([, value]) => value !== undefined),
  )
  return (
    mine.length === others.length &&
    mine.every(([key, value]) => key in b && same(value, (b as Record<string, unknown>)[key]))
  )
}

/** Says once what became of the last save in the game, for both tools together. */
export function useReport({
  tools,
  free,
  show,
}: {
  tools: {
    name: string
    /** What people have from it. */
    got: string
    of: Pick<Wardrobe, 'news' | 'heard'>
    open: () => void
  }[]
  /** Nothing else is said or done. */
  free: boolean
  show: (note: Note) => void
}) {
  useEffect(() => {
    // The other one can still be looking.
    if (!free || tools.some(({ of }) => of.news === undefined)) return
    const worked = tools.filter(({ of }) => of.news?.people)
    const failed = tools.filter(({ of }) => of.news && !of.news.people && of.news.problems.length)
    if (!worked.length && !failed.length) return
    for (const { of } of [...worked, ...failed]) of.heard()
    const some = worked.map(({ of, got }, i) => {
      const n = of.news!.people
      return `${i ? n.toLocaleString('en-US') : people(n) + ' near you'} ${got}`
    })
    const good = some.length ? `In your last game, ${list(some)}.` : ''
    if (!failed.length) return show({ kind: 'check', title: 'Your changes work', text: good })
    show({
      kind: 'warning',
      title: `${list(failed.map(({ name }) => name))} did not work`,
      text: [`In your last game: ${failed[0].of.news!.problems[0].replace(/\.?$/, '.')}`, good]
        .filter(Boolean)
        .join(' '),
      actions: failed.map(({ name, open }) => ({ label: 'Open ' + name, go: open })),
    })
  })
}
