import { Fragment, useEffect, useMemo, useState, type ReactNode } from 'react'
import type { Bag, Looks as Answer, LooksRule, LooksRules, LookTags, Sex, Tagged } from '../looks'
import type { IconName } from '../icons'
import type { Person, Reason } from '../people'
import { Acts, Back, Bench, Choices, Find, Part, settled, Switch, Tiles, type Tile } from './Bench'
import { Sliders, type Side } from './Kinds'
import { Crowd, isIn, weighing } from './Crowd'
import { LookBag, LookMods, type Bring } from './LookMods'
import {
  Build,
  ByType,
  inTypes,
  corrected,
  isForSex,
  isType,
  kindIn,
  once,
  shareOf,
  startOf,
  tree,
  typeName,
  whomFor,
  withNumbers,
  several,
  type Draw,
  type Start,
  byName,
} from './LookTypes'
import {
  apart,
  Earlier,
  Everybody,
  NOBODY,
  Kept,
  LastGame,
  ONE,
  Other,
  Others,
  plainer,
  put,
  rest,
  ruleOf,
  knownAs,
  OWN,
  Partly,
  parted,
  People,
  pressed,
  signOf,
  together,
  type Chosen,
  type Line,
  type Open,
} from './Person'
import { RailLine } from './Rail'
import { people, same, type Mirror } from './dress'
import { ByTag, calledAs, fits, howMany, placeOf, sizeOf } from './Tags'
import { nameOf, Picture, Sign, turnOf, usePictures } from './Garments'
import { seen, turnable } from './dummy'
import { Turned } from './Turned'
import { count, list, sized } from './words'

const ALL = '*'
/** All shapes for the women, or for the men. */
const ANY: Record<Sex, string> = { female: '*women', male: '*men' }
const NONE: LooksRules = { everybody: false, rules: [], player: null }
/** How many of 100 get a tattoo and so on after one press. The sliders show it. */
const FIRST: LooksRules['shares'] = {
  women: { paints: { tattoos: 15, 'war-paint': 10, scars: 10, makeup: 30, nails: 15 } },
  men: { paints: { tattoos: 15, 'war-paint': 10, scars: 10 } },
}
/** What a tile means that asks for nothing. */
const AUTOMATIC = ''
/** What the window shows apart from the groups. */
const EVERYONE = ''
const YOU = '*'
const PEOPLE = '\t'
/** Who changes with the next save. */
const CHANGES = '*changes'
/** The pages for what the mods bring: all of it, and by the names of these lists in the rules. */
const MODS = '*in '
const isPage = (at: string) => [EVERYONE, YOU, PEOPLE, CHANGES].includes(at) || at.startsWith(MODS)
const CHANCES: [chance: number, text: string][] = [
  [10, 'One in ten'],
  [25, 'One in four'],
  [50, 'Every second one'],
  [100, 'All of them'],
]
const OPEN = {
  outfits: 'Open Outfit builder',
  settings: 'Open Mod settings',
  clothing: 'Open NPC clothing',
}
/** The mods without which nothing changes in the game, with their pages on Nexus Mods. */
const NEEDED = [
  {
    ...{ name: 'RaceMenu', page: 19080 },
    why: 'RaceMenu is missing. It shows the shapes and skins in the game.',
  },
  {
    ...{ name: 'Address Library', page: 32444 },
    why: 'Address Library for this version of Skyrim is missing. The looks need it in the game.',
  },
]
/** What bodies with physics need, on Nexus Mods. */
const SKELETON = { name: 'XP32 Maximum Skeleton', page: 1988 }
/** The usual bodies that bring shapes, for whoever has none yet. */
const BODIES = [
  { sex: 'female', name: 'CBBE 3BA', page: 30174 },
  { sex: 'male', name: 'HIMBO', page: 46311 },
] as const
const SEXES: Record<Sex, string> = { female: 'women', male: 'men' }
const STARTS: (Tile & { value: Start })[] = [
  { value: 'natural', name: 'Natural', about: 'Ordinary people, few extremes' },
  { value: 'mixed', name: 'Mixed', about: 'Each shape of your mods as often' },
  { value: 'bold', name: 'Bold', about: 'Most are athletic or curvy' },
]
/** Where a tattoo is. */
const PLACES: Record<string, IconName> = {
  face: 'face',
  hands: 'hand',
  body: 'figure',
  feet: 'foot',
}

