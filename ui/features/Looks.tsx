import { useMemo, useState, type ReactNode } from 'react'
import type { Looks as Answer, LooksRule, LooksRules, Sex } from '../looks'
import type { IconName } from '../icons'
import { Acts, Back, Bench, Choices, Find, Part, Switch, Tiles, type Tile } from './Bench'
import {
  apart,
  Everybody,
  NOBODY,
  Kept,
  LastGame,
  ONE,
  Other,
  plainer,
  put,
  rest,
  ruleOf,
  knownAs,
  OWN,
  Partly,
  pressed,
  signOf,
  sizeOf,
  together,
  type Chosen,
  type Open,
} from './Person'
import { RailLine } from './Rail'
import { people, same, type Mirror } from './dress'
import { Figure, nameOf, Picture, Sign, usePictures } from './Garments'
import { count, list, sized } from './words'

const ALL = '*'
/** All shapes for the women, or for the men. */
const ANY: Record<Sex, string> = { female: '*women', male: '*men' }
const NONE: LooksRules = { everybody: false, rules: [], player: null }
/** What a tile means that asks for nothing. */
const AUTOMATIC = ''
/** What the window shows apart from the groups. */
const EVERYONE = ''
const YOU = '*'
/** The pages for what the mods bring, by the names of these lists in the rules. */
const BAG = '*in '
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
const SEXES: Record<Sex, string> = { female: 'women', male: 'men' }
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
  const { is, looking, error, saving, busy, rules: all } = maker
  const { neverChange, person, followersToo, played } = maker
  const [first] = useState(() => who && together(all.rules, who))
  const [at, setAt] = useState(first ? ONE + first.ids[0] : EVERYONE)
  const [query, setQuery] = useState('')
  const works = percent ?? (is ? saving || looking : !error && !deploy)
  const frame = { title: 'NPC looks', works, close, note: children }
  const nothing = !all.everybody && !all.rules.length && all.player === null && !all.heights
  const acts = { maker, none: NONE, idle: nothing && !is?.saved, off, deploy }
  const { lines, dressed } = useMemo(() => inOrder(is), [is])
  const pictures = usePictures(async (textures) => {
    const all = await maker.tattoos(textures)
    return all.map(({ file, why }) => ({ women: file, men: null, why }))
  }, saving || busy)
  const [past] = useState(() => {
    const past = maker.memory({
      /** What a group had before it was turned off in this window. */
      rules: {} as Record<string, LooksRule | undefined>,
      /** All groups that had something of their own before everybody was turned off. */
      groups: [] as LooksRule[],
      /** The choices for single people that were turned off with all others. */
      single: [] as LooksRule[],
      /** Those whose page was open. */
      people: {} as Record<string, Chosen>,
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

  const { everybody, rules, player, heights = false } = all
  const choose = (next: LooksRules) =>
    maker.choose({ ...next, rules: apart(next.rules, is.groups) })
  const { plan, needed } = is
  const fitting = new Set(is.presets.filter(({ fits }) => fits).map(({ name }) => name))
  /** One for another body does not count if one for the other sex has its name and fits. */
  const presets = is.presets.filter(({ name, fits }) => fits || !fitting.has(name))
  /** Nobody gets the body without a shape by chance, so it does not count. */
  const real = presets.filter(({ plain }) => !plain)
  const [shapes, skins] = [merge(real), is.skins].map(
    (list) => list.filter(({ fits }) => fits).length,
  )
  // Without it, everybody can still look as before again.
  const needs = nothing && needed ? [] : (plan?.needs ?? [])
  const missing = NEEDED.find(({ name }) => needs.some((need) => need.startsWith(name)))
  const done = needed ? ' once you save.' : ', and it is saved.'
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
              ? `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} a look${done}`
              : player !== null
                ? is.presets.some(({ name }) => name === player)
                  ? heights
                    ? `Your character gets a shape, and everybody a height of their own${done}`
                    : `Only your character gets a shape${done}`
                  : 'The shape of your character is not in this profile any more.'
                : heights
                  ? `Everybody gets a height of their own${done}`
                  : !nothing
                    ? 'Nobody gets a new look with this list.'
                    : needed
                      ? 'Everybody looks as before again once you save.'
                      : shapes || skins
                        ? `Your mods have ${count(shapes!, 'shape')} and ${count(skins!, 'skin')} that fit.`
                        : 'Your mods have no shape or skin that fits. Install one, then deploy.'
  const why = off ?? (needs.length ? 'Install what is missing first' : undefined)

  const place = ({ name }: { name: string }) => is.groups.findIndex((one) => one.name === name)
  const usual = is.groups.filter(({ npcs }) => npcs > 0)
  /** The looks of single people. All other rules are about groups. */
  const personal = rules.filter(({ who }) => who.npcs)
  const shared = rules.filter(({ who }) => !who.npcs)
  const gone = shared.filter(({ name }) => !usual.some((group) => group.name === name))
  const groups: Answer['groups'] = [...usual, ...gone.map(({ name }) => ({ name, npcs: 0 }))]
  const guest = past.people[at]
  const theirs = guest && ruleOf(personal, guest.ids)
  const one: LooksRule | undefined = guest && {
    ...{ name: guest.name, presets: [], skins: [], paints: [], chance: 100 },
    ...theirs,
    who: { npcs: guest.ids },
  }
  // One that is gone stays there as long as it is open.
  if (
    at !== EVERYONE &&
    at !== YOU &&
    !at.startsWith(BAG) &&
    !one &&
    !groups.some(({ name }) => name === at)
  )
    groups.push({ name: at, npcs: 0 })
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
  const plain = { name: at, who: { groups: [at] }, presets: [], skins: [], paints: [] }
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
    if (!on) return choose({ ...all, everybody: false, rules: personal })
    // Single people get their own choice again too, if they have no other one by now.
    const single = rest(past.single, personal).reduce(
      (all, one) => put(all, one, true, taken),
      personal,
    )
    past.single = []
    choose({ ...all, everybody: true, rules: [...single, ...groups] })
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
    const lost = own.filter((name) => !known.some(({ value }) => value === name))
    return {
      many: true,
      all: [
        ...first.filter(({ value }) => value !== ALL || !hasAny),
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
  /** Whether the page of this group has shapes for them. */
  const shows = (sex: Sex) =>
    (sex === 'female' ? group?.women : group?.men) !== 0 && presets.some((one) => one.sex === sex)
  /** The same for the shapes of the women or the men, which are one list in the rule. */
  const pickShape = (sex: Sex) => {
    const now = rule?.presets ?? []
    const mine = presets.filter((one) => one.sex === sex)
    const other = sex === 'female' ? 'male' : 'female'
    const own = now.filter((name) => mine.some((one) => one.name === name))
    const any = now.includes(ALL) || now.includes(ANY[sex])
    const canAny = mine.some(({ name, fits, plain }) => fits && !plain && !isOut(name))
    return {
      many: true,
      all: [
        ...automatic('shape').filter(
          ({ value }) => value !== ALL || (!everybody && (any || canAny)),
        ),
        ...marked('presets', paired(byFit(mine), `Counts for the ${SEXES[other]} too`)),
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
    (name) => name !== ALL && !presets.some((one) => one.name === name || ANY[one.sex] === name),
  )
  const counts = plan?.rules.find((one) => one.name === at)

  const go = (to: string) => {
    setQuery('')
    setAt(to)
  }
  const those = one ? lines.filter(({ id }) => one.who.npcs!.includes(id)) : []
  const meet = (who: Chosen) => {
    const to = ONE + who.ids[0]
    past.people[to] = { ...past.people[to], ...who }
    go(to)
  }
  const persons = {
    craft: { is, saving, neverChange, person },
    give: { name: 'Choose a look', go: (who: Chosen) => meet(together(personal, who)) },
  }
  const alone = new Map(personal.flatMap((rule) => rule.who.npcs!.map((id) => [id, rule.name])))
  const told = (all: typeof lines) =>
    all.map((one): [typeof one, string, string] => [
      one,
      one.name,
      // The old answer does not know a new choice.
      looking ? about(one) : ownFirst(one, alone.get(one.id)),
    ])
  /** Those with a choice of their own come first, since they do not get what the group gets. */
  const chosenIn = lines.filter((one) => one.group === at && alone.has(one.id))
  const members = [...chosenIn, ...lines.filter((one) => one.group === at && !alone.has(one.id))]
  const found = query.trim()
  const zero = nothing && !needed
  const own = groups.flatMap(({ name }) => shared.find((one) => one.name === name) ?? [])
  /** Tattoos to choose from, with those for another body at the end. */
  const paints = (sexes: Sex[]) =>
    [...is.paints]
      .filter((one) => !one.sexes || one.sexes.some((sex) => sexes.includes(sex)))
      .sort((a, b) => +(a.fits === false) - +(b.fits === false))
      .map(({ name, places, mod, sexes, fits }) => ({
        value: name,
        name,
        about: [
          `For the ${list(places)}` + (sexes?.length === 1 ? ` of ${SEXES[sexes[0]!]}` : ''),
          ...(fits === false ? ['Made for another body'] : []),
          ...(mod ? [`From ${mod}`] : []),
        ].join('. '),
        words: mod,
      }))
  /** "58 of 120 people" */
  const getting = (name: string) => {
    const those = lines.filter(({ group }) => group === name)
    const some = those.filter(({ shape, skin, paints }) => shape || skin || paints.length)
    const size = groups.find((one) => one.name === name)?.npcs ?? 0
    return plan && !looking && `${some.length.toLocaleString('en-US')} of ${people(size)}`
  }
  const inkOf = new Map(is.paints.map((one) => [one.name, one]))
  const colours = new Map(is.skins.map(({ name, colour }) => [name, colour]))
  const shapeOf = new Map(merge(presets).map((one) => [one.name, one]))
  /** The same with a sign on each: how large a shape is, and the colour of a skin. */
  const signed = <Set extends { all: Tile[] }>(key: 'presets' | 'skins', set: Set) => {
    const signOf = (name: string) => {
      const shape = shapeOf.get(name)
      if (name === AUTOMATIC) return <Sign icon={at === YOU ? 'person' : 'suggested'} />
      if (key === 'skins') return <Patch colour={colours.get(name)} />
      if (!shape) return <Sign icon="people" />
      return <Figure size={shape.size} woman={!shape.sexes.includes('male')} />
    }
    // The same figure on all of them says nothing.
    if (key === 'presets' && !is.presets.some(({ size }) => size !== undefined)) return set
    return { ...set, all: set.all.map((one) => ({ ...one, picture: signOf(one.value) })) }
  }
  const later = is.no_paints && `${is.no_paints}. Your choice is kept for later.`
  /** The same with a picture of each, or with the place where it is. */
  const drawn = <Set extends { all: Tile[] }>(set: Set) => ({
    ...set,
    large: is.paints.some(({ texture }) => texture),
    all: set.all.map((one) => {
      const { texture, places = [] } = inkOf.get(one.value) ?? {}
      const icon = PLACES[places[0]!] ?? 'looks'
      return { ...one, picture: <Picture of={texture} icon={icon} pictures={pictures} /> }
    }),
  })

  /** All that the mods bring, where each can be turned off. */
  const bags = (
    [
      [
        ...(['presets', 'shape', 'Shapes'] as const),
        paired(byFit(merge(real), true), 'One press counts for both'),
        real,
      ],
      ['skins', 'skin', 'Skins', byFit(is.skins, true), is.skins],
      ['paints', 'tattoo', 'Tattoos', paints(['female', 'male']), is.paints],
    ] as [Bag, string, string, Tile[], { name: string; fits?: boolean }[]][]
  ).map(([key, what, title, all, from]) => {
    const fit = new Set(from.filter(({ fits }) => fits !== false).map(({ name }) => name))
    const off = 'Made for another body'
    const tiles = all.map((one) => (fit.has(one.value) ? one : { ...one, off }))
    // The name of a skin is that of its mod, which can change.
    const lost = outOf(key).filter((name) => !all.some(({ value }) => value === name))
    const others = lost.map((name) => ({ value: name, name, about: 'Not in this profile' }))
    return { key, what, title, all: [...tiles, ...others], fit }
  })
  const bag = bags.find(({ key }) => BAG + key === at)

  /** The look of one person, or of all with one name. */
  function single(rule: LooksRule) {
    const now = those
    const { woman, size = 1 } = knownAs(guest!, now)
    const many = size > 1
    const partly = !!theirs && guest!.ids.some((id) => !theirs.who.npcs!.includes(id))
    const sexes: Sex[] = woman === undefined || woman === null ? ['female', 'male'] : []
    if (!sexes.length) sexes.push(woman ? 'female' : 'male')
    /** What was chosen and does not fit, or what the settings for other mods decide instead. */
    const lost = [
      { what: 'Shape', on: rule.presets.length, by: now.map(({ shape_by }) => shape_by) },
      { what: 'Skin', on: rule.skins.length, by: now.map(({ skin_by }) => skin_by) },
    ].flatMap(({ what, on, by }) => {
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
            ? [`${what}: it fits ${fits} of ${people(size)}.`]
            : [`${what}: it does not fit, so they get what their group gets.`]),
      ]
    })
    /** With what that is now, if it is one thing. */
    const auto = (gets: (string | null)[]) => {
      const [one, ...others] = new Set(looking ? [] : gets)
      const about = 'What their group gets' + (one && !others.length ? `: ${one}` : '')
      return { value: AUTOMATIC, name: 'Automatic', about }
    }
    /** What was chosen and is gone can still be seen, and taken back. */
    const known = (all: Tile[], own: string[]) => [
      ...all,
      ...own
        .filter((name) => !all.some(({ value }) => value === name))
        .map((name) => ({ value: name, name, about: 'Not in this profile' })),
    ]
    /** Each person gets one of these, so several only make sense for several people. */
    const some = (key: 'presets' | 'skins' | 'paints', all: Tile[], gets: (string | null)[]) => {
      const own = rule[key]
      return {
        many,
        all: [auto(own.length ? [] : gets), ...known(all, own)],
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
    const inks = paints(sexes)
    const shapes = merge(presets.filter(({ sex }) => sexes.includes(sex)))
    const skins = is!.skins.filter((skin) => skin.sexes.some((sex) => sexes.includes(sex)))
    return (
      <>
        {!looking && !isEmpty(rule) && (
          <>
            <Kept
              all={now}
              why={(one) =>
                one.shape_by !== one.skin_by || one.shape || one.skin || one.paints.length
                  ? undefined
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
        {(shapes.length > 0 || rule.presets.length > 0) && (
          <Choices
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
            )}
          />
        )}
        {(skins.length > 0 || rule.skins.length > 0) && (
          <Choices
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
          <Choices
            title="Tattoos"
            label={`Tattoos of ${rule.name}`}
            find="Find a tattoo"
            about={
              later || (rule.paints.length > 0 && 'They can also get a tattoo from their group.')
            }
            {...drawn(some('paints', marked('paints', inks), []))}
          />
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
          <Find text="Find somebody" value={query} set={setQuery} />
          <div className="scroll">
            <RailLine
              name="Everyone"
              icon="people"
              here={!found && (at === EVERYONE || !!bag)}
              own={!!all.without}
              end={dressed && !looking ? dressed.toLocaleString('en-US') : undefined}
              go={() => go(EVERYONE)}
            />
            <RailLine
              name="Your character"
              icon="person"
              here={!found && at === YOU}
              own={player !== null}
              go={() => go(YOU)}
            />
            {(personal.length > 0 || one) && (
              <div className="cats">
                {[...personal, ...(one && !theirs ? [one] : [])].map((rule) => (
                  <RailLine
                    key={rule.who.npcs![0]}
                    name={rule.name}
                    icon="person"
                    about={isEmpty(rule) ? undefined : 'Your own choice'}
                    here={!found && (rule === one || (!!one && rule === theirs))}
                    own={!isEmpty(rule)}
                    go={() => meet({ name: rule.name, ids: rule.who.npcs! })}
                  />
                ))}
              </div>
            )}
            <div className="cats">
              {groups.map(({ name, npcs }) => {
                const own = shared.find((one) => one.name === name)
                const mine = !!own
                return (
                  <RailLine
                    key={name}
                    name={name}
                    icon={signOf(name)}
                    about={
                      own?.stay ? 'They stay as they are' : mine ? 'Your own choice' : undefined
                    }
                    here={!found && at === name}
                    quiet={own ? own.stay : !everybody}
                    own={mine}
                    end={npcs.toLocaleString('en-US')}
                    go={() => go(name)}
                  />
                )
              })}
            </div>
          </div>
        </>
      }
      head={
        <>
          {!found && bag && <Back to="everyone" go={() => go(EVERYONE)} />}
          <h2 className="t-strong">
            {found
              ? 'People'
              : at === YOU
                ? 'Your character'
                : ((one ?? group)?.name ?? bag?.title ?? 'Everyone')}
          </h2>
          {!found && guest && (
            <Other
              name="Choose clothes"
              n={knownAs(guest, those).size}
              go={open('clothing', undefined, knownAs(guest, those))}
            />
          )}
          {!found && group && (everybody || rule || past.rules[at]) && (
            <Switch
              label={`A look for ${group.name}`}
              on={rule ? !rule.stay : everybody}
              disabled={saving}
              set={turn}
            />
          )}
          {!found && !group && !one && !bag && at !== YOU && !zero && (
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
            everybody || shared.length
              ? undefined
              : shapes || skins
                ? { name: 'Give everyone a look', go: () => turnAll(true) }
                : { name: 'Browse mods', go: browse }
          }
        />
      }
    >
      <section className="at-pane" key={found ? 'found' : at}>
        {found ? (
          <Everybody
            lines={told(lines)}
            query={found}
            none={
              plan
                ? 'No adult has this name.'
                : 'Give everyone a look first. Then you find people here.'
            }
            {...persons}
          />
        ) : one ? (
          single(one)
        ) : bag ? (
          <>
            <p className="t-body">
              {bag.key === 'paints' && 'Nobody has a tattoo before you give some to a group. '}
              Press one to turn it off, then nobody gets it by chance. You can still choose it for a
              group or a person.
              {bag.key === 'skins' && ' People who get no other skin keep the one they have now.'}
            </p>
            <Choices
              title={`${count(bag.fit.size, bag.what)} for the bodies of this profile`}
              about={bag.key === 'paints' && later}
              label={bag.title}
              find={`Find a ${bag.what}`}
              many
              {...(bag.key === 'paints'
                ? drawn({ all: bag.all })
                : signed(bag.key, { all: bag.all }))}
              chosen={(name) => bag.fit.has(name) && !outOf(bag.key).includes(name)}
              seen={(name) => outOf(bag.key).includes(name)}
              every={(found) => {
                const out = outOf(bag.key)
                const those = found.filter((name) => bag.fit.has(name))
                const on = those.filter((name) => !out.includes(name))
                const n = (on.length || those.length).toLocaleString('en-US')
                return (
                  those.length > 1 && (
                    <button
                      className="at-btn t-small more"
                      disabled={saving}
                      onClick={() =>
                        setOut(
                          bag.key,
                          on.length ? [...out, ...on] : out.filter((name) => !those.includes(name)),
                        )
                      }
                    >
                      Turn {on.length ? 'off' : 'on'} these {n}
                    </button>
                  )
                )
              }}
              disabled={saving}
              press={(name) => {
                const out = outOf(bag.key)
                setOut(bag.key, out.includes(name) ? without(out, name) : [...out, name])
              }}
            />
          </>
        ) : rule?.stay ? (
          <>
            <p className="t-body muted">
              They keep the look that they have in the game.
              {chosenIn.length > 0 && ' Those below have a choice of their own.'}
            </p>
            {chosenIn.length > 0 && (
              <Part title="People">
                <Everybody lines={told(chosenIn)} query="" {...persons} />
              </Part>
            )}
          </>
        ) : at === YOU ? (
          <>
            <p className="t-body">
              Your character gets this shape. Their face, skin and hair stay as you made them.
            </p>
            <Choices
              title="Shape"
              label="Shape of your character"
              find="Find a shape"
              {...signed('presets', {
                all: [
                  { value: AUTOMATIC, name: 'As it is' },
                  ...byFit(merge(presets), true),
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
            {(['female', 'male'] as const).map(
              (sex) =>
                shows(sex) && (
                  <Choices
                    key={sex}
                    title={`Shape of the ${SEXES[sex]}`}
                    about="Choose one or more. Each person always gets the same one of them."
                    label={`Shape of ${SEXES[sex]} for ${at}`}
                    find="Find a shape"
                    {...signed('presets', pickShape(sex))}
                  />
                ),
            )}
            {!!lost?.length && (
              <Part
                title="Shapes that are gone"
                about={`${list(lost.map(shapeName))} ${lost.length === 1 ? 'is' : 'are'} not in this profile.`}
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
              <Choices
                title="Skin"
                label={`Skin for ${at}`}
                find="Find a skin"
                {...signed(
                  'skins',
                  pick('skins', marked('skins', byFit(is.skins, true)), automatic('skin')),
                )}
              />
            )}
            {(is.paints.length > 0 || !!rule?.paints.length) && (
              <Choices
                title="Tattoos"
                about={later}
                label={`Tattoos for ${at}`}
                find="Find a tattoo"
                {...drawn(
                  pick('paints', marked('paints', paints(['female', 'male'])), [
                    { value: AUTOMATIC, name: 'None' },
                    { value: ALL, name: 'Any tattoo' },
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
            {members.length > 0 && (
              <Part title="People">
                <Everybody lines={told(members)} query="" {...persons} />
              </Part>
            )}
          </>
        ) : (
          <>
            {zero && (
              <p className="t-body">
                Atrium can give each adult a shape and a skin that fit their body, so people do not
                all look the same. Children and people with a skin of their own stay as they are.
              </p>
            )}
            <Problems plan={plan} disabled={saving} open={open} />
            {played && !zero && <LastGame played={played} got="a look" />}
            {!everybody && !shared.length && personal.length > 0 && (
              <Part
                title={`${list(personal.map(({ name }) => name))} ${personal.length === 1 ? 'keeps' : 'keep'} what you chose`}
                about="You chose a look for them alone, so they do not count as everyone."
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
                about="They can get a look too. It also counts in NPC clothing."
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
              about="Each adult is up to 4 percent smaller or taller, and always stays the same. Your character does not change."
              aside={
                <Switch
                  label="Different heights"
                  on={heights}
                  disabled={saving}
                  set={(on) => choose({ ...all, heights: on || undefined })}
                />
              }
            />
            <Part
              title="Groups"
              about={
                own.length
                  ? undefined
                  : 'Press a group at the left to give it a look of its own, such as strong shapes for guards.'
              }
            >
              {own.length > 0 && (
                <ul className="at-facts groups">
                  {own.map((rule) => {
                    return (
                      <li key={rule.name}>
                        <button className="at-link t-body" onClick={() => go(rule.name)}>
                          {rule.name}
                        </button>
                        <span className="t-small muted">{summary(rule)}</span>
                        <span className="t-small muted">{getting(rule.name)}</span>
                      </li>
                    )
                  })}
                </ul>
              )}
            </Part>
            <Part
              title="What your mods bring"
              about="Press one to see them all, and to turn off what nobody should get."
            >
              <ul className="at-facts groups">
                {bags.map(({ key, what, fit }) => {
                  const used = [...fit].filter((name) => !outOf(key).includes(name))
                  return (
                    <li key={key}>
                      {fit.size ? (
                        <button className="at-link t-body" onClick={() => go(BAG + key)}>
                          {count(fit.size, what)}
                        </button>
                      ) : (
                        <span className="t-body">{count(0, what)}</span>
                      )}
                      <span className="t-small muted">{list(used)}</span>
                      <span className="t-small muted">
                        {used.length < fit.size && `${fit.size - used.length} turned off`}
                      </span>
                    </li>
                  )
                })}
              </ul>
            </Part>
          </>
        )}
      </section>
    </Bench>
  )
}

/** What does not work, with the way to the tool that can repair it. */
function Problems({
  plan,
  disabled,
  open,
}: {
  plan: Answer['plan']
  disabled: boolean
  open: Open
}) {
  const { needs = [], notes = [] } = plan ?? {}
  // What is missing stands at the bottom of the window.
  const problems = (plan?.problems ?? [])
    .map((one) => ({ ...one, lines: one.lines.filter((line) => !needs.includes(line)) }))
    .filter(({ lines }) => lines.length)
  return (
    problems.length + notes.length > 0 && (
      <Part title="Good to know">
        <ul className="at-facts problems">
          {problems.map(({ title, lines, open: tool }) => {
            const go = tool && open(tool.kind, tool.at)
            const text = tool && OPEN[tool.kind]
            // The button beside it says how.
            const what = go
              ? title.replace(/[.,][^.,]* in BodySlide with "Build Morphs"$/, '')
              : title
            // Such as "KnightSet: 132", the clothes with how many can wear them.
            const clothes = lines.some((line) => /: \d+$/.test(line))
            const own = lines.map((line) =>
              line.replace(/^(.*): (\d+)$/, (_, of: string, n: string) => `${nameOf(of)} (${n})`),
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

type Bag = keyof NonNullable<LooksRules['without']>
const isEmpty = ({ presets, skins, paints, stay }: LooksRule) =>
  !stay && !presets.length && !skins.length && !paints.length
const without = (all: string[], name: string) => all.filter((one) => one !== name)

/** Those who get something come first. Whoever never changes stays in their place in the list. */
function inOrder(is?: Answer) {
  const all = is?.plan?.npcs ?? []
  const never = new Set(is?.people.never)
  const isFirst = all.map((one) => gets(one) || never.has(one.id))
  const lines = [...all.filter((_, i) => isFirst[i]), ...all.filter((_, i) => !isFirst[i])]
  return { lines, dressed: all.filter(gets).length }
}

/** Those for another body come last. */
function byFit(
  all: {
    name: string
    sexes?: Sex[]
    fits: boolean
    mod?: string
    now?: boolean
    size?: number
    plain?: boolean
  }[],
  whose = false,
): Tile[] {
  return [...all]
    .sort((a, b) => +b.fits - +a.fits)
    .map(({ name, sexes, fits, mod, now, size, plain }) => ({
      value: name,
      name,
      about:
        [
          ...(plain ? ['The body without a shape'] : []),
          ...(fits && !plain && size !== undefined ? [sized(size, 'now')] : []),
          ...(whose && sexes ? [`For ${sexes.map((sex) => SEXES[sex]).join(' and ')}`] : []),
          ...(now ? ['The one that people have now'] : []),
          ...(fits ? [] : ['Made for another body']),
          ...(mod && mod !== name ? [`From ${mod}`] : []),
        ].join('. ') || undefined,
      words: mod,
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

const shapeName = (name: string) =>
  Object.values(ANY).includes(name) ? `Any shape for ${name.slice(1)}` : name
/** "Slim. Any skin. A tattoo for one in four" */
function summary({ presets, skins, paints, chance, stay }: LooksRule) {
  if (stay) return 'They stay as they are'
  const names = (all: string[], what: string) =>
    all.includes(ALL) || Object.values(ANY).every((any) => all.includes(any))
      ? [`Any ${what}`]
      : all.length
        ? [list(all.map(shapeName))]
        : []
  const few = CHANCES.find(([n]) => n === chance)?.[1] ?? `${chance} of 100`
  return [
    ...names(presets, 'shape'),
    ...names(skins, 'skin'),
    ...(paints.length ? [`Tattoos for ${few.toLowerCase()}`] : []),
  ].join('. ')
}

type Gets = NonNullable<NonNullable<Mirror['is']>['plan']>['npcs'][number]
const gets = (one: Gets) => !!(one.shape || one.skin || one.paints.length)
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

function about(one: Gets) {
  // Several people in one line have several shapes, and a list of names says nothing.
  const shape = one.shape
    ?.replace(
      /^one of (.*) and (\d+) more$/,
      (_, names: string, more: string) => `one of ${names.split(', ').length + +more} shapes`,
    )
    .replace(/^one of (.*), (.*)$/, '$1 or $2')
  const others = [one.skin, ...one.paints].filter((thing) => thing != null)
  const things = [shape, list(others)].filter(Boolean)
  if (things.length) return plainer(things.join(' with '))
  const why = new Set([one.shape_by, one.skin_by].filter((by) => by !== NOBODY).map(plainer))
  return ['As in the game', ...(why.size ? [[...why].join('. ')] : [])].join(': ')
}