/** One button that gives everybody a shape and a skin, and the rules behind it. */
export function Looks({
  looks: maker,
  name,
  off,
  percent,
  deploy,
  open,
  who,
  supply,
  browse,
  close,
  children,
}: {
  looks: Mirror
  /** Of the profile. */
  name: string
  /** Why nothing can be saved now. */
  off?: string
  /** How far a deploy is, in percent. */
  percent?: number
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  /** Opens the window of another tool, maybe at one place. Nothing if that tool is not there. */
  open: Open
  /** Whose page is open first. */
  who?: Chosen
  /** The button that brings a mod from Nexus Mods into the game. */
  supply: (page: number, name: string) => ReactNode
  /** Opens Browse, where whoever has no mod for this finds one. */
  browse: () => void
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  const { looking, error, saving, busy, rules: all } = maker
  // The program says it too, but only after a while.
  const is = useMemo(() => maker.is && corrected(maker.is, all.types), [maker.is, all.types])
  const { neverChange, tagPeople, person, followersToo, played } = maker
  /** Only people who are all of this are in the list. */
  const [chosen, setChosen] = useState(who?.tags ?? [])
  const [first] = useState(() => (who && !who.tags ? together(all.rules, who) : undefined))
  const [at, setAt] = useState(first ? ONE + first.ids[0] : who ? PEOPLE : EVERYONE)
  const [query, setQuery] = useState('')
  const [wanted, setWanted] = useState('')
  const works = percent ?? (is ? saving || looking : !error && !deploy)
  const nothing = !all.everybody && !all.rules.length && all.player === null && !all.heights
  // Nothing else gets better without the list.
  const none = error.startsWith('Atrium cannot read your choices.') ? NONE : all
  const acts = { maker, none, idle: nothing && !is?.saved, off, deploy }
  const { lines, dressed } = useMemo(() => inOrder(is), [is])
  useEffect(() => {
    if (!is || looking || saving) return
    const rules = foundAgain(all.rules, lines)
    if (rules.some((rule, n) => rule !== all.rules[n])) maker.choose({ ...all, rules })
  }, [is, looking, saving])
  const pictures = usePictures(async (textures) => {
    const all = await maker.tattoos(textures)
    return all.map(({ file, why }) => ({ women: file, men: null, why }))
  }, saving || busy)
  const [you, setYou] = useState<Sex | null>(null)
  useEffect(() => {
    if (at !== YOU) return
    let isHere = true
    // Without an answer the page is as it is without a save.
    maker.ownSex().then(
      (sex) => isHere && setYou(sex),
      () => {},
    )
    return () => void (isHere = false)
  }, [at, played])
  /** What the program needs to know of a shape, if it is for the body that is there. See `weighing`. */
  const measured = (of: string) => {
    const [shape, weight] = of.split('\t')
    return (is?.presets ?? [])
      .filter((one) => one.size !== undefined && one.name === shape)
      .map(({ name, sex, file = '' }) => ({
        ...{ name, sex, file },
        ...(weight && { weight: Number(weight) }),
      }))
  }
  /** Shapes on the installed body, which can be turned around like clothes. */
  const figures = usePictures(
    async (wanted) => {
      const asked = wanted.flatMap((of) => measured(of).map((shape) => ({ of, shape })))
      const shapes = asked.map(({ shape }) => shape)
      const shown = shapes.length ? await maker.figures(shapes, false) : []
      const all = await Promise.all(shown.map(seen))
      const find = (of: string, sex: Sex) =>
        all[asked.findIndex((one) => one.of === of && one.shape.sex === sex)] ?? null
      return wanted.map((of) => ({ women: find(of, 'female'), men: find(of, 'male'), why: null }))
    },
    looking,
    async (of, woman, weight) => {
      const shape = measured(of).find(({ sex }) => (sex === 'female') === woman)
      const [shown] = shape ? await maker.figures([{ ...shape, weight }], true) : []
      return turnable(shown) ?? { why: 'is not in this profile any more' }
    },
  )
  const note = (
    <>
      {children}
      <Turned pictures={figures} isShape />
    </>
  )
  const frame = { title: 'NPC looks', works, close, note }
  const [past] = useState(() => {
    const past = maker.memory({
      /** What a group had before it was turned off in this window. */
      rules: {} as Record<string, LooksRule | undefined>,
      /** All groups that had something of their own before everybody was turned off. */
      groups: [] as LooksRule[],
      /** The choices for single people that were turned off with all others. */
      single: [] as LooksRule[],
      /** What the people of a page have in common, by its name. */
      tags: {} as Record<string, string[]>,
      /** Those whose page was open. */
      people: {} as Record<string, Chosen>,
      /** What each person gets with the list that is saved. */
      saved: undefined as Map<string, Gets> | undefined,
    })
    if (first) past.people[ONE + first.ids[0]] = first
    return past
  })
  if (deploy || !is)
    return (
      <Bench
        {...frame}
        state={
          deploy
            ? (off ?? `Deploy ${name} to choose the looks of its people here.`)
            : error || 'Looking at the shapes and skins'
        }
        buttons={<Acts {...acts} />}
      />
    )

  const { everybody, rules, player, old = false, work = true } = all
  const heights = all.heights === true ? HEIGHTS : all.heights || 0
  /** Of the others, only those with a choice of their own come before a race. */
  const jobs = is.groups.filter(({ is_race }) => !is_race)
  const choose = (next: LooksRules) => maker.choose({ ...next, rules: apart(next.rules, jobs) })
  const { plan, needed } = is
  const fitting = new Set(is.presets.filter(({ fits }) => fits).map(({ name }) => name))
  /** One for another body does not count if one for the other sex has its name and fits. */
  const presets = is.presets.filter(({ name, fits }) => fits || !fitting.has(name))
  /** Nobody gets what is only for tests and so on, so it does not count. */
  const real = presets.filter(({ out }) => !out)
  const [shapes, skins] = [merge(real), is.skins].map(
    (list) => list.filter(({ fits, out }) => fits && !out).length,
  )
  // Without it, everybody can still look as before again.
  const needs = nothing && needed ? [] : (plan?.needs ?? [])
  const missing = NEEDED.find(({ name }) => needs.some((need) => need.startsWith(name)))
  const done = needed ? ' once you save.' : ', and it is saved.'
  // The answer for the saved list is there first, so nobody has to ask the program for it again.
  if (!needed) past.saved = plan ? new Map(plan.npcs.map((one) => [one.id, one])) : undefined
  const before = past.saved
  const changed = before ? lines.filter((one) => looksOf(before.get(one.id)) !== looksOf(one)) : []
  const state = saving
    ? 'Making a mod of it'
    : busy
      ? 'Putting it into the game'
      : looking
        ? 'Looking at who gets what'
        : missing
          ? missing.why
          : needs.length
            ? `Not there yet: ${needs.join('. ')}. Install it, then deploy.`
            : dressed
              ? stands()
              : player !== null
                ? is.presets.some(({ name }) => name === player)
                  ? heights
                    ? `Your character gets a shape, and everybody a height of their own${done}`
                    : `Only your character gets a shape${done}`
                  : 'The shape of your character is not in this profile any more.'
                : heights
                  ? `Everybody gets a height of their own${done}`
                  : !nothing
                    ? 'Your choices give nobody a new look.'
                    : needed
                      ? 'Everybody looks as before again once you save.'
                      : shapes || skins
                        ? `Your mods have ${count(shapes!, 'shape')} and ${count(skins!, 'skin')} that fit.`
                        : 'Your mods have no shape or skin that fits yet.'
  /** How many people get a look, and for how many of them it is another one. */
  function stands() {
    const all = `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} a look`
    if (!changed.length) return all + done
    return (
      <>
        {all}.{' '}
        <button className="at-link t-body" onClick={() => go(CHANGES)}>
          {people(changed.length)} {changed.length === 1 ? 'changes' : 'change'}
        </button>{' '}
        once you save.
      </>
    )
  }
  const why = off ?? (needs.length ? 'Install what is missing first' : undefined)

  // Somebody alone comes before all, and then those with tags.
  const place = ({ name, who }: { name: string; who?: LooksRule['who'] }) =>
    who?.npcs
      ? -99
      : who?.tags
        ? placeOf(who.tags, is.kinds.tags)
        : is.groups.findIndex((one) => one.name === name)
  const usual = is.groups.filter(({ npcs }) => npcs > 0)
  /** The looks of single people. All other rules are about groups. */
  const personal = rules.filter(({ who }) => who.npcs)
  const shared = rules.filter(({ who }) => !who.npcs)
  const gone = shared.filter(({ name }) => !usual.some((group) => group.name === name))
  const isRace = (name: string) => is.groups.some((one) => one.name === name && one.is_race)
  const tagNames = Object.values(is.kinds.tags ?? {}).flat()
  /** All cooks can have a page too, or all with the tags of a rule. Guards have one already, as a group. */
  const tagsOf = (name: string) => {
    const own = shared.find((rule) => rule.name === name)?.who
    if (own ? !own.tags : is.groups.some((one) => one.name === name)) return
    const id = tagNames.find((one) => one[1] === name)?.[0]
    return own?.tags ?? (id ? (past.tags[name] ??= [id]) : past.tags[name])
  }
  const isHere = (one: Gets, name: string) => isIn(one, name, tagsOf(name), is.kinds.tags)
  const empty = (name: string) => ({
    name,
    npcs: tagsOf(name) ? sizeOf(lines.filter((one) => isHere(one, name))) : 0,
    is_race: isRace(name),
  })
  const groups: Answer['groups'] = [...usual, ...gone.map(({ name }) => empty(name))]
  const guest = past.people[at]
  const theirs = guest && ruleOf(personal, guest.ids)
  const one: LooksRule | undefined = guest && {
    ...{ name: guest.name, presets: [], skins: [], paints: [], chance: 100 },
    ...theirs,
    who: { npcs: guest.ids },
  }
  // One that is gone stays there as long as it is open.
  if (!isPage(at) && !one && !groups.some(({ name }) => name === at)) groups.push(empty(at))
  const group = groups.find(({ name }) => name === at)
  const rule = shared.find(({ name }) => name === at)
  const setRule = (next?: LooksRule) => {
    const others = rules.filter((one) => one !== rule)
    // The first rule counts, so special people come before the townspeople.
    const now = [...others, ...(next ? [next] : [])].sort((a, b) => place(a) - place(b))
    choose({ ...all, rules: now })
  }
  /** What nobody gets by chance. */
  const outOf = (key: Bag) => all.without?.[key] ?? []
  const isOut = (shape: string) => outOf('presets').includes(shape)
  /** Says of each that nobody gets it by chance, where somebody can still choose it. */
  const marked = (key: Bag, tiles: Tile[]) =>
    tiles.map((one) =>
      outOf(key).includes(one.value)
        ? { ...one, about: ['Turned off for everyone', one.about].filter(Boolean).join('. ') }
        : one,
    )
  /** A rule only has the name of a shape, so two with one name are chosen or turned off together. */
  const paired = (tiles: Tile[], text: string) => {
    const names = presets.map(({ name }) => name)
    const seen = new Set<string>()
    const twins = new Set(names.filter((name) => seen.size === seen.add(name).size))
    return tiles.map((one) =>
      twins.has(one.value) ? { ...one, about: [one.about, text].filter(Boolean).join('. ') } : one,
    )
  }
  const setOut = (key: Bag, names: string[]) => {
    const next = { ...all.without, [key]: names.length ? names.sort() : undefined }
    const any = Object.values(next).some(Boolean)
    choose({ ...all, without: any ? next : undefined })
  }
  /** What the user says about these looks, or about all from these files. */
  const setTags = (key: Bag | 'files', names: string[], own?: LookTags) => {
    const now = { ...all.types?.[key] }
    for (const name of names)
      if (own) now[name] = own
      else delete now[name]
    const types = { ...all.types, [key]: Object.keys(now).length ? now : undefined }
    choose({ ...all, types: Object.values(types).some(Boolean) ? types : undefined })
  }
  const ofTags = tagsOf(at)
  const plain = {
    ...{ name: at, presets: [], skins: [], paints: [] },
    who: ofTags ? { tags: ofTags } : { groups: [at] },
  }
  /** Without anything of its own, a group gets what everybody gets. */
  const change = (now: Partial<LooksRule>) => {
    const next = { ...(rule ?? { ...plain, chance: 25 }), ...now }
    setRule(isEmpty(next) ? undefined : next)
  }
  const turn = (on: boolean) => {
    const old = past.rules
    if (on) return setRule(old[at])
    old[at] = rule
    setRule(everybody ? { ...plain, chance: 25, stay: true } : undefined)
  }
  /** Names that no rule for single people can have. */
  const taken = [...is.groups.map(({ name }) => name), 'Women', 'Men']
  /** Single people keep what was chosen for them alone. */
  const turnAll = (on: boolean) => {
    const back = past.groups.filter((old) => !shared.some(({ name }) => name === old.name))
    const groups = [...shared, ...back].sort((a, b) => place(a) - place(b))
    if (!on) {
      past.groups = shared
      // Each of them can come back alone too.
      for (const rule of shared) if (!rule.stay) past.rules[rule.name] = rule
    }
    // The sliders stay as they are, also if all of them were at 0.
    const shares = all.shares ?? (on ? withStart('natural', FIRST) : {})
    if (!on) return choose({ ...all, everybody: false, rules: personal, shares })
    // Single people get their own choice again too, if they have no other one by now.
    const single = rest(past.single, personal).reduce(
      (all, one) => put(all, one, true, taken),
      personal,
    )
    past.single = []
    choose({ ...all, everybody: true, rules: [...single, ...groups], shares })
  }
  /** Exactly this for the people of a rule, or what others get without any. */
  const give = (rule: LooksRule, now: Partial<LooksRule>) => {
    const next = { ...rule, ...now }
    // What was turned off before does not come back any more.
    past.single = rest(past.single, [rule])
    choose({ ...all, rules: put(rules, next, !isEmpty(next), taken) })
  }
  /** The tiles for the skins or the tattoos of a group. */
  const pick = (key: 'skins' | 'paints', known: Tile[], first: Tile[]) => {
    const now = rule?.[key] ?? []
    const own = now.filter((name) => name !== ALL)
    // Then automatic means the same.
    const hasAny = everybody && key === 'skins'
    const lost = own.filter((name) => !isType(name) && !known.some(({ value }) => value === name))
    return {
      many: true,
      all: [
        ...first.filter(({ value }) => value !== ALL || !hasAny),
        ...own.filter(isType).map(typed),
        ...known,
        ...lost.map((name) => ({ value: name, name, about: 'Not in this profile' })),
      ],
      chosen: (value: string) =>
        value === AUTOMATIC ? !own.length && (hasAny || !now.includes(ALL)) : now.includes(value),
      disabled: saving,
      press: (value: string) =>
        change({
          [key]:
            value === ALL
              ? [ALL]
              : value === AUTOMATIC
                ? []
                : own.includes(value)
                  ? without(own, value)
                  : [...own, value],
        }),
    }
  }
  /** All of a type, which `ByType` says more about. */
  const typed = (value: string): Tile => ({ value, name: typeName(is, kindIn(value)) })
  /** Whether the page of this group has shapes for them. */
  const shows = (sex: Sex) =>
    (sex === 'female' ? group?.women : group?.men) !== 0 && presets.some((one) => one.sex === sex)
  /** If nobody else is in this group. */
  const only = group?.men === 0 ? 'female' : group?.women === 0 ? 'male' : undefined
  /** The same for the shapes of the women or the men, which are one list in the rule. */
  const pickShape = (sex: Sex) => {
    const now = rule?.presets ?? []
    const mine = presets.filter((one) => one.sex === sex)
    const other = sex === 'female' ? 'male' : 'female'
    const isMine = (name: string) =>
      name.startsWith(ANY[sex] + '/') || mine.some((one) => one.name === name)
    const own = now.filter(isMine)
    const any = now.includes(ALL) || now.includes(ANY[sex])
    const canAny = mine.some(({ name, fits, out }) => fits && !out && !isOut(name))
    const listed = known(mine, own)
    return {
      many: true,
      all: [
        ...automatic('shape').filter(
          ({ value }) => value !== ALL || (!everybody && (any || canAny)),
        ),
        ...own.filter(isType).map(typed),
        ...marked('presets', paired(byFit(listed), `Counts for the ${SEXES[other]} too`)),
      ],
      chosen: (value: string) =>
        value === ALL
          ? any
          : value === AUTOMATIC
            ? any
              ? everybody
              : !own.length
            : own.includes(value),
      disabled: saving,
      press: (value: string) => {
        const next =
          value === AUTOMATIC
            ? []
            : value === ALL
              ? [ANY[sex]]
              : own.includes(value)
                ? without(own, value)
                : [...own, value]
        // One that nobody gets by chance comes on top of any.
        const keeps = any && (isOut(value) || own.includes(value))
        const rest = now.filter((name) => ![ALL, ANY[sex], ...own].includes(name))
        const all = [
          ...rest,
          ...(now.includes(ALL) ? [ANY[other]] : []),
          ...(keeps ? [ANY[sex]] : []),
          ...next,
        ]
        // If everybody gets one anyway, or there is none, nobody has to be named for that.
        const theirs = presets.some((one) => one.sex === other && all.includes(one.name))
        const needsAny = shows(other) && (!everybody || theirs)
        change({ presets: all.filter((name) => needsAny || name !== ANY[other]) })
      },
    }
  }
  const automatic = (what: string): Tile[] => [
    {
      value: AUTOMATIC,
      name: 'Automatic',
      about: everybody ? `Any ${what} that fits` : 'As they are now',
    },
    { value: ALL, name: `Any ${what}`, about: 'Atrium takes those that fit' },
  ]
  const lost = rule?.presets.filter(
    (name) =>
      name !== ALL &&
      !isType(name) &&
      !presets.some((one) => one.name === name || ANY[one.sex] === name),
  )
  const counts = plan?.rules.find((one) => one.name === at)

  const go = (to: string) => {
    setAt(to)
  }
  const those = one ? lines.filter(({ id }) => one.who.npcs!.includes(id)) : []
  const meet = (who: Chosen) => {
    const to = ONE + who.ids[0]
    past.people[to] = { ...past.people[to], ...who }
    go(to)
  }
  const persons = {
    craft: { is, saving, neverChange, tagPeople, person },
    names: is.kinds.tags,
    give: { name: 'Choose a look', go: (who: Chosen) => meet(together(personal, who)) },
  }
  /** Opens the page of all who have this name. */
  const visit = (name: string) => {
    const all = lines.filter((one) => one.name === name)
    const ids = all.flatMap(({ id, other_records = [] }) => [id, ...other_records])
    meet(together(personal, knownAs({ name, ids }, all)))
  }
  const crowd = (group?: string) => (
    <Crowd
      {...{ is, group }}
      tags={group ? tagsOf(group) : undefined}
      pictures={figures}
      go={({ name }) => visit(name)}
    />
  )
  const alone = new Map(personal.flatMap((rule) => rule.who.npcs!.map((id) => [id, rule.name])))
  const told = (all: typeof lines) =>
    all.map((one): Line => [
      one,
      one.name,
      // The old answer does not know a new choice.
      upper(looking ? about(one) : ownFirst(one, alone.get(one.id))),
    ])
  /** Those with a choice of their own come first, since they do not get what the group gets. */
  const here = lines.filter((one) => isHere(one, at))
  const chosenIn = here.filter((one) => alone.has(one.id))
  const members = [...chosenIn, ...here.filter((one) => !alone.has(one.id))]
  const firstJob = shared.find(({ name }) => !isRace(name))
  /** At the left, a race is only there with a choice of its own, since there are many. */
  const rails = [
    ['Factions and groups', groups.filter(({ is_race }) => !is_race)],
    [
      'Races',
      groups.filter(
        (one) => one.is_race && (one === group || shared.some(({ name }) => name === one.name)),
      ),
    ],
  ] as const
  const zero = nothing && !needed
  /** What to install for whoever has no shapes yet. */
  const bodies = BODIES.filter(({ sex }) => !is.presets.some((one) => one.sex === sex)).map(
    ({ sex, name, page }) => (
      <Part
        key={name}
        title={`Shapes for ${SEXES[sex]}`}
        about={`Your mods have none. The body ${name} brings some.`}
        aside={supply(page, name)}
      />
    ),
  )
  /** There is nothing to choose on the page of a group, a person or your character. */
  const isBare =
    !presets.length &&
    !rule?.stay &&
    (at === YOU || (!isPage(at) && !is.skins.length && !is.paints.length))
  const failed = !!played?.problems.length
  /** A game that ended before the looks were read says nothing. */
  const hasNews = failed || !!played?.people || !!played?.notes.length
  const last = played && !zero && hasNews && (
    <LastGame played={played} got="a look">
      {!!played.met?.length && (
        <button className="at-btn t-small" onClick={() => go(PEOPLE)}>
          Show them
        </button>
      )}
    </LastGame>
  )
  const byFit = (from: Parameters<typeof tilesOf>[0]) => tilesOf(from, words)
  /** What a rule can give. The rest is only there if somebody chose it all the same. */
  const known = <One extends Tagged & { name: string }>(from: One[], own: string[] = []) =>
    from.filter(({ name, out }) => !out || own.includes(name))
  /** The same without what is only for the others. */
  const forThem = <One extends Tagged & { name: string; sexes?: Sex[] }>(
    from: One[],
    sexes: Sex[],
    own: string[] = [],
  ) =>
    known(from, own).filter(
      (one) => own.includes(one.name) || !one.sexes || one.sexes.some((sex) => sexes.includes(sex)),
    )
  /** Tattoos to choose from, with those for another body at the end. */
  const paints = (from: Answer['paints']) =>
    [...from]
      .sort((a, b) => +(a.fits === false) - +(b.fits === false))
      .map(({ name, label = name, mod, sexes, fits, ...tags }) => ({
        value: name,
        name: label,
        about: [
          whomFor({ sexes }),
          ...(tags.made_for ? [`Made for ${tags.made_for}`] : []),
          ...(fits === false ? ['Made for another body'] : []),
          ...(mod ? [`From ${mod}`] : []),
        ].join('. '),
        words: words({ ...tags, mod }, name),
      }))
  /** Also finds it by its type. */
  const words = ({ kind, tags = [], made_for, mod }: Tagged, name = '') =>
    [name, mod, made_for, typeName(is, [kind, ...tags].join('/'))].join('\n')
  /** What the mods bring for those of this group. */
  const ours: Sex[] = only ? [only] : ['female', 'male']
  const theirSkins = forThem(is.skins, ours, rule?.skins)
  const theirInk = forThem(is.paints, ours, rule?.paints)
  /** "58 of 120 people" */
  const getting = (name: string) => {
    const some = lines.filter((one) => isHere(one, name) && gets(one))
    const size = groups.find((one) => one.name === name)?.npcs ?? 0
    return plan && !looking && `${some.length.toLocaleString('en-US')} of ${people(size)}`
  }
  const inkOf = new Map(is.paints.map((one) => [one.name, one]))
  const colours = new Map(is.skins.map(({ name, colour }) => [name, colour]))
  const isMeasured = presets.some(({ size }) => size !== undefined)
  const called = new Map<string, typeof presets>()
  for (const one of presets) called.set(one.name, [...(called.get(one.name) ?? []), one])
  /** One picture of each kind of look: a shape as a plain figure, a skin as its colour. */
  const draw: Record<Bag, Draw> = {
    presets: (name, woman, weight) => {
      const all = called.get(name) ?? []
      const own = all.filter(({ sex }) => woman === undefined || (sex === 'female') === woman)
      const isWoman = own.some(({ sex }) => sex === 'female')
      if (!own.length) return <Sign icon="people" />
      const of = weighing(name, weight)
      const drawn = figures.all.get(of)
      if (own.some(({ size }) => size !== undefined) && (!drawn || drawn.women || drawn.men))
        return (
          <Picture of={of} woman={woman} icon={isWoman ? 'woman' : 'figure'} pictures={figures} />
        )
      const [{ kind, size }] = own as [(typeof own)[0]]
      return <Build kind={kind} size={own.length > 1 ? undefined : size} woman={isWoman} />
    },
    skins: (name) => <Patch colour={colours.get(name)} />,
    paints: (name) => {
      const { texture, places = [] } = inkOf.get(name) ?? {}
      return <Picture of={texture} icon={PLACES[places[0]!] ?? 'looks'} pictures={pictures} />
    },
  }
  /** The same with a picture on each. */
  const signed = <Set extends { all: Tile[] }>(key: Bag, set: Set, sex?: Sex, weight?: number) => {
    // The same figure on all of them says nothing.
    if (key === 'presets' && !isMeasured) return set
    const woman = sex && sex === 'female'
    return {
      ...set,
      large:
        key === 'presets' ? isMeasured : key === 'paints' && is.paints.some((one) => one.texture),
      all: set.all.map((one) => ({
        ...one,
        picture:
          key === 'presets' && one.value === AUTOMATIC ? (
            <Sign icon={at === YOU ? 'person' : 'suggested'} />
          ) : (
            draw[key](one.value, woman, weight)
          ),
        ...(key === 'presets' && {
          turn: turnOf(figures, {
            ...{ of: weighing(one.value, weight), name: one.name },
            ...{ woman: woman ?? null, weight },
          }),
        }),
      })),
    }
  }
  const later = is.no_paints && `${is.no_paints}. Your choice is kept for later.`
  // With the numbers for everybody, it stands there already.
  const toKnow = plan &&
    everybody && { ...plan, notes: plan.notes.filter((note) => note !== is.no_paints) }

  /** All that the mods bring, where each can be turned off. That can be thousands, so only for its page. */
  const bags = (
    !at.startsWith(MODS)
      ? []
      : ([
          [
            ...(['presets', 'shape', 'Shapes'] as const),
            signed('presets', {
              all: paired(byFit(merge(presets)), 'One press counts for both'),
            }),
            presets,
          ],
          ['skins', 'skin', 'Skins', signed('skins', { all: byFit(is.skins) }), is.skins],
          [
            ...(['paints', 'tattoo', 'Tattoos and paint'] as const),
            signed('paints', { all: paints(is.paints) }),
            is.paints,
          ],
        ] as [Bag, string, string, { all: Tile[] }, (Bring['items'][0] & { fits?: boolean })[]][])
  ).map(([key, what, title, { all }, items]): Bring => {
    const fitting = items.filter(({ fits, out }) => fits !== false && !out)
    const fit = new Set(fitting.map(({ name }) => name))
    const off = 'Made for another body'
    const tiles = all.map((one) => (fit.has(one.value) ? one : { ...one, off }))
    // The name of a skin is that of its mod, which can change.
    const lost = outOf(key).filter((name) => !all.some(({ value }) => value === name))
    const others = lost.map((name) => ({ value: name, name, about: 'Not in this profile' }))
    return { key, what, title, tiles: [...tiles, ...others], items, fit, draw: draw[key] }
  })
  const [, bagAt, kindAt = '', findAt = '', whomAt = ''] = at.startsWith(MODS) ? at.split('\n') : []
  const bag = bags.find(({ key }) => key === bagAt)

  /** What everybody can get by chance, for the sliders. */
  const byChance = (key: Bag, side: Side) => {
    const from: (Tagged & { name: string; fits?: boolean; sex?: Sex; sexes?: Sex[] })[] = is[key]
    return from.filter(
      (one) =>
        one.fits !== false &&
        !one.out &&
        !one.made_for &&
        isForSex(one, side) &&
        !outOf(key).includes(one.name),
    )
  }
  const kindsOf = (side: Side) => byChance('presets', side).map(({ kind }) => kind)
  const withStart = (start: Start, shares = all.shares) => {
    const others = withNumbers(shares, 'presets', { women: {}, men: {} })
    return start === 'mixed' ? others : { ...others, start }
  }
  const { start: ready } = all.shares ?? {}
  /** With the numbers of the ready start, for the sliders. */
  const numbered = ready
    ? withNumbers(all.shares, 'presets', {
        women: startOf(ready, kindsOf('women')),
        men: startOf(ready, kindsOf('men')),
      })
    : all.shares
  const has = (key: Bag) => !!(all.shares?.women?.[key] || all.shares?.men?.[key])
  const start: Start | undefined = ready ?? (has('presets') ? undefined : 'mixed')
  /** With shapes of one type there is nothing to choose. */
  const hasTypes = (['women', 'men'] as const).some(
    (side) => new Set(kindsOf(side).map((kind) => kind.split('/')[0])).size > 1,
  )
  const sliders = (key: Bag, title: string, about: string) => {
    const usable = { women: byChance(key, 'women'), men: byChance(key, 'men') }
    return (
      <Sliders
        {...shareOf(key, usable, key === 'presets' ? numbered : all.shares, (shares) =>
          choose({ ...all, shares }),
        )}
        title={title}
        about={about}
        all={tree(is, key, [...usable.women, ...usable.men])}
        disabled={saving}
        aside={
          has(key) &&
          !(key === 'presets' && hasTypes) && (
            <button
              className="at-btn t-small"
              aria-label={`${key === 'paints' ? 'Nobody' : 'Automatic'}: ${title}`}
              disabled={saving}
              onClick={() =>
                choose({ ...all, shares: withNumbers(all.shares, key, { women: {}, men: {} }) })
              }
            >
              {key === 'paints' ? 'Nobody' : 'Automatic'}
            </button>
          )
        }
      />
    )
  }
  const shapesForYou = merge(known(presets, [player ?? '']))
  /** A shape for the other sex does nothing in the game. Without a save nobody knows. */
  const isForYou = (sexes: Sex[]) => !you || sexes.includes(you)
  const wrongForYou = shapesForYou.find(({ name, sexes }) => name === player && !isForYou(sexes))

  /** What the program says about the choices for these people, such as a shape for creatures. */
  const warnings = (name: string) => {
    const start = `${name}: "`
    const own = (plan?.problems ?? []).flatMap(({ lines }) =>
      lines.filter((line) => line.startsWith(start)).map((line) => line.slice(start.length - 1)),
    )
    return (
      !looking &&
      own.length > 0 && (
        <Part title="Good to know">
          <ul className="at-facts">
            {own.map((line) => (
              <li key={line} className="t-body">
                {line}. It can look wrong on them.
              </li>
            ))}
          </ul>
        </Part>
      )
    )
  }

  /** The look of one person, or of all with one name. */
  function single(rule: LooksRule) {
    const now = those
    const { woman, size = 1 } = knownAs(guest!, now)
    const many = size > 1
    const partly = !!theirs && guest!.ids.some((id) => !theirs.who.npcs!.includes(id))
    const sexes: Sex[] = woman === undefined || woman === null ? ['female', 'male'] : []
    if (!sexes.length) sexes.push(woman ? 'female' : 'male')
    /** That all of what was chosen is gone. */
    const gone = (...bags: Bag[]) => {
      const own = bags.flatMap((bag) => rule[bag].map((name) => ({ bag, name })))
      const isThere = own.some(
        ({ bag, name }) => isType(name) || is![bag].some((one) => one.name === name),
      )
      const names = list(own.map(({ name }) => name))
      return isThere ? undefined : `${names} ${own.length === 1 ? 'is' : 'are'} not in this profile`
    }
    /** What was chosen and does not fit, or what the settings for other mods decide instead. */
    const lost = [
      { what: 'Shape', bag: 'presets', by: now.map(({ shape_by }) => shape_by) } as const,
      { what: 'Skin', bag: 'skins', by: now.map(({ skin_by }) => skin_by) } as const,
    ].flatMap(({ what, bag, by }) => {
      const on = rule[bag].length
      const other = by.filter((by) => on && !/^(by the|no) rule /.test(by))
      const unfit = now.filter(
        // The rest says that the game chooses, for the many who are one bandit.
        (_, i) => on && !other.includes(by[i]!) && !by[i]!.startsWith(`by the rule "${rule.name}"`),
      )
      const fits = size - sizeOf(unfit)
      return [
        ...[...new Set(other)].map((by) => `${what}: ${by}.`),
        ...(!unfit.length
          ? []
          : fits
            ? [`${what}: it fits ${fits.toLocaleString('en-US')} of ${people(size)}.`]
            : [`${gone(bag) ?? `${what}: it does not fit`}, so they get what their group gets.`]),
      ]
    })
    /** With what that is now, if it is one thing. */
    const auto = (bag: Bag, gets: (string | null)[]) => {
      const [one, ...others] = new Set(looking ? [] : gets)
      const about =
        'What their group gets' + (one && !others.length ? `: ${readable(one, bag)}` : '')
      return { value: AUTOMATIC, name: 'Automatic', about }
    }
    /** What was chosen and is gone can still be seen, and taken back. */
    const there = (all: Tile[], own: string[]) => [
      ...all,
      ...own
        .filter((name) => !isType(name) && !all.some(({ value }) => value === name))
        .map((name) => ({ value: name, name, about: 'Not in this profile' })),
    ]
    /** Each person gets one of these, so several only make sense for several people. */
    const some = (key: 'presets' | 'skins' | 'paints', all: Tile[], gets: (string | null)[]) => {
      const own = rule[key]
      return {
        many,
        all: [
          auto(key, own.length ? [] : gets),
          ...own.filter(isType).map(typed),
          ...there(all, own),
        ],
        chosen: (value: string) => (value === AUTOMATIC ? !own.length : own.includes(value)),
        disabled: saving,
        press: (value: string) =>
          give(rule, {
            [key]: value === AUTOMATIC ? [] : !many ? [value] : pressed(own, value, partly),
          }),
      }
    }
    if (plan && !looking && !now.length && isEmpty(rule))
      return <p className="t-body muted">Nobody with this name can get a look in this profile.</p>
    const ink = forThem(is!.paints, sexes, rule.paints)
    const inks = paints(ink)
    const own = known(presets, rule.presets).filter(({ sex }) => sexes.includes(sex))
    const shapes = merge(own)
    const skins = forThem(is!.skins, sexes, rule.skins)
    const only = sexes.length === 1 ? sexes[0] : undefined
    const by = { is: is!, only, any: (kind: string) => `${ALL}/${kind}` }
    return (
      <>
        {!looking && !isEmpty(rule) && (
          <>
            <Kept
              all={now}
              why={(one) =>
                one.shape_by !== one.skin_by || one.shape || one.skin || one.paints.length
                  ? undefined
                  : one.shape_by === NOBODY
                    ? (gone('presets', 'skins', 'paints') ??
                      (rule.paints.length ? is!.no_paints : undefined) ??
                      'What you chose does not fit them')
                    : plainer(one.shape_by)
              }
            />
            <Partly rule={theirs} all={now} />
            {plan && !now.length && (
              <Part
                title="Nothing changes yet"
                about="Nobody with this name can get a look in this profile."
              />
            )}
            {lost.length > 0 && now.some((one) => one.shape || one.skin || one.paints.length) && (
              <Part title="Not all of it counts" about={lost.join(' ')} />
            )}
          </>
        )}
        {warnings(rule.name)}
        {now.length > 0 && (
          <Now
            all={now}
            draw={draw}
            old={looking}
            clothes={!many && <Worn one={now[0]!} maker={maker} busy={saving || busy} />}
          >
            {now.some((one) => one.is_rolled) && (
              <button
                className="at-btn t-small"
                disabled={saving}
                onClick={() => choose({ ...all, again: anew(now, all.again) })}
              >
                Another look
              </button>
            )}
          </Now>
        )}
        {theirs && (
          <Others
            rule={theirs}
            all={lines.filter(
              ({ woman }) =>
                typeof woman !== 'boolean' || sexes.includes(woman ? 'female' : 'male'),
            )}
            disabled={saving}
            set={({ name, ids }) => {
              const others = rules.filter((one) => one !== theirs)
              const next = { ...theirs, name, who: { npcs: ids } }
              choose({ ...all, rules: put(others, next, true, taken) })
              meet({ name, ids })
            }}
          />
        )}
        {(shapes.length > 0 || rule.presets.length > 0) && (
          <ByType
            {...by}
            bag="presets"
            draw={draw.presets}
            of={own}
            title="Shape"
            label={`Shape of ${rule.name}`}
            find="Find a shape"
            {...signed(
              'presets',
              some(
                'presets',
                marked('presets', byFit(shapes)),
                now.map(({ shape }) => shape),
              ),
              only,
              now.length === 1 ? now[0]!.weight : undefined,
            )}
          />
        )}
        {(skins.length > 0 || rule.skins.length > 0) && (
          <ByType
            {...by}
            bag="skins"
            draw={draw.skins}
            of={skins}
            title="Skin"
            label={`Skin of ${rule.name}`}
            find="Find a skin"
            {...signed(
              'skins',
              some(
                'skins',
                marked('skins', byFit(skins)),
                now.map(({ skin }) => skin),
              ),
            )}
          />
        )}
        {(inks.length > 0 || rule.paints.length > 0) && (
          <ByType
            {...by}
            bag="paints"
            draw={draw.paints}
            of={ink}
            title="Tattoos and paint"
            label={`Tattoos of ${rule.name}`}
            find="Find a tattoo"
            about={later || (rule.paints.length > 0 && 'They can also get some from their group.')}
            {...signed('paints', some('paints', marked('paints', inks), []))}
          />
        )}
      </>
    )
  }
  function everybodyHere() {
    /** What those with the chosen tags are called. */
    const tagged = is!.kinds.tags
    const they = chosen.length && tagged ? calledAs(chosen, tagged) : ''
    const shown = they ? lines.filter((one) => fits(one, chosen, tagged)) : lines
    const { single, crowds } = parted(told(shown), query, tagged)
    const wanted = query.trim().toLowerCase()
    const some = they ? [] : groups.filter(({ name }) => name.toLowerCase().includes(wanted))
    const parts = [
      ['Factions and groups', some.filter(({ is_race }) => !is_race)],
      ['Races', some.filter(({ is_race }) => is_race)],
    ] as const
    const followers =
      !they && 'followers'.includes(wanted)
        ? lines
            .filter(({ follows }) => follows)
            .sort((a, b) => +alone.has(b.id) - +alone.has(a.id) || byName(a, b))
        : []
    const names = new Set(lines.map(({ name }) => name))
    /** Whoever is not in the plugins any more is left out. */
    const near = (they ? [] : (played?.met ?? []))
      .filter(({ name }) => names.has(name) && name.toLowerCase().includes(wanted))
      .slice(0, MOST)
      .flatMap(({ name, look }) =>
        lines.filter((one) => one.name === name).map((one): Line => [one, name, look]),
      )
    return (
      <>
        {they && (
          <Part
            title={they}
            about={howMany(shown)}
            aside={
              <button
                className="at-btn t-small"
                disabled={saving}
                onClick={() => {
                  past.tags[they] = chosen
                  go(they)
                }}
              >
                Choose a look for all of them
              </button>
            }
          />
        )}
        {near.length > 0 && (
          <Part
            title="Near you in your last game"
            about="The last ones come first, with the look that they had then."
          >
            <Everybody lines={near} query="" {...persons} />
          </Part>
        )}
        {followers.length > 0 && (
          <Part
            title="Followers"
            about={
              everybody && !is!.people.followers
                ? 'They only get a look that you choose for them alone, since Followers is off in General.'
                : 'They can follow you, or could later.'
            }
          >
            <Everybody
              // The reason is above all of them.
              lines={told(followers).map(([one, name, look]): Line => [
                one,
                name,
                look.replace(/: can follow you.*/, ''),
              ])}
              query=""
              {...persons}
            />
          </Part>
        )}
        {parts.map(
          ([title, all]) =>
            all.length > 0 && (
              <Part key={title} title={title}>
                <ul className="at-facts groups">
                  {all.map(({ name }) => {
                    const rule = shared.find((one) => one.name === name)
                    const usual = everybody ? 'As in General' : 'As in the game'
                    return (
                      <li key={name}>
                        <button className="at-link t-body" onClick={() => go(name)}>
                          {name}
                        </button>
                        <span className="t-small muted">{rule ? summary(is!, rule) : usual}</span>
                        <span className="t-small muted">{getting(name)}</span>
                      </li>
                    )
                  })}
                </ul>
              </Part>
            ),
        )}
        {single.length > 0 && (
          <Part title="Individual people" about="Press a name to see and choose their look.">
            <Everybody lines={single} query="" {...persons} />
          </Part>
        )}
        {crowds.length > 0 && (
          <Part
            title="Several people with one name"
            about="Such as bandits and guards. What you choose counts for all of them."
          >
            <Everybody lines={crowds} query="" {...persons} />
          </Part>
        )}
        {!single.length && !crowds.length && (!some.length || !wanted) && (
          <p className="t-small muted" role="status">
            {wanted ? 'No adult has this name.' : 'There is nobody in this profile.'}
          </p>
        )}
      </>
    )
  }
  return (
    <Bench
      {...frame}
      state={state}
      rail={
        <>
          <div className="scroll">
            <RailLine
              name="General"
              icon="settings"
              here={at === EVERYONE}
              own={!!all.shares && everybody && !same(all.shares, withStart('natural', FIRST))}
              end={dressed && !looking ? dressed.toLocaleString('en-US') : undefined}
              go={() => go(EVERYONE)}
            />
            <RailLine name="People" icon="people" here={at === PEOPLE} go={() => go(PEOPLE)} />
            <RailLine
              name="Your mods"
              icon="mods"
              here={at.startsWith(MODS)}
              own={!!all.without || !!all.types}
              go={() => go(MODS)}
            />
            <RailLine
              name="Your character"
              icon="person"
              here={at === YOU}
              own={player !== null}
              go={() => go(YOU)}
            />
            {(personal.length > 0 || one) && (
              <div className="cats">
                <p className="t-small muted">Individual people</p>
                {[...personal, ...(one && !theirs ? [one] : [])].map((rule) => (
                  <RailLine
                    key={rule.who.npcs![0]}
                    name={rule.name}
                    icon="person"
                    about={isEmpty(rule) ? undefined : 'Your own choice'}
                    here={!!one && (rule === one || rule === theirs)}
                    own={!isEmpty(rule)}
                    go={() => meet({ name: rule.name, ids: rule.who.npcs! })}
                  />
                ))}
              </div>
            )}
            {rails.map(
              ([title, all]) =>
                all.length > 0 && (
                  <div className="cats" key={title}>
                    <p className="t-small muted">{title}</p>
                    {all.map(({ name, npcs }) => {
                      const own = shared.find((one) => one.name === name)
                      return (
                        <RailLine
                          key={name}
                          name={name}
                          icon={signOf(name)}
                          about={
                            own?.stay
                              ? 'They stay as they are'
                              : own
                                ? 'Your own choice'
                                : undefined
                          }
                          here={at === name}
                          quiet={own ? own.stay : !everybody}
                          own={!!own}
                          end={npcs.toLocaleString('en-US')}
                          go={() => go(name)}
                        />
                      )
                    })}
                  </div>
                ),
            )}
          </div>
        </>
      }
      head={
        <>
          {bag && <Back to="your mods" go={() => go(MODS)} />}
          <h2 className="t-strong">
            {(one ?? group)?.name ??
              bag?.title ??
              (at === YOU
                ? 'Your character'
                : at === PEOPLE
                  ? 'People'
                  : at === CHANGES
                    ? 'What changes'
                    : at === EVERYONE
                      ? 'General'
                      : 'Your mods')}
          </h2>
          {guest && (
            <Other
              name="Choose clothes"
              n={knownAs(guest, those).size}
              go={open('clothing', undefined, knownAs(guest, those))}
            />
          )}
          {at === PEOPLE && (
            <div className="every">
              {is.kinds.tags && (
                <ByTag names={is.kinds.tags} all={lines} value={chosen} set={setChosen} />
              )}
              <Find text="Find people" value={query} set={setQuery} />
            </div>
          )}
          {at === MODS && <Find text="Find a type or a look" value={wanted} set={setWanted} />}
          {group && !ofTags && (everybody || rule || past.rules[at]) && (
            <Switch
              label={`A look for ${group.name}`}
              on={rule ? !rule.stay : everybody}
              disabled={saving}
              set={turn}
            />
          )}
          {at === EVERYONE && !zero && (
            <Switch
              label="A look for everyone"
              on={everybody}
              disabled={saving || (!everybody && !shapes && !skins)}
              set={turnAll}
            />
          )}
        </>
      }
      buttons={
        <Acts
          {...acts}
          off={why}
          supply={missing && supply(missing.page, missing.name)}
          first={
            everybody || all.rules.length || all.player
              ? undefined
              : shapes || skins
                ? { name: 'Give everyone a look', go: () => turnAll(true) }
                : { name: 'Browse mods', go: browse }
          }
        />
      }
    >
      <section className={'at-pane looks' + (bag ? ' closet' : '')} key={at}>
        {at === PEOPLE ? (
          everybodyHere()
        ) : at === CHANGES ? (
          changed.length ? (
            <People
              title="Once you save"
              lines={told(changed).map(([one, name, now]) => {
                const had = before?.get(one.id)
                return [one, name, now + (had && gets(had) ? `. Until now: ${about(had)}` : '')]
              })}
              {...persons}
            />
          ) : (
            <p className="t-body muted">Nobody changes.</p>
          )
        ) : one ? (
          single(one)
        ) : bag ? (
          <LookBag
            {...{ is, bag, setTags }}
            start={kindAt}
            find={findAt}
            for={whomAt}
            about={bag.key === 'paints' && later}
            out={outOf(bag.key)}
            types={all.types}
            disabled={saving}
            setOut={(names) => setOut(bag.key, names)}
          />
        ) : at === MODS ? (
          <LookMods
            {...{ is, bags }}
            out={outOf}
            query={wanted}
            go={(...where) => go([MODS, ...where].join('\n'))}
          />
        ) : rule?.stay ? (
          <>
            <p className="t-body muted">
              They keep the look that they have in the game.
              {chosenIn.length > 0 && ' Those below have a choice of their own.'}
            </p>
            {chosenIn.length > 0 && <People lines={told(chosenIn)} {...persons} />}
          </>
        ) : at === YOU ? (
          <>
            <p className="t-body">
              Your character gets this shape. Their face, skin and hair stay as you made them.
            </p>
            {wrongForYou && (
              <Part title="Good to know">
                <p className="t-body">
                  “{player}” is for {SEXES[wrongForYou.sexes[0]!]}, but you play a{' '}
                  {you === 'male' ? 'man' : 'woman'} in your newest save. That character keeps the
                  shape from the game.
                </p>
              </Part>
            )}
            <Choices
              title="Shape"
              label="Shape of your character"
              find="Find a shape"
              {...signed('presets', {
                all: [
                  { value: AUTOMATIC, name: 'No change' },
                  ...inTypes(
                    is,
                    'presets',
                    byFit(shapesForYou),
                    // Those that do nothing for this character come last.
                    shapesForYou.map((one) => ({ ...one, fits: one.fits && isForYou(one.sexes) })),
                  ),
                  ...(player && !is.presets.some(({ name }) => name === player)
                    ? [{ value: player, name: player, about: 'Not in this profile' }]
                    : []),
                ],
              })}
              chosen={(name) => name === (player ?? AUTOMATIC)}
              disabled={saving}
              press={(name) => choose({ ...all, player: name || null })}
            />
          </>
        ) : group ? (
          <>
            {warnings(at)}
            {!group.npcs && (
              <p className="t-small muted">
                Nobody in this profile belongs to them, so a choice here does nothing.
              </p>
            )}
            {group.is_race && firstJob && (
              <p className="t-small muted">
                Whoever is in a group with a choice of its own, such as {firstJob.name}, gets that
                one.
              </p>
            )}
            {crowd(at)}
            {(['female', 'male'] as const).map(
              (sex) =>
                shows(sex) && (
                  <ByType
                    key={sex}
                    is={is}
                    bag="presets"
                    draw={draw.presets}
                    of={known(presets, rule?.presets).filter((one) => one.sex === sex)}
                    any={(kind) => `${ANY[sex]}/${kind}`}
                    title={`Shape of the ${SEXES[sex]}`}
                    about="Choose one or more. Each person always gets the same one of them."
                    label={`Shape of ${SEXES[sex]} for ${at}`}
                    find="Find a shape"
                    {...signed('presets', pickShape(sex), sex)}
                  />
                ),
            )}
            {!!lost?.length && (
              <Part
                title="Shapes that are gone"
                about={`${list(lost.map((name) => lookName(is, name)))} ${lost.length === 1 ? 'is' : 'are'} not in this profile.`}
                aside={
                  <button
                    className="at-btn t-small"
                    disabled={saving}
                    onClick={() =>
                      change({ presets: rule!.presets.filter((name) => !lost.includes(name)) })
                    }
                  >
                    Leave out
                  </button>
                }
              />
            )}
            {(is.skins.length > 0 || !!rule?.skins.length) && (
              <ByType
                is={is}
                bag="skins"
                draw={draw.skins}
                of={theirSkins}
                only={only}
                any={(kind) => `${ALL}/${kind}`}
                title="Skin"
                label={`Skin for ${at}`}
                find="Find a skin"
                {...signed(
                  'skins',
                  pick('skins', marked('skins', byFit(theirSkins)), automatic('skin')),
                )}
              />
            )}
            {(is.paints.length > 0 || !!rule?.paints.length) && (
              <ByType
                is={is}
                bag="paints"
                draw={draw.paints}
                of={theirInk}
                only={only}
                any={(kind) => `${ALL}/${kind}`}
                title="Tattoos and paint"
                about={later}
                label={`Tattoos for ${at}`}
                find="Find a tattoo"
                {...signed(
                  'paints',
                  pick('paints', marked('paints', paints(theirInk)), [
                    {
                      value: AUTOMATIC,
                      name: 'Automatic',
                      about: everybody && has('paints') ? 'As many as in General' : 'None',
                    },
                    { value: ALL, name: 'Any tattoo or paint' },
                  ]),
                )}
              />
            )}
            {!!rule?.paints.length && (
              <Part
                title="How many get a tattoo"
                aside={
                  counts &&
                  !looking && <span className="t-small muted">{people(counts.paints)}</span>
                }
              >
                <Tiles
                  label={`How many of ${at} get a tattoo`}
                  all={(CHANCES.some(([chance]) => chance === rule.chance)
                    ? CHANCES
                    : [...CHANCES, [rule.chance, `${rule.chance} of 100`] as const]
                  ).map(([chance, name]) => ({ value: String(chance), name }))}
                  chosen={(chance) => chance === String(rule.chance)}
                  disabled={saving}
                  press={(chance) => change({ chance: Number(chance) })}
                />
              </Part>
            )}
            {members.length > 0 && <People lines={told(members)} {...persons} />}
          </>
        ) : (
          <>
            {zero && (
              <p className="t-body">
                Atrium can give each adult a shape and a skin that fit their body, so people do not
                all look the same. Children and people with a skin of their own stay as they are.
              </p>
            )}
            {!everybody && bodies}
            <Problems {...{ plan, open, supply }} disabled={saving} />
            {failed && last}
            {everybody && (
              <>
                {hasTypes && (
                  <Part
                    title="How people look"
                    about="A start for the shapes. You can still change each number below."
                  >
                    <Tiles
                      label="How people look"
                      all={STARTS}
                      chosen={(value) => value === start}
                      disabled={saving}
                      press={(start) => choose({ ...all, shares: withStart(start as Start) })}
                    />
                  </Part>
                )}
                {crowd()}
                {(hasTypes || is.paints.length > 0) && (
                  <Part
                    title="Looks fit the work"
                    about="Guards and smiths are more often athletic, mages and poor people slim, cooks and rich people fuller. War paint is only for fighters, and scars and dirt only for them and for those with hard work. Your own choices come first."
                    aside={
                      <Switch
                        label="Looks fit the work"
                        on={work}
                        disabled={saving}
                        set={(on) => choose({ ...all, work: on ? undefined : false })}
                      />
                    }
                  />
                )}
                {sliders(
                  'presets',
                  'Shapes',
                  'How many of 100 people get each type. Types on Automatic share the rest.',
                )}
                {bodies}
                {sliders('skins', 'Skins', 'How many of 100 people get a skin of each type.')}
                {sliders(
                  'paints',
                  'Tattoos and paint',
                  later || 'How many of 100 people get one. Somebody can have several of these.',
                )}
              </>
            )}
            {!everybody && !shared.length && personal.length > 0 && (
              <Part
                title={`${list(personal.map(({ name }) => name))} ${ownOnes(personal, lines) === 1 ? 'keeps' : 'keep'} what you chose`}
                about="You chose a look for them alone, and that is still on."
                aside={
                  <button
                    className="at-btn t-small"
                    disabled={saving}
                    onClick={() => {
                      past.single = [...personal, ...rest(past.single, personal)]
                      choose({ ...all, rules: [] })
                    }}
                  >
                    Turn off too
                  </button>
                }
              />
            )}
            {(!zero || is.people.followers) && (
              <Part
                title="Followers"
                about="If this is off, a follower only gets a look that you choose for them alone. NPC clothing has the same switch."
                aside={
                  <Switch
                    label="A look for followers"
                    on={is.people.followers}
                    disabled={saving}
                    set={followersToo}
                  />
                }
              />
            )}
            <Part
              title="Heights"
              about="Each adult is smaller or taller by chance, most only a little. Your character does not change."
              aside={
                <Switch
                  label="Different heights"
                  on={heights > 0}
                  disabled={saving}
                  set={(on) => choose({ ...all, heights: on ? HEIGHTS : undefined })}
                />
              }
            >
              {heights > 0 && (
                <Percent
                  value={heights}
                  disabled={saving}
                  set={(heights) => choose({ ...all, heights })}
                />
              )}
            </Part>
            {(old || shapes! > 0) && (
              <Part
                title="Old people"
                about="If this is on, they get a shape by chance too. Else they keep theirs, unless you choose one."
                aside={
                  <Switch
                    label="Shapes for old people"
                    on={old}
                    disabled={saving}
                    set={(on) => choose({ ...all, old: on || undefined })}
                  />
                }
              />
            )}
            <Problems {...{ plan: toKnow || plan, open, supply }} hints disabled={saving} />
            {!failed && last}
            <Earlier
              all={is.earlier ?? []}
              now={[all, is.saved]}
              about={(rules) => inShort(rules, lines)}
              disabled={saving}
              use={choose}
            />
          </>
        )}
        {isBare && bodies}
      </section>
    </Bench>
  )
}

/** How many people have a look of their own. */
function ownOnes(rules: LooksRule[], all: Person[]) {
  const ids = new Set(rules.flatMap(({ who }) => who.npcs ?? []))
  return sizeOf(all.filter(({ id }) => ids.has(id)))
}

/** What is in a list, in a few words. */
function inShort({ everybody, rules, player, heights, shares }: LooksRules, all: Person[]) {
  const own = ownOnes(rules, all)
  const groups = rules.filter(({ who }) => !who.npcs).length
  const has = [shares?.women, shares?.men].some((one) => one?.presets)
  const start = shares?.start ?? (has ? undefined : 'mixed')
  return [
    ...(everybody ? [STARTS.find(({ value }) => value === start)?.name ?? 'Your own sliders'] : []),
    ...(groups ? [count(groups, 'group')] : []),
    ...(own ? [people(own)] : []),
    ...(heights ? ['heights'] : []),
    ...(player === null ? [] : ['your character']),
  ].join(', ')
}

/** What does not work, with the way to the tool that can repair it. */
function Problems({
  plan,
  hints = false,
  disabled,
  open,
  supply,
}: {
  plan: Answer['plan']
  /** Only what is good to know. */
  hints?: boolean
  disabled: boolean
  open: Open
  supply: (page: number, name: string) => ReactNode
}) {
  const { needs = [] } = plan ?? {}
  const notes = (hints && plan?.notes) || []
  // What is missing stands at the bottom of the window.
  const problems = (plan?.problems ?? [])
    .filter(({ is_hint = false }) => is_hint === hints)
    .map((one) => ({ ...one, lines: one.lines.filter((line) => !needs.includes(line)) }))
    .filter(({ lines }) => lines.length)
  return (
    problems.length + notes.length > 0 && (
      <Part title={hints ? 'Good to know' : 'What does not work yet'}>
        <ul className="at-facts problems">
          {problems.map(({ title, lines, open: tool }) => {
            const go = tool && open(tool.kind, tool.at)
            const text = tool && OPEN[tool.kind]
            const mod = title.startsWith(SKELETON.name) && supply(SKELETON.page, SKELETON.name)
            // The button beside it says how.
            const what = go ? title.replace(/[.,][^.,]* in Outfit builder$/, '') : title
            // Such as "KnightSet: 132", the clothes with how many can wear them.
            const clothes = lines.some((line) => /: \d+$/.test(line))
            const own = lines.map((line) =>
              line.replace(
                /^(.*): (\d+)$/,
                (_, of: string, n: string) => `${nameOf(of)} (${(+n).toLocaleString('en-US')})`,
              ),
            )
            return (
              <li key={title}>
                <div>
                  <span className="t-body">{what}</span>
                  <span className="t-small muted">{own.join(clothes ? ', ' : '. ')}</span>
                </div>
                {go && (
                  <button
                    className="at-btn t-small"
                    aria-label={`${text}: ${title}`}
                    disabled={disabled}
                    onClick={go}
                  >
                    {text}
                  </button>
                )}
                {mod}
              </li>
            )
          })}
          {notes.map((note) => (
            <li key={note}>
              <span className="t-body">{note}</span>
            </li>
          ))}
        </ul>
      </Part>
    )
  )
}

const isEmpty = ({ presets, skins, paints, stay }: LooksRule) =>
  !stay && !presets.length && !skins.length && !paints.length
const without = (all: string[], name: string) => all.filter((one) => one !== name)

/** By their names, and those who get something come first. Whoever never changes stays in their place. */
function inOrder(is?: Answer) {
  const all = [...(is?.plan?.npcs ?? is?.adults ?? [])].sort(byName)
  const never = new Set(is?.people.never)
  const isFirst = all.map((one) => gets(one) || never.has(one.id))
  const lines = [...all.filter((_, i) => isFirst[i]), ...all.filter((_, i) => !isFirst[i])]
  return { lines, dressed: all.filter(gets).length }
}

/** Those for another body come last. Shapes go from slim to full, so that neighbours look alike. */
function tilesOf(
  all: (Tagged & {
    name: string
    sex?: Sex
    sexes?: Sex[]
    fits: boolean
    now?: boolean
    size?: number
    megabytes?: number
  })[],
  words: (one: Tagged) => string,
): Tile[] {
  const sexOf = ({ size, sexes }: (typeof all)[number]) =>
    size !== undefined ? +!!sexes?.includes('male') : 0
  return [...all]
    .sort(
      (a, b) =>
        +b.fits - +a.fits ||
        sexOf(a) - sexOf(b) ||
        (a.size ?? Infinity) - (b.size ?? Infinity) ||
        0,
    )
    .map(({ name, sex, sexes, fits, now, size, megabytes, ...tags }) => ({
      value: name,
      name,
      about: [
        whomFor({ sex, sexes }),
        ...(fits && !tags.out && size !== undefined ? [sized(size, 'now')] : []),
        ...(megabytes ? [`${megabytes.toLocaleString('en-US')} MB`] : []),
        ...(now ? ['The one that people have now'] : []),
        ...(tags.made_for ? [`Made for ${tags.made_for}`] : []),
        ...(fits ? [] : ['Made for another body']),
        ...(tags.mod && tags.mod !== name ? [`From ${tags.mod}`] : []),
      ].join('. '),
      words: words(tags),
    }))
}

/** The colour of a skin, or a sign if nobody knows it. */
const Patch = ({ colour }: { colour?: string }) =>
  colour ? (
    <span className="picture" aria-hidden="true">
      <span className="patch" style={{ background: colour }} />
    </span>
  ) : (
    <Sign icon="looks" />
  )

/** One line for each name. */
function merge(all: Answer['presets']) {
  type One = Omit<Answer['presets'][0], 'sex'> & { sexes: Sex[] }
  const found = new Map<string, One>()
  for (const { sex, ...more } of all) {
    const { name, fits, mod } = more
    const one = found.get(name)
    // For women and for men it is not the same.
    if (one)
      found.set(name, {
        ...one,
        mod: [...new Set([one.mod, mod])].filter(Boolean).join(' and '),
        sexes: [...one.sexes, sex],
        fits: one.fits || fits,
        size: undefined,
      })
    else found.set(name, { ...more, sexes: [sex] })
  }
  return [...found.values()]
}

/** "Any shape for men", or a type such as "Any slim for women" */
const lookName = (is: Answer, name: string) => {
  const whose = /^\*(women|men)\b/.exec(name)?.[1]
  const type = isType(name) && `Any ${typeName(is, kindIn(name)).toLowerCase()}`
  if (!type) return whose ? `Any shape for ${whose}` : name
  return whose ? `${type} for ${whose}` : type
}
/** "Slim. Any skin. A tattoo for one in four" */
function summary(is: Answer, { presets, skins, paints, chance, stay }: LooksRule) {
  if (stay) return 'They stay as they are'
  const names = (all: string[], what: string) =>
    all.includes(ALL) || Object.values(ANY).every((any) => all.includes(any))
      ? [`Any ${what}`]
      : all.length
        ? [list(all.map((name) => lookName(is, name)))]
        : []
  const few = CHANCES.find(([n]) => n === chance)?.[1] ?? `${chance} of 100`
  return [
    ...names(presets, 'shape'),
    ...names(skins, 'skin'),
    ...(paints.length ? [`Tattoos for ${few.toLowerCase()}`] : []),
  ].join('. ')
}

/** Another version of a mod can give its people other numbers. Whoever has a choice of their own is
 * found again by their name then, if only one adult has it. */
function foundAgain(rules: LooksRule[], all: Gets[]) {
  const idsOf = ({ id, other_records = [] }: Gets) => [id, ...other_records]
  const there = new Set(all.flatMap(idsOf))
  const chosen = new Set(rules.flatMap(({ who }) => who.npcs ?? []))
  return rules.map((rule) => {
    if (!rule.who.npcs || rule.who.npcs.some((id) => there.has(id))) return rule
    const same = all.filter(({ name }) => name === rule.name)
    const npcs = [...new Set(same.flatMap(idsOf))]
    const isOne = sizeOf(same) === 1 && !npcs.some((id) => chosen.has(id))
    return isOne ? { ...rule, who: { npcs } } : rule
  })
}
/** They roll once more. After as many times as the program counts, it is the first look again. */
function anew(all: Gets[], again: LooksRules['again'] = {}) {
  const next = { ...again }
  for (const { id, is_rolled } of all) if (is_rolled) next[id] = ((next[id] ?? 0) + 1) % 256
  return next
}

type Row = {
  title: string
  bag: Bag
  what: string | null
  by: string
  woman?: boolean
  whose: Gets[]
}
/** All that somebody gets, with a picture of each, what decided it, and whose it is. */
function Now({
  all,
  draw,
  old,
  clothes,
  children,
}: {
  all: Gets[]
  draw: Record<Bag, Draw>
  /** The new ones are on their way. It stays, so that nothing below it jumps. */
  old: boolean
  /** What they wear, if they are one person. */
  clothes?: ReactNode
  children: ReactNode
}) {
  const each = (
    title: string,
    bag: Bag,
    of: (one: Gets) => [what: string | null, by: string][],
  ) => {
    const found = new Map<string, Row>()
    for (const one of all)
      for (const [what, by] of of(one)) {
        const key = (what ?? '') + '\n' + by
        const woman = one.woman ?? undefined
        const row = found.get(key) ?? { title, bag, what, by, woman, whose: [] }
        row.whose.push(one)
        found.set(key, row)
      }
    return [...found.values()]
  }
  const size = sizeOf(all)
  const weight = all.length === 1 ? all[0]!.weight : undefined
  const rows = [
    ...each('Shape', 'presets', (one) => [[one.shape, one.shape_by]]),
    ...each('Skin', 'skins', (one) => [[one.skin, one.skin_by]]),
    ...each('Tattoo', 'paints', (one) =>
      one.paints.map((paint): [string, string] => {
        const at = paint.search(/, (by|from|for|made|with|because) /)
        return at < 0 ? [paint, ''] : [paint.slice(0, at), paint.slice(at + 2)]
      }),
    ),
  ]
  return (
    <Part title="What they get now" aside={children}>
      <ul className="tiles large now" aria-label="What they get now" aria-busy={old}>
        {clothes}
        {rows.slice(0, MOST).map(({ title, bag, what, by, woman, whose }) => (
          <li key={title + what + by}>
            {several(
              oneOf(what ?? '').map((name) => (
                <Fragment key={name}>{draw[bag](name, woman, weight)}</Fragment>
              )),
            )}
            <span className="name t-strong">
              {what ? upper(readable(what, bag)) : 'As in the game'}
            </span>
            <span className="muted t-small">
              {[title, ...(by && by !== NOBODY ? [plainer(by)] : [])].join(', ')}
              {sizeOf(whose) < size &&
                `. For ${sizeOf(whose).toLocaleString('en-US')} of ${people(size)}`}
            </span>
          </li>
        ))}
      </ul>
      {rows.length > MOST && <p className="t-small muted">And {rows.length - MOST} more.</p>}
    </Part>
  )
}
/** What one person wears, as it is saved. The first reason that is sure counts. */
function Worn({ one, maker, busy }: { one: Gets; maker: Mirror; busy: boolean }) {
  const [is, setIs] = useState<{ id: string; day?: Reason[] }>()
  const pictures = usePictures(maker.pictures, busy)
  useEffect(() => {
    let isHere = true
    const know = (day?: Reason[]) => isHere && setIs({ id: one.id, day })
    maker.person(one.id).then(
      ({ clothes }) => know(clothes?.day),
      // Without an answer the look is still right.
      () => know(),
    )
    return () => void (isHere = false)
  }, [one.id])
  const day = is?.id === one.id ? is.day : undefined
  if (is?.id === one.id && !day) return null
  const wears = day?.find(({ sure }) => sure)
  const by = !wears
    ? undefined
    : wears.place === 'the NPC itself'
      ? 'their own'
      : wears.place.includes('Atrium clothing')
        ? 'from NPC clothing'
        : 'from a mod'
  return (
    <li>
      <Picture of={wears?.gives.id} icon="outfits" woman={one.woman} pictures={pictures} />
      <span className="name t-strong">
        {wears ? nameOf(wears.gives.name) || 'Without a name' : day ? 'None' : 'Looking'}
      </span>
      <span className="muted t-small">{['Clothes', by].filter(Boolean).join(', ')}</span>
    </li>
  )
}
/** In percent: what the switch starts with, and the most that the program takes. */
const [HEIGHTS, MOST_HEIGHTS] = [4, 10]
/** How much smaller or taller people can be. */
function Percent({
  value,
  disabled,
  set,
}: {
  value: number
  disabled: boolean
  set: (value: number) => void
}) {
  const [draft, setDraft] = useState(String(value))
  useEffect(() => setDraft(String(value)), [value])
  return (
    <label className="percent t-small">
      Height variation
      <input
        type="number"
        min={1}
        max={MOST_HEIGHTS}
        aria-label="Height variation in percent"
        value={draft}
        disabled={disabled}
        onChange={(e) => setDraft(e.currentTarget.value)}
        ref={settled((text) => {
          // Without a number it stays as it was.
          const now = Math.min(MOST_HEIGHTS, Math.max(1, Math.round(+text || value)))
          setDraft(String(now))
          if (now !== value) set(now)
        })}
      />
      %<span className="muted">From 1 to {MOST_HEIGHTS}</span>
    </label>
  )
}

/** Many bandits have many looks. */
const MOST = 12

type Gets = NonNullable<NonNullable<Mirror['is']>['plan']>['npcs'][number]
const gets = (one: Gets) => !!(one.shape || one.skin || one.paints.length)
/** The same text as long as nobody sees another look. By which rule it is does not count. */
function looksOf(one?: Gets) {
  if (!one) return ''
  const { shape, example, skin, paints } = one
  const text =
    looks.get(one) ??
    [shape, example, skin, ...paints.map((paint) => paint.replace(/, by .*$/, ''))].join('\n')
  looks.set(one, text)
  return text
}
const looks = new WeakMap<Gets, string>()
/** What somebody has by the rule for them alone, and what else they get. */
function ownFirst(one: Gets, rule?: string) {
  if (rule === undefined || !gets(one)) return about(one)
  const isOwn = (by: string) => by.includes(`by the rule "${rule}"`)
  const [own, more] = [true, false].map((own) => ({
    ...one,
    shape: isOwn(one.shape_by) === own ? one.shape : null,
    skin: isOwn(one.skin_by) === own ? one.skin : null,
    paints: one.paints.filter((paint) => isOwn(paint) === own),
  })) as [Gets, Gets]
  if (!gets(own)) return `Own choice does not count. They get ${about(more)}`
  own.paints = own.paints.map((paint) => paint.replace(`, by the rule "${rule}"`, ''))
  return OWN + about(own) + (gets(more) ? `. Also ${about(more)}` : '')
}

/** Up to four of the things that the game chooses from. Three would leave a hole. */
function oneOf(names: string) {
  const all = /^one of (.*?)( and \d+ more)?$/.exec(names)?.[1]!.split(', ') ?? [names]
  return all.slice(0, all.length < 4 ? 2 : 4)
}
/** Names stay as they are. */
const upper = (text: string) => text.replace(/^one of /, 'One of ')
const ONE_OF: Record<Bag, string> = { presets: 'shape', skins: 'skin', paints: 'tattoo' }
/** Names of many things say nothing. */
const reader = (bag: Bag) =>
  once((names) =>
    names
      .replace(
        /^one of (.*) and (\d+) more$/,
        (_, names: string, more: string) =>
          `one of ${count(names.split(', ').length + +more, ONE_OF[bag])}`,
      )
      .replace(/^one of (.*), (.*)$/, '$1 or $2'),
  )
const READ: Record<Bag, (names: string) => string> = {
  presets: reader('presets'),
  skins: reader('skins'),
  paints: reader('paints'),
}
const readable = (names: string, bag: Bag) => READ[bag](names)
const reason = once(plainer)
const texts = new WeakMap<Gets, string>()
function about(one: Gets) {
  const text = texts.get(one) ?? described(one)
  texts.set(one, text)
  return text
}
function described(one: Gets) {
  // Several people in one line have several shapes, and a list of names says nothing.
  const shape = one.shape && readable(one.shape, 'presets')
  const skin = one.skin && readable(one.skin, 'skins')
  // The game chooses from very many tattoos, of several types.
  const isLong = (paint: string) =>
    /^one of .* and \d+ more\b/.test(paint) || /^one of ([^,]*, ){2}(?!by |made for )/.test(paint)
  const long = one.paints.filter(isLong)
  const isRare = long.every((paint) => /\bfor \d+ of 100\b/.test(paint))
  // That it is by chance is nothing special.
  const paints = one.paints
    .filter((paint) => !isLong(paint))
    .map((paint) => paint.replace(', by chance, from General', ''))
  const others = [skin, ...paints].filter((thing) => thing != null)
  const things = [shape, list(others)].filter(Boolean).join(' with ')
  const tattoo = long.length && `${isRare ? 'some' : 'each'} with a tattoo`
  if (things || tattoo) return plainer([things, tattoo].filter(Boolean).join(', '))
  const why = new Set([one.shape_by, one.skin_by].filter((by) => by !== NOBODY).map(reason))
  return ['As in the game', ...(why.size ? [[...why].join('. ')] : [])].join(': ')
}
