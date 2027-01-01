import { useMemo, useRef, useState, type ReactNode } from 'react'
import type { TagNames } from '../people'
import type {
  Clothing as Answer,
  ClothingMod,
  ClothingPerson,
  ClothingRule,
  ClothingRules,
  FoundMod,
  Garment,
  General,
  Kind,
  Worn,
} from '../clothing'
import { Arrow, Icon } from '../icons'
import {
  Acts,
  Back,
  Bench,
  Choices,
  FEW,
  Find,
  Part,
  Select,
  Switch,
  Tiles,
  type Tile,
} from './Bench'
import { Row } from './Crowd'
import {
  alike,
  CREATURES,
  garments,
  isOver,
  madeForCreatures,
  nameOf,
  Pick,
  Picture,
  sorted,
  title,
  Sign,
  turnOf,
  usePictures,
  type Own,
  type Pictures,
} from './Garments'
import {
  branches,
  flat,
  iconOf,
  isBelow,
  isForBody,
  KindBar,
  kindName,
  KindTiles,
  shelves,
  Sliders,
  sorts,
  split,
  takes,
  type Side,
} from './Kinds'
import {
  apart,
  begin,
  Earlier,
  Everybody,
  Kept,
  LastGame,
  ONE,
  Other,
  OWN,
  ownOnes,
  parted as divided,
  People,
  put,
  rest,
  ruleOf,
  knownAs,
  Others,
  Partly,
  pressed,
  several,
  ShowMore,
  signOf,
  together,
  type Chosen,
  type Line,
  type Open,
  type Thing,
} from './Person'
import { RailLine } from './Rail'
import { Turned } from './Turned'
import { people, same, type Wardrobe } from './dress'
import { ByTag, calledAs, fits, howMany, placeOf, sizeOf } from './Tags'
import { count, isFound, list } from './words'

/** What else a group gets if the mods do not have this type. */
const NEXT: Record<Kind, Kind[]> = { strong: ['heavy', 'light'], heavy: ['light'] }
const NONE: ClothingRules = { rules: [], clothes: {} }
const ALL: General = { women: {}, men: {}, others: true }
const NEW = '*'
/** Why somebody keeps their clothes, as the program says it. */
const LACKING = 'no mod has new ones of this type'
/** Ready numbers for the sliders, the same for women and men. */
const STARTS: (Tile & { numbers: Record<Kind, number> })[] = [
  {
    value: 'game',
    name: 'Close to the game',
    about: 'New clothes like their old ones',
    numbers: {},
  },
  {
    ...{ value: 'variety', name: 'More variety', about: 'Some wear more on top of their clothes' },
    numbers: { hats: 15, cloaks: 15, jewelry: 15 },
  },
  {
    ...{ value: 'fine', name: 'Well dressed', about: 'Many wear fine clothes' },
    numbers: { fine: 30, jewelry: 30 },
  },
]
/** What there is to choose for a group, apart from the types. */
const GENERAL = '*general'
const AUTOMATIC = '*automatic'
const MATCH = ''
const PICK = '*pick'
const SPID = { name: 'SPID', page: 36869 }
/** What the window shows apart from the groups. */
const EVERYONE = ''
const PEOPLE = '\t'
const MODS = '*'
/** The clothes of all mods, by their types. */
const CLOTHES = MODS + 'clothes'
/** What stands beside the types if the program does not know one. */
const ODD = '*odd'
/** What the place of one mod starts with. No group has a name like that. */
const MOD = '*'
/** The group with both sides of the war. */
const ARMIES = 'Soldiers'
/** Clothes that stay away because they cover too little. */
const BARE = MODS + 'bare'
/** Who changes with the next save. */
const CHANGES = MODS + 'changes'
/** What the pieces of an outfit are for. */
const PLACES: Record<string, string> = {
  ...{ body: 'Body', head: 'Head', hands: 'Hands', feet: 'Feet', neck: 'Neck', back: 'Back' },
  ...{ ring: 'Ring', shield: 'Shield', weapon: 'Weapon', other: 'Other' },
}
const hasClothes = (mod: ClothingMod) => Object.keys(mod.clothes).length > 0
type Counts = Map<Kind, number>
type Somebody = ReturnType<typeof inOrder>[number]

/** The window of the tool: one button that gives everybody clothes of the mods, and its rules. */
export function Clothing({
  clothing: maker,
  name,
  off,
  percent,
  deploy,
  open,
  who,
  at: start,
  supply,
  browse,
  close,
  children,
}: {
  clothing: Wardrobe
  /** Of the profile. */
  name: string
  /** Why nothing can be saved now. */
  off?: string
  /** How far a deploy is, in percent. */
  percent?: number
  /** Puts the profile into the game first. It is there already without this. */
  deploy?: () => void
  /** Opens the window of another tool, maybe for one person. Nothing if that tool is not there. */
  open: Open
  /** Whose page is open first. */
  who?: Chosen
  /** `clothes:Iron Armor` opens all clothes with this search instead. */
  at?: string
  /** The button that brings a mod from Nexus Mods into the game. */
  supply: (page: number, name: string) => ReactNode
  /** Opens Browse, where whoever has no mod for this finds one. */
  browse: () => void
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  const { is, looking, error, saving, busy, rules: all, choose } = maker
  const { neverChange, tagPeople, person, followersToo, played } = maker
  const [first] = useState(() => (who && !who.tags ? together(all.rules, who) : undefined))
  const [, sought] = /^clothes:(.*)/.exec(start ?? '') ?? []
  const [at, setAt] = useState(
    first ? ONE + first.ids[0] : who ? PEOPLE : sought ? CLOTHES : EVERYONE,
  )
  const [query, setQuery] = useState('')
  const [wanted, setWanted] = useState(sought ?? '')
  /** Only people who are all of this are in the list. */
  const [tags, setTags] = useState(who?.tags ?? [])
  /** The type that is looked through. */
  const [kind, setKind] = useState('')
  /** The group whose clothes are chosen one by one, as long as none is. */
  const [picking, setPicking] = useState('')
  /** The pictures to pick from come below the edge, where nobody would look for them. */
  const seek = useRef(false)
  /** The group whose type was pressed. It can be the same as Automatic, and has subtypes to show. */
  const [typed, setTyped] = useState('')
  /** The towns are open. */
  const [isFar, setFar] = useState(false)
  const pictures = usePictures(maker.pictures, saving || busy, maker.model)
  const note = (
    <>
      {children}
      <Turned pictures={pictures} />
    </>
  )
  const works = percent ?? (is ? saving || looking : !error && !deploy)
  const frame = { title: 'NPC clothing', works, close, note }
  const idle = !all.rules.length && !all.general && !is?.saved
  // Nothing else gets better without the list.
  const none = error.startsWith('Atrium cannot read your choices.') ? NONE : all
  const acts = { maker, none, idle, off, deploy }
  const { rules, clothes } = all
  const [past] = useState(() => {
    /** What was turned off in this window. Turned on again, it is as it was. */
    const past = maker.memory({
      all: [] as ClothingRule[],
      general: undefined as General | undefined,
      rules: {} as Record<string, ClothingRule>,
      kinds: {} as Record<string, Kind | undefined>,
      /** What a group had before its clothes were chosen one by one, and the other way round. */
      plain: {} as Record<string, ClothingRule | undefined>,
      outfits: {} as Record<string, string[] | undefined>,
      /** What people wear all the same, although it covers too little. */
      worn: {} as Record<string, boolean>,
      /** All that the program said this of. What somebody wears is not in its list any more. */
      bare: {} as Record<string, boolean>,
      /** The choices for single people that were turned off with all others. */
      single: [] as ClothingRule[],
      /** Those whose page was open. */
      people: {} as Record<string, Chosen>,
      /** What the people of a page have in common, by its name. */
      tags: {} as Record<string, string[]>,
    })
    if (first) past.people[ONE + first.ids[0]] = first
    return past
  })
  const everybody = useMemo(() => (is ? inOrder(is) : []), [is])
  /** Those with a group, by their records. */
  const grouped = useMemo(
    () => new Map(everybody.flatMap(({ id, group }) => (group ? [[id, group] as const] : []))),
    [everybody],
  )
  const everyName = useMemo(() => new Set(everybody.map(({ name }) => name)), [everybody])
  const { covered } = all
  /** What covers too little, by its ID. */
  const bare = useMemo(
    () => new Map((covered && is?.plan?.bare?.map((one) => [one.id, one])) || []),
    [is, covered],
  )
  for (const id of bare.keys()) past.bare[id] = true
  /** Nobody gets it for that, as long as the user does not say what it is. */
  const stays = (id: string) => bare.has(id) && !clothes[id]
  const closets = useMemo(
    () =>
      new Map(
        is?.mods.map((mod) => {
          const all = sorted(is.types, mod, clothes)
          const given = all.filter(({ id }) => !stays(id))
          return [mod.name, { all, counts: countsOf(is, given), things: thingsOf(all, past.kinds) }]
        }),
      ),
    [is, clothes, bare],
  )
  /** What All clothes can find. */
  const shown = useMemo(
    () => new Set([...closets.values()].flatMap(({ things }) => things.map(({ name }) => name))),
    [closets],
  )
  /** What each piece is without what the user says about it alone. */
  const usually = useMemo(() => {
    const all = (covered && is?.mods) || []
    const own = all.flatMap((mod) => {
      const whole = clothes[mod.name]
      return sorted(is!.types, mod, whole === undefined ? {} : { [mod.name]: whole })
    })
    return new Map(own.map((one) => [one.id, one]))
  }, [is, clothes, covered])
  /** Who gets a thing, by its ID, and who gets something of a mod, by its name. */
  const wearers = useMemo(() => {
    const all = new Map<string, ClothingPerson[]>()
    for (const who of is?.plan?.npcs ?? [])
      for (const { id, pieces = [] } of [who.gets, ...(who.or ?? [])])
        for (const one of [id, ...pieces].flatMap((id) => [id, id.split('~')[1]!])) {
          const own = all.get(one)
          if (own) own.push(who)
          else all.set(one, [who])
        }
    return all
  }, [is])
  const known = useMemo(() => [...closets.values()].map(({ all }) => all), [closets])
  /** Nobody gets it but those that it is chosen for. */
  const bared = (id: string) => !!covered && !!past.bare[id] && !clothes[id]
  /** All that somebody can wear: what is for the body, and what goes with it. */
  const [single, items] = useMemo(() => {
    const all = garments(known)
    return [all.filter((one) => !isOver(one)), all.filter(isOver)]
  }, [known])
  const places = useMemo(
    () => new Map(known.flatMap((all) => all.map((one) => [one.id, one.place] as const))),
    [known],
  )
  /** "2 outfits, 1 item" */
  const picked = (outfits: string[]) => {
    const { under, over } = parted(outfits)
    return [
      ...(under.length ? [count(under.length, 'outfit')] : []),
      ...(over.length ? [count(over.length, 'item')] : []),
    ].join(', ')
  }
  /** The clothes that were chosen, and what goes with them. */
  const parted = (outfits: string[] = []) => {
    const isWith = (id: string) => isOver({ id, name: '', place: places.get(id) })
    return { under: outfits.filter((id) => !isWith(id)), over: outfits.filter(isWith) }
  }
  if (deploy || !is)
    return (
      <Bench
        {...frame}
        state={
          deploy
            ? (off ?? `Deploy ${name} to dress its people here.`)
            : error || 'Looking at the clothes'
        }
        buttons={<Acts {...acts} />}
      />
    )

  const { plan, everyone, distributor, needed, types } = is
  const mods = is.mods.filter(
    (mod) => !mod.game && (hasClothes(mod) || Object.keys(mod.unsorted).length > 0),
  )
  const unreadable = is.mods.filter((mod) => mod.unreadable)
  /** The clothes of single people. All other rules are about groups. */
  const personal = rules.filter(({ who }) => who.npcs)
  const shared = rules.filter(({ who }) => !who.npcs)
  // The new ones come first, and those without anything to give last.
  const order = (mod: ClothingMod) => (hasClothes(mod) ? +!!mod.worn : 2)
  mods.sort((a, b) => order(a) - order(b) || title(a).localeCompare(title(b)))
  // What the user says about a mod counts too.
  const countsIn = (some: ClothingMod[]) => {
    const all: Counts = new Map()
    for (const mod of some)
      for (const [kind, n] of closets.get(mod.name)!.counts) all.set(kind, (all.get(kind) ?? 0) + n)
    return all
  }
  const gives = (mod: ClothingMod) => closets.get(mod.name)!.counts.size > 0
  const isNew = ({ name, worn, not_for_adults }: ClothingMod) =>
    !not_for_adults && (!worn || !!all.also?.includes(name))
  const fresh = mods.filter((mod) => isNew(mod) && gives(mod))
  const unworn = fresh.filter((mod) => !mod.worn).length
  const used = mods.filter(({ name }) => clothes[name] !== null)
  /** Mods that dress some people by themselves. All others can have their clothes too, but not what
   * belongs to one person, such as a follower. */
  const partly = used.filter(
    (mod) =>
      mod.worn > 0 &&
      !mod.not_for_adults &&
      gives(mod) &&
      closets.get(mod.name)!.all.some((one) => one.kind && !everyName.has(one.for ?? '')),
  )
  const closed = partly.filter((mod) => !isNew(mod))
  const setAlso = (some: ClothingMod[], on: boolean) => {
    const names = some.map(({ name }) => name)
    const others = (all.also ?? []).filter((name) => !names.includes(name))
    // In one order, or the same choice would count as a change.
    const also = on ? [...others, ...names].sort() : others
    choose({ ...all, also: also.length ? also : undefined })
  }
  const { towns = [], idle: lost = [] } = is
  const fixed = [...is.groups, ...towns.map(({ npcs, rule }) => ({ name: rule.name, npcs }))]
  const tagNames = Object.values(types.tags ?? {}).flat()
  /** Names that no rule for single people can have. */
  const taken = [
    ...[...fixed, ...shared].map(({ name }) => name),
    ...tagNames.map(([, name]) => name),
  ]
  /** All cooks can have a page too, or all with several tags. Guards have one already, as a group. */
  const tagsOf = (name: string) => {
    const own = shared.find((rule) => rule.name === name)?.who
    if (own ? !own.tags : fixed.some((one) => one.name === name)) return
    const id = tagNames.find((one) => one[1] === name)?.[0]
    return own?.tags ?? (id ? (past.tags[name] ??= [id]) : past.tags[name])
  }
  const size = (group: string) => {
    const tags = tagsOf(group)
    return tags
      ? sizeOf(everybody.filter((one) => fits(one, tags, types.tags)))
      : (fixed.find(({ name }) => name === group)?.npcs ?? 0)
  }
  // Skyrim does not have all groups if it is another version.
  const usual = everyone.filter(({ name }) => size(name) > 0)
  const isOwn = (rule?: ClothingRule) => {
    const usual = everyone.find(({ name }) => name === rule?.name)
    return !!rule && (!same(rule.kinds, usual?.kinds) || !same(rule.mods, usual?.mods))
  }
  const isUsual = ({ name }: { name: string }) => usual.some((one) => one.name === name)
  /** Lists of before have a rule for each group instead of this. It says the same. */
  const silent = usual.filter(({ name }) => !shared.some((rule) => rule.name === name))
  const isBefore = shared.filter((rule) => !isOwn(rule)).length > silent.length
  const general: General | undefined =
    all.general ?? (isBefore ? { ...ALL, keeps: silent.map(({ name }) => name) } : undefined)
  const keeps = all.general?.keeps ?? []
  const isTown = ({ name }: { name: string }) => towns.some(({ rule }) => rule.name === name)
  // What somebody does says more than where they live, and that more than that they live somewhere.
  // Somebody alone comes before all, and then those with tags.
  const place = (rule: { name: string; who?: ClothingRule['who'] }) =>
    rule.who?.npcs
      ? -99
      : rule.who?.tags
        ? placeOf(rule.who.tags, types.tags)
        : isTown(rule)
          ? everyone.length - 1.5
          : everyone.findIndex(({ name }) => name === rule.name)
  const groups = [...usual, ...shared.filter((rule) => !isUsual(rule) && !isTown(rule))]
  const guest = past.people[at]
  const theirs = guest && ruleOf(personal, guest.ids)
  const one: ClothingRule | undefined = guest && {
    ...{ name: guest.name, mods: [], kinds: [] },
    ...theirs,
    who: { npcs: guest.ids },
  }
  const those = one ? everybody.filter(({ id }) => one.who.npcs!.includes(id)) : []
  const mod = mods.find(({ name }) => MOD + name === at)
  // One that is gone stays there as long as it is open, so that turning it off can be taken back.
  const isPage = at === EVERYONE || at === PEOPLE || at.startsWith(MOD)
  const town = towns.find(({ rule }) => rule.name === at)?.rule
  if (!isPage && !one && !town && !groups.some(({ name }) => name === at))
    groups.push(
      past.rules[at] ?? {
        ...{ name: at, mods: [NEW], kinds: [] },
        who: tagsOf(at) ? { tags: tagsOf(at) } : { groups: [at] },
      },
    )
  const rule = shared.find((one) => one.name === at)
  const group = town ?? groups.find((one) => one.name === at)

  const dressed = everybody.filter((one) => 'gets' in one).length
  const others = new Set(plan?.npcs.flatMap(({ id, more }) => (more ? [id] : [])))
  const was = plan?.changes
  const changed = was
    ? everybody.filter((one) => [one.id, ...one.other_records].some((id) => id in was))
    : undefined
  // Without it, people can still get their own clothes back.
  const missing = !distributor && (dressed > 0 || !needed)
  const state = saving
    ? 'Making a mod of it'
    : busy
      ? 'Putting it into the game'
      : looking
        ? 'Looking at who gets what'
        : missing
          ? 'Spell Perk Item Distributor (SPID) is missing. It dresses people in the game.'
          : rules.length || general
            ? dressed
              ? stands()
              : 'Nobody gets new clothes with this list.'
            : needed
              ? 'Everybody gets their own clothes back once you save.'
              : !mods.length
                ? 'No mod in this profile has clothes. Install one first.'
                : unworn
                  ? `${count(unworn, 'mod')} ${unworn === 1 ? 'has' : 'have'} clothes that nobody wears yet.`
                  : partly.length
                    ? 'Some people wear clothes of your mods already. All others can too.'
                    : 'No mod has clothes that nobody wears yet. Install one first.'
  /** How many people get something, and for how many of them that is new. */
  function stands() {
    const all = `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} new clothes`
    if (!needed) return all + ', and it is saved.'
    if (!changed) return all + ' once you save.'
    if (!changed.length) return all + '. Nobody changes once you save.'
    const some = `${people(changed.length)} ${changed.length === 1 ? 'changes' : 'change'}`
    return (
      <>
        {all}.{' '}
        <button className="at-link t-body" onClick={() => go(CHANGES)}>
          {some}
        </button>{' '}
        once you save.
      </>
    )
  }
  const setRules = (rules: ClothingRules['rules'], general = all.general, also = all.also) =>
    choose({ ...all, rules: apart(rules, is.groups), general, also })
  // The first rule counts, so special people come before the townspeople.
  const add = (rule: ClothingRule) =>
    [...rules.filter(({ name }) => name !== rule.name), rule].sort((a, b) => place(a) - place(b))
  /** Whether General leaves a group as it is. */
  const keep = (name: string, on: boolean): General | undefined => {
    // A town can only keep its clothes with this, because the rules for work are about it too.
    if (!all.general && !(on && isTown({ name }))) return
    const others = keeps.filter((one) => one !== name)
    const now = on ? [...others, name] : others
    return { ...(all.general ?? { ...ALL, others: false }), keeps: now.length ? now : undefined }
  }
  const turn = (group: ClothingRule, on: boolean) => {
    const { name } = group
    const { rules: old } = past
    const rule = rules.find((one) => one.name === name)
    if (!on) {
      if (rule) old[name] = rule
      return setRules(
        rules.filter((one) => one !== rule),
        keep(name, true),
      )
    }
    const before = old[name] ?? (all.general ? undefined : group)
    setRules(before ? add(before) : rules, keep(name, false))
  }
  /** What a group gets does not come from General any more, or again. */
  const decide = (group: ClothingRule, now?: ClothingRule) =>
    setRules(
      now ? add(now) : rules.filter(({ name }) => name !== group.name),
      keep(group.name, false),
    )
  /** The rules that say what General says now are not there any more then. */
  const setGeneral = (now: Partial<General>) =>
    setRules([...personal, ...shared.filter(isOwn)], {
      ...(general ?? { ...ALL, others: false }),
      ...now,
    })
  const change = (now: Partial<ClothingRule>) =>
    setRules(rules.map((one) => (one === rule ? { ...one, ...now } : one)))
  /** Single people get their own choice again too, if they have no other one by now. */
  const back = () => {
    const all = rest(past.single, personal).reduce(
      (all, one) => put(all, one, true, taken),
      personal,
    )
    past.single = []
    return all
  }
  /** Everybody gets something, and the groups with a choice of their own keep it. */
  const dress = () => {
    const own = shared.filter(isOwn)
    const old = Object.values(past.rules).filter(isOwn)
    const more = old.filter(({ name }) => !own.some((one) => one.name === name))
    const all = [...own, ...more].sort((a, b) => place(a) - place(b))
    const everybody = { ...ALL, ...general, others: true, keeps: undefined }
    setRules(
      [...back(), ...all],
      everybody,
      unworn || !partly.length ? undefined : partly.map(({ name }) => name).sort(),
    )
  }
  const turnAll = (on: boolean) => {
    if (on)
      return past.general || past.all.length
        ? setRules([...back(), ...past.all], past.general)
        : dress()
    past.all = shared
    past.general = all.general
    for (const rule of shared) past.rules[rule.name] = rule
    choose({ ...all, rules: apart(personal, is.groups), general: undefined })
  }
  /** Exactly these clothes for the people of a rule, or what others get without any. */
  const give = (rule: ClothingRule, outfits: string[]) => {
    // What was turned off before does not come back any more.
    past.single = rest(past.single, [rule])
    setRules(put(rules, { ...rule, outfits }, outfits.length > 0, taken))
  }
  /** Now this rule is about these people. */
  const share = (rule: ClothingRule, name: string, ids: string[]) => {
    const others = rules.filter((one) => one !== rule)
    setRules(put(others, { ...rule, name, who: { npcs: ids } }, true, taken))
  }
  const waiting = plan?.gone ?? []
  /** What the program says about this rule alone. It stays there while the program looks again, or
   * the whole page would jump up and down with each choice. So do the other notes of it. */
  const troubles = (rule: ClothingRule) => {
    const start = `Rule "${rule.name}": `
    const own = [
      ...waiting.filter(({ rules }) => rules.includes(rule.name)).map((one) => waitsFor(one)),
      ...(plan?.problems ?? [])
        .filter((text) => text.startsWith(start))
        .map((text) => text.slice(start.length)),
    ]
    return (
      own.length > 0 && (
        <Part title="Good to know">
          <ul className="at-facts">
            {own.map((text) => (
              <li key={text} className="t-body">
                {text}
              </li>
            ))}
          </ul>
        </Part>
      )
    )
  }

  const thing = ({ id, name, pieces }: Worn, more: Worn[] = []): Thing => {
    const own = [id, ...more.map(({ id }) => id)].flatMap((id) => plan?.looks?.[id] ?? [])
    const all = pieces ? name.split(', ') : [name]
    const by = Object.entries(PLACES).flatMap(([place, text]) => {
      const some = own.filter((one) => one.place === place).map(({ name }) => nameOf(name))
      return some.length ? [`${text}: ${[...new Set(some)].join(', ')}`] : []
    })
    return {
      name: list(all.map(nameOf)),
      of: pieces?.join('|') ?? id,
      parts: own.length > 1 || (own.length === 1 && own[0]!.name !== name) ? by : undefined,
    }
  }
  const alone = new Set(personal.map(({ name }) => name))
  /** Somebody can have several records, and not each of them is in a group. */
  const groupOf = (one: Somebody) =>
    one.group ?? one.other_records.map((id) => grouped.get(id)).find(Boolean)
  /** Those with a choice of their own come first. */
  const membersOf = (group: string) => {
    const tags = tagsOf(group)
    const isMember = (one: Somebody) =>
      tags
        ? fits(one, tags, types.tags)
        : [one.group, one.town, !one.group && one.rule].includes(group)
    return everybody.filter(isMember).sort((a, b) => +alone.has(b.rule) - +alone.has(a.rule))
  }
  const lines = (all: Somebody[], group: boolean) =>
    all.map((one): Line => {
      const isOwn = alone.has(one.rule)
      // A rule that is gone since then was one of their own.
      const of = groupOf(one) ?? (shared.some(({ name }) => name === one.rule) && one.rule)
      const name = one.name + (group && of ? ` (${of})` : '')
      if ('why' in one) return [one, name, 'Keeps their clothes: ' + one.why]
      if (!('gets' in one))
        return [one, name, 'Their own clothes' + (one.wears ? `: ${nameOf(one.wears)}` : '')]
      // Only a hat, for example.
      if (one.what === 'piece') {
        const all = [one.gets, ...one.also].map(({ name }) => nameOf(name))
        return [one, name, `Their own clothes with ${list(all)}`, [thing(one.gets, one.also)]]
      }
      const things = [one.gets, ...(one.or ?? [])].map((gets) => thing(gets, one.also))
      const keeps = one.keeps?.length ? `. Keeps ${list(one.keeps.map(({ name }) => name))}` : ''
      const more = one.also.length ? ` with ${list(one.also.map(({ name }) => nameOf(name)))}` : ''
      return [one, name, (isOwn ? OWN : '') + things[0]!.name + more + keeps, things]
    })
  const craft = { is, saving, neverChange, tagPeople, person }
  const meet = (who: Chosen) => {
    const to = ONE + who.ids[0]
    past.people[to] = { ...past.people[to], ...who }
    go(to)
  }
  const persons = {
    craft,
    names: types.tags,
    pictures,
    give: { name: 'Choose clothes', go: (who: Chosen) => meet(together(personal, who)) },
    other: {
      is: (id: string) => others.has(id),
      go: (ids: string[]) => {
        const turns = { ...all.turns }
        for (const id of ids) turns[id] = (turns[id] ?? 0) + 1
        choose({ ...all, turns })
      },
    },
    show: {
      is: (name: string) => shown.has(name),
      go: (name: string) => {
        go(CLOTHES)
        setWanted(name)
      },
    },
  }
  const few = (group?: string) => (
    <Few
      {...{ everybody, group, thing, pictures }}
      tags={group ? tagsOf(group) : undefined}
      names={types.tags}
      go={(name) => {
        const all = everybody.filter((one) => one.name === name)
        const ids = all.flatMap(({ id, other_records }) => [id, ...other_records])
        meet(together(personal, knownAs({ name, ids }, all)))
      }}
    />
  )
  /** Those that the game makes from others who are in the list. */
  const asPicked = (group: string) => plan?.as_picked?.[group] ?? 0
  /** "285 of 316 get new clothes" */
  const getting = (group: string) => {
    const n = membersOf(group).filter((one) => 'gets' in one).length + asPicked(group)
    return (
      <span className="t-small muted">
        {looking || !plan ? '' : `${n.toLocaleString('en-US')} of ${people(size(group))}`}
      </span>
    )
  }
  /** How many people get one of these. */
  const wearing = (all: Own[]) =>
    looking ? 0 : sizeOf(all.flatMap(({ id }) => wearers.get(id) ?? []))
  const search = wanted.trim().toLowerCase()
  const isNamed = ({ name, from, kind, for: whose }: Own) =>
    isFound([name, from, whose, kind && kindName(types, kind)].join(' '), search)
  const isTitled = (mod: ClothingMod) => isFound(title(mod), search)
  const listed = mods.filter((mod) => isTitled(mod) || closets.get(mod.name)!.all.some(isNamed))
  const go = (to: string) => {
    setQuery('')
    setWanted('')
    setKind('')
    setAt(to)
  }

  const choice = { types, known, pictures, disabled: saving }
  /** First what is made for those in these groups, or for somebody with this name, then what is of
   * their usual type, and last what is made for others. */
  const suits = (some: (string | null | undefined)[], name = '') => {
    const theirs = is.groups.filter((one) => some.includes(one.name))
    const own = theirs.flatMap((one) => one.own ?? [])
    const kinds = usual.flatMap((one) => (some.includes(one.name) ? one.kinds : []))
    kinds.push(...theirs.flatMap((one) => one.wears ?? []))
    return (one: Own) =>
      one.for || one.creature
        ? own.includes(one.for!) || one.for === name
          ? 0
          : 3
        : kinds.some((kind) => one.kind && isBelow(kind, one.kind))
          ? 1
          : 2
  }
  /** Hats, gloves and so on, which go with the clothes that somebody chose. */
  const extras = (
    name: string,
    chosen: string[],
    many: boolean,
    woman: boolean | null | undefined,
    rank: (one: Own) => number,
    press: (ids: string[]) => void,
    partly = false,
  ) =>
    (items.length > 0 || chosen.length > 0) && (
      <Pick
        {...choice}
        title="Hats, gloves, shoes and more"
        about={
          many
            ? 'They go with the clothes. Of several for one place, each person always gets the same one.'
            : 'They go with the clothes. One for each place.'
        }
        find="Find an item or a mod"
        label={`More for ${name}`}
        all={items}
        chosen={chosen}
        first={{ value: '', name: 'None', picture: <Picture pictures={pictures} /> }}
        bare={() => false}
        rank={rank}
        woman={woman}
        many
        press={(id) => {
          if (!id) return press([])
          if (many || chosen.includes(id)) return press(pressed(chosen, id, partly))
          press([...chosen.filter((one) => places.get(one) !== places.get(id)), id])
        }}
      />
    )
  /** The clothes for one person, or for all with one name. */
  function own(rule: ClothingRule) {
    const now = those
    const { woman, size = 1 } = knownAs(guest!, now)
    const outfits = rule.outfits ?? []
    const { under, over } = parted(outfits)
    const many = size > 1
    const partly = !!theirs && guest!.ids.some((id) => !theirs.who.npcs!.includes(id))
    const rank = suits(now.map(groupOf), rule.name)
    const gets = outfits.length ? [] : lines(now, false).flatMap(([, , , things = []]) => things)
    const [usual, ...others] = new Map(gets.map((one) => [one.name, one])).values()
    if (plan && !looking && !now.length && !outfits.length)
      return <p className="t-body muted">Nobody with this name can get clothes in this profile.</p>
    return (
      <>
        {!looking && (
          <Kept all={now} why={(one) => ('why' in one ? one.why : undefined)}>
            {(whys) =>
              !is!.people.followers &&
              whys.some((why) => why.startsWith('can follow')) && (
                <button
                  className="at-btn t-small"
                  disabled={saving}
                  onClick={() => followersToo(true)}
                >
                  Dress followers too
                </button>
              )
            }
          </Kept>
        )}
        {!looking && outfits.length > 0 && <Partly rule={theirs} all={now} />}
        {theirs && outfits.length > 0 && (
          <Others
            rule={theirs}
            all={everybody}
            disabled={saving}
            set={({ name, ids }) => {
              share(theirs, name, ids)
              meet({ name, ids })
            }}
          />
        )}
        {!looking && plan && outfits.length > 0 && !now.length && (
          <Part
            title="Nothing changes yet"
            about="Nobody with this name can get clothes in this profile."
          />
        )}
        {troubles(rule)}
        <Pick
          {...choice}
          label={`Clothes for ${rule.name}`}
          kinds
          all={single}
          chosen={under}
          first={{
            value: AUTOMATIC,
            name: over.length ? 'Their own clothes' : 'Automatic',
            about: over.length
              ? 'From the game'
              : 'What their group gets' + (usual && !others.length ? `: ${usual.name}` : ''),
            picture: <Picture of={usual?.of} woman={woman} pictures={pictures} />,
          }}
          bare={bared}
          rank={rank}
          woman={woman}
          many={many}
          press={(id) =>
            give(rule, [
              ...(id === AUTOMATIC ? [] : !many ? [id] : pressed(under, id, partly)),
              ...over,
            ])
          }
        />
        {extras(
          rule.name,
          over,
          many,
          woman,
          rank,
          (ids) => give(rule, [...under, ...ids]),
          partly,
        )}
      </>
    )
  }

  /** What the user says about each of these. */
  const say = (those: Garment[], to: (id: string) => Kind | null | undefined) => {
    const next = { ...clothes }
    for (const { id } of those) {
      const kind = to(id)
      if (kind === undefined) delete next[id]
      else next[id] = kind
    }
    choose({ ...all, clothes: next })
  }
  /** What stays away because it covers too little, and what of it people wear all the same. */
  // Nobody else says of a piece what it is anyway.
  const worn = [...usually.values()].filter(
    ({ id, kind }) => clothes[id] && !bare.has(id) && (past.worn[id] || clothes[id] === kind),
  )
  const plugin = ({ id }: Garment) => id.slice(id.indexOf('~') + 1)
  const skimpy: Garment[] = covered ? [...bare.values(), ...worn] : []
  // Two mods can have a dress with the same name.
  const revealing = [...new Set(skimpy.map(plugin))]
    .flatMap((mod) => alike(skimpy.filter((one) => plugin(one) === mod)))
    .sort((a, b) => a.name.localeCompare(b.name))
  const away = revealing.filter(({ all }) => all.some(({ id }) => stays(id))).length
  /** People can wear them all the same, or not any more. */
  const bring = (those: Garment[]) => {
    const back = those.some(({ id }) => stays(id))
    for (const { id } of those) past.worn[id] = back
    say(those, (id) => (back ? (usually.get(id)?.kind ?? 'simple') : undefined))
  }

  /** The clothes of these mods by their types, to leave some out or to say what they are. */
  function closet(some: ClothingMod[], mod?: ClothingMod) {
    if (mod && clothes[mod.name] === null)
      return <p className="t-body muted">Nobody gets clothes of this mod.</p>
    const { kinds: old } = past
    const all = some.flatMap((one) => closets.get(one.name)!.things.filter(isNamed))
    // Gloves and shoes do not stand between the armor, so that it is easy to compare.
    all.sort((a, b) => +isOver(a) - +isOver(b))
    const beasts = all.filter(({ creature }) => creature)
    const odd = all.filter(({ kind, creature }) => !kind && !creature)
    const isThere = (at: Kind) =>
      at === ODD
        ? odd.length > 0
        : at === CREATURES
          ? beasts.length > 0
          : all.some(({ kind }) => !!kind && isBelow(at, kind))
    // A search or another type can leave nothing here. It then shows what is around it.
    let at = kind
    while (at && !isThere(at)) at = at.split('/').slice(0, -1).join('/')
    const parts = shelves(types, at, all).map(({ name, ...one }, _, all) => ({
      ...one,
      name: one.kind === at && all.length > 1 ? `${name}, without a subtype` : name,
    }))
    const type = ({ name, kind, left, all }: Shown, first: [string, string][]) => (
      <Sorts
        label={`Type of ${name}`}
        value={left ? '' : (kind ?? '')}
        {...{ types, kind, first }}
        disabled={saving}
        set={(kind) => say(all, () => kind || undefined)}
      />
    )
    /** The type of all that are together here. What nobody wears stays away. */
    const together = (kind: Kind, name: string, some: Shown[]) => {
      const those = some.flatMap(({ all }) => all.filter(({ id, left }) => !left && !stays(id)))
      return (
        (at || search) &&
        those.length > 1 && (
          <Sorts
            label={`Type of all: ${name}`}
            value=""
            {...{ types, kind }}
            first={[
              ['', 'Change all'],
              [AUTOMATIC, 'Automatic'],
            ]}
            disabled={saving}
            set={(kind) => say(those, () => (kind === AUTOMATIC ? undefined : kind))}
          />
        )
      )
    }
    const tile = (one: Shown): Tile => {
      const { id, name, kind, left, place, for: whose, from, all } = one
      const n = wearing(all)
      const about = left
        ? ['Nobody wears it']
        : stays(id)
          ? ['Too revealing']
          : [whose ? `Made for ${whose}` : forWhom(kind), n && `For ${people(n)}`]
      return {
        value: id,
        name,
        about: [...about, !mod && from].filter(Boolean).join('. ') || undefined,
        picture: <Picture of={id} icon={iconOf(kind, place)} pictures={pictures} />,
        turn: turnOf(pictures, { of: id, name }),
        more: type(one, clothes[id] ? [['', 'Automatic']] : []),
      }
    }
    const extra: Tile[] = [
      ...(odd.length
        ? [
            {
              value: ODD,
              name: 'Without a type',
              about: odd.length.toLocaleString('en-US'),
              picture: <Icon name="clothing" />,
            },
          ]
        : []),
      ...(beasts.length ? [madeForCreatures(beasts.length)] : []),
    ]
    return (
      <>
        {mod && (
          <Part
            title="One type for the whole mod"
            about="Automatic sorts each one by its name. Choose a type only if all of them are the same."
            aside={
              <Select
                label={`Type of ${title(mod)}`}
                value={clothes[mod.name] ?? ''}
                all={[
                  ['', 'Automatic'],
                  ...sorts(
                    types,
                    clothes[mod.name] ?? '',
                    types.mains.filter(({ id }) => isForBody(types, id)),
                  ),
                ]}
                disabled={saving}
                set={(kind) => setMod(mod, kind || undefined)}
              />
            }
          />
        )}
        <Part
          title="Clothing types"
          about="Press a type to see only that one. Below, press what nobody should wear, or choose another type for it."
        >
          <KindBar
            label="Types to see"
            {...{ types, all }}
            more={extra}
            chosen={at}
            set={setKind}
          />
        </Part>
        {!all.length && (
          <p className="t-body muted" role="status">
            {search ? 'Nothing has this name.' : 'There are no clothes here.'}
          </p>
        )}
        {parts.map(({ kind, name, all }) => (
          <Choices
            key={`${at} ${kind}`}
            title={name}
            about={forWhom(kind)}
            icon={iconOf(kind)}
            tools={
              <>
                <span className="t-small muted">{all.length.toLocaleString('en-US')}</span>
                {together(kind, name, all)}
              </>
            }
            label={mod ? `${name} of ${title(mod)}` : name}
            // Two lines of each, so that all types are near.
            few={parts.length > 1 ? 10 : FEW}
            many
            large
            all={all.map(tile)}
            seen={(id) => clothes[id] !== undefined}
            chosen={(id) => clothes[id] !== null && !stays(id)}
            disabled={saving}
            press={(id) => {
              const those = all.find((one) => one.id === id)!.all
              if (stays(id)) return bring(those)
              if (clothes[id] === null) return say(those, (id) => old[id])
              for (const { id } of those) old[id] = clothes[id] ?? undefined
              say(those, () => null)
            }}
          />
        ))}
        {(!at || at === ODD) &&
          [...new Set(odd.map(({ why }) => why))].map((why) => (
            <Part
              key={why}
              title="Without a type"
              icon="clothing"
              about={`Nobody gets these automatically: ${why}.`}
            >
              <Long all={odd.filter((one) => one.why === why)}>
                {(one) => (
                  <li key={one.id}>
                    <Picture
                      of={one.id}
                      name={one.name}
                      icon={iconOf('', one.place)}
                      pictures={pictures}
                    />
                    <span className="t-strong name">{one.name}</span>
                    {!mod && <span className="t-small muted">{one.from}</span>}
                    {type(one, [['', 'No type']])}
                  </li>
                )}
              </Long>
            </Part>
          ))}
        {(!at || at === CREATURES) && beasts.length > 0 && (
          <Part
            title="Made for creatures"
            icon="wolf"
            about="Nobody gets these automatically, because they can look broken on people."
          >
            <Long all={beasts}>
              {({ id, name, from }) => (
                <li key={id}>
                  <Picture of={id} name={name} icon="wolf" pictures={pictures} />
                  <span className="t-strong name">{name}</span>
                  {!mod && <span className="t-small muted">{from}</span>}
                </li>
              )}
            </Long>
          </Part>
        )}
        {mod && mod.left_out > 0 && (
          <p className="t-small muted">
            {count(mod.left_out, 'thing')} of this mod {mod.left_out === 1 ? 'is' : 'are'} not here,
            because {mod.left_out === 1 ? 'it is' : 'they are'} not clothes. That can be a body,
            hair or something that the mod needs for its work.
          </p>
        )}
      </>
    )
  }

  /** What a group wears. Without a rule of its own, General says it. */
  function choices(group: ClothingRule, rule?: ClothingRule) {
    const { name } = group
    const usual = everyone.find((one) => one.name === name)
    const now = rule ?? { ...(usual ?? group), kinds: [], mods: [NEW] }
    const outfits = rule?.outfits ?? []
    const { under, over } = parted(outfits)
    const picks = outfits.length > 0 || picking === name
    const old = past
    const plain = () => {
      const { outfits: _, ...own } = now
      const { mods, kinds } = outfits.length
        ? (old.plain[name] ?? usual ?? { mods: [NEW], kinds: [] })
        : now
      return { ...own, mods, kinds }
    }
    const pick = (ids: string[]) => {
      if (!outfits.length) old.plain[name] = rule
      setPicking(name)
      if (ids.length) decide(group, { ...now, mods: [], kinds: [], outfits: ids })
      else if (outfits.length && !old.plain[name] && (all.general || isTown(group))) decide(group)
      else decide(group, plain())
    }
    const auto = typed !== name && !!usual?.kinds.length && same(now.kinds, usual.kinds)
    const from = outfits.length || now.mods.includes(NEW) ? [...fresh] : []
    from.push(...mods.filter((mod) => now.mods.includes(mod.name) && !from.includes(mod)))
    const tree = branches(types, countsIn(from))
    /** One picture says more than the name of a type or a mod. */
    const like = (kinds: Kind[], mods: ClothingMod[]) => {
      const names = new Set(mods.map(({ name }) => name))
      const own = single.filter((one) => names.has(one.mod) && one.kind && !stays(one.id))
      const of = (kind: Kind) => own.find((one) => takes(types, kind, one.kind!))
      const one = kinds.length ? kinds.map(of).find(Boolean) : own[0]
      return <Picture of={one?.id} icon={iconOf(kinds[0])} pictures={pictures} />
    }
    const first: Tile[] = [
      {
        value: MATCH,
        name: 'Match what they wear now',
        about: 'Armor stays armor, robes stay robes',
        picture: <Picture pictures={pictures} />,
      },
      {
        value: PICK,
        name: 'Specific outfits',
        about: picked(outfits) || 'Choose them by picture',
        picture: <Picture of={outfits[0]} icon="hand" pictures={pictures} />,
        off: single.length ? undefined : 'No mod has clothes',
      },
    ]
    if (usual?.kinds.length && (!all.general || auto))
      first.unshift({
        value: AUTOMATIC,
        name: 'Automatic',
        about: wear(usual.kinds),
        picture: like(usual.kinds, from),
      })
    const isPart = isTown(group) || !!tagsOf(name)
    if (all.general || isPart)
      first.unshift({
        value: GENERAL,
        name: isPart ? 'As everywhere' : 'As in General',
        about: isTown(group)
          ? 'As in General, and by their work'
          : isPart
            ? 'As the groups that they are in'
            : 'As in General',
        picture: <Sign icon="suggested" />,
      })
    const fits = (mod: ClothingMod) => {
      const own = [...closets.get(mod.name)!.counts.keys()]
      return (
        !now.kinds.length || now.kinds.some((kind) => own.some((one) => takes(types, kind, one)))
      )
    }
    const gone = now.mods.filter((name) => name !== NEW && !mods.some((mod) => mod.name === name))
    const sources: Tile[] = [
      {
        value: NEW,
        name: 'All new clothes',
        about: count(fresh.length, 'mod'),
        picture: like(now.kinds, fresh),
      },
      ...mods
        .filter((mod) => hasClothes(mod) || gives(mod))
        .sort((a, b) => +fits(b) - +fits(a))
        .map((mod) => ({
          value: mod.name,
          name: title(mod),
          about: begin(list(amounts(mod).map(([, name, n]) => `${name.toLowerCase()}: ${n}`))),
          picture: like(fits(mod) ? now.kinds : [], [mod]),
          off:
            clothes[mod.name] === null
              ? 'You turned it off in Your mods'
              : fits(mod)
                ? undefined
                : 'It has nothing of this type',
        })),
      ...gone.map((name) => ({ value: name, name: title({ name }), about: 'Not here now' })),
    ]
    const press = (one: string) => {
      const own = now.mods.includes(NEW) ? [] : now.mods
      const left = own.includes(one) ? own.filter((mod) => mod !== one) : [...own, one]
      decide(group, { ...now, mods: one === NEW || !left.length ? [NEW] : left })
    }
    const members = membersOf(name)
    const ids = new Set(members.map(({ id }) => id))
    // Some of them have a new hat.
    const not = plan?.not.filter(({ id }) => ids.has(id)) ?? []
    // The program says a reason as of one person, so the number stands apart from it.
    const whys = [...new Set(not.map(({ why }) => why))]
      .filter((why) => why !== LACKING)
      .map((why) => `${begin(why)}: ${people(not.filter((one) => one.why === why).length)}.`)
    /** With a rule, the program does not name those whose type of clothes these mods do not have. */
    const missed = members.filter((one) =>
      'why' in one ? one.why === LACKING : !('gets' in one),
    ).length
    const isMatch = rule ? !rule.kinds.length : all.general?.others
    const other = from.some(gives)
      ? ` Choose ${isMatch ? 'a' : 'another'} type here, and they get it too.`
      : ''
    if (!picks && (isMatch || rule) && missed > 0)
      whys.push(
        `These mods have nothing for them of the type that ${isMatch ? 'they wear now' : 'you chose'}: ${people(missed)}.${other}`,
      )
    return (
      <>
        {rule && troubles(rule)}
        {few(name)}
        {plan && whys.length > 0 && (
          <Part title="Who keeps their own clothes" about={whys.join(' ')} />
        )}
        <KindTiles
          label={`Clothes for ${name}`}
          all={tree}
          first={first}
          chosen={picks ? PICK : !rule ? GENERAL : auto ? AUTOMATIC : (rule.kinds[0] ?? MATCH)}
          words={(n) => count(n, 'outfit')}
          picture={(kind) => like([kind], from)}
          disabled={saving}
          press={(value) => {
            if (value === PICK) {
              seek.current = !picks
              const { [name]: before } = old.outfits
              return before && !picks ? pick(before) : setPicking(name)
            }
            setPicking('')
            setTyped(value === AUTOMATIC ? '' : name)
            if (outfits.length) old.outfits[name] = outfits
            if (value === GENERAL) return decide(group)
            const kinds =
              value === AUTOMATIC ? usual!.kinds : value ? [value, ...(NEXT[value] ?? [])] : []
            decide(group, { ...plain(), kinds })
          }}
        />
        {picks ? (
          <>
            <p
              ref={(line) => {
                if (line && seek.current) line.scrollIntoView?.({ block: 'start' })
                if (line) seek.current = false
              }}
              className="t-body muted"
            >
              {!outfits.length
                ? 'Choose one or more. Nothing changes before that.'
                : !under.length && over.length
                  ? 'They keep the clothes of the game, with these on top.'
                  : under.length === 1 && name === ARMIES
                    ? 'The two armies never look the same. Choose one more, or one of them keeps its own clothes.'
                    : under.length < 2 || !now.uniform
                      ? 'Each of them gets one of these.'
                      : name === ARMIES
                        ? 'All soldiers of one army wear the same, so each army gets one of these.'
                        : 'All guards of one hold wear the same, so each hold gets one of these.'}
            </p>
            <Pick
              {...choice}
              label={`Outfits for ${name}`}
              kinds
              all={single}
              bare={bared}
              rank={suits([name])}
              chosen={under}
              many
              press={(id) => pick([...pressed(under, id, false), ...over])}
            />
            {extras(name, over, true, undefined, suits([name]), (ids) => pick([...under, ...ids]))}
          </>
        ) : (
          rule && (
            <Choices
              title="From these mods"
              about="Choose one or more."
              label={`Mods for ${name}`}
              find="Find a mod"
              many
              all={sources}
              chosen={(name) => rule.mods.includes(name)}
              disabled={saving}
              press={press}
            />
          )
        )}
      </>
    )
  }

  const zero = !rules.length && !general && !needed
  /** The rule for their work is about the people of a town too. */
  const isForTowns = (rule: ClothingRule) =>
    isUsual(rule) && !towns[0]?.rule.except?.groups?.includes(rule.name)
  const isOn = (name: string) =>
    !!tagsOf(name) ||
    shared.some((rule) => rule.name === name) ||
    (!keeps.includes(name) && (!!all.general || (isTown({ name }) && shared.some(isForTowns))))
  /** A town that does not wear what others wear. */
  const isOther = ({ name }: { name: string }) =>
    keeps.includes(name) || shared.some((rule) => rule.name === name)
  const quietOnes = usual.filter(({ name }) => !isOn(name))
  /** What the groups wear, and the people who are not only one of many. */
  function everybodyHere() {
    /** What those with the chosen tags are called. */
    const they = tags.length && types.tags ? calledAs(tags, types.tags) : ''
    const shown = they ? everybody.filter((one) => fits(one, tags, types.tags)) : everybody
    const those = lines(shown, true)
    const { single, crowds } = divided(those, query, types.tags)
    const wanted = query.trim()
    const homes = towns.map(({ rule }) => rule).filter((one) => wanted || isOther(one))
    const some = they ? [] : [...groups, ...homes].filter(({ name }) => isFound(name, wanted))
    const last = wanted || they ? [] : (played?.near ?? [])
    const near = lines(
      everybody.filter(({ name }) => last.includes(name)),
      false,
    ).sort(([a], [b]) => last.indexOf(a.name) - last.indexOf(b.name))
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
                  past.tags[they] = tags
                  go(they)
                }}
              >
                Choose clothes for all of them
              </button>
            }
          />
        )}
        {near.length > 0 && (
          <Part
            title="Near you in your last game"
            about="The last ones come first. Press a name to see and choose their clothes."
          >
            <Everybody lines={near} query="" {...persons} />
          </Part>
        )}
        {some.length > 0 && (
          <Part
            title="Factions and groups"
            aside={
              (all.general || shared.length > 0) &&
              quietOnes.length > 0 && (
                <button
                  className="at-btn t-small"
                  disabled={saving}
                  onClick={() =>
                    all.general
                      ? setGeneral({ keeps: undefined })
                      : setRules([...rules, ...quietOnes].sort((a, b) => place(a) - place(b)))
                  }
                >
                  Dress the others too
                </button>
              )
            }
          >
            <ul className="at-facts groups">
              {some.map(({ name }) => {
                const rule = shared.find((one) => one.name === name)
                return (
                  <li key={name}>
                    <button className="at-link t-body" onClick={() => go(name)}>
                      {name}
                    </button>
                    <span className="t-small muted">
                      {rule && !rule.outfits && <Icon name={iconOf(rule.kinds[0])} />}
                      {!rule
                        ? isOn(name)
                          ? 'As in General'
                          : 'Their own clothes'
                        : rule.outfits
                          ? `Your choice: ${picked(rule.outfits)}`
                          : wear(rule.kinds)}
                      {rule &&
                        !rule.outfits &&
                        !rule.mods.includes(NEW) &&
                        ` from ${several(rule.mods.map((name) => title(is!.mods.find((mod) => mod.name === name) ?? { name })))}`}
                    </span>
                    {isOn(name) && getting(name)}
                  </li>
                )
              })}
            </ul>
          </Part>
        )}
        {single.length > 0 && (
          <Part title="Individual people" about="Press a name to see and choose their clothes.">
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
        {!some.length && !those.length && (
          <p className="t-body muted">There is nobody in this profile.</p>
        )}
        {those.length > 0 && !some.length && !single.length && !crowds.length && (
          <p className="t-small muted" role="status">
            No adult has this name.
          </p>
        )}
      </>
    )
  }

  /** What went wrong for somebody there can be put right here. Only adults are in `everybody`. */
  function lastGame() {
    if (!played) return
    const known = (names: string[] = []) => everybody.filter(({ name }) => names.includes(name))
    const groups = (played.naked ?? []).map(({ file, names }) => ({
      all: known(names),
      why:
        'had nothing on' +
        (file ? `, because of an empty outfit from ${file.replace(/_DISTR\.ini$/i, '')}` : ''),
    }))
    const refused = 'kept their clothes, because the new ones are not made for their race'
    const wrong = [...groups, { all: known(played.refused), why: refused }]
    const some = wrong.filter(({ all }) => all.length > 0)
    /** An empty outfit that the program sees in the files of others has lost already. */
    const afterwards = (all: typeof everybody, why: string) => {
      const isNewer = needed || (is!.earlier?.[0]?.at ?? 0) > played.at
      const wins = all.every((one) => 'gets' in one && !one.unless)
      if (why === refused || !isNewer || !wins) return 'Press a name to choose clothes that win.'
      return needed
        ? 'They have clothes again once you save.'
        : 'They have clothes again from the next start of Skyrim.'
    }
    return (
      (!zero || some.length > 0) && (
        <LastGame played={played} got="new clothes">
          {some.map(({ all, why }) => (
            <div key={why}>
              <p className="t-body">
                These people {why}. {afterwards(all, why)}
              </p>
              <Everybody lines={lines(all, false)} query="" {...persons} />
            </div>
          ))}
        </LastGame>
      )
    )
  }

  /** The sliders, and what counts for everybody. */
  function overall() {
    const { women, men, others } = general ?? { ...ALL, others: false }
    const counts = countsIn(fresh)
    // What many people of the game wear is there for the types that no mod has.
    for (const { common = {} } of is!.mods)
      for (const [kind, n] of Object.entries(common)) counts.set(kind, (counts.get(kind) ?? 0) + n)
    const tree = branches(types, counts)
    const isBody = ({ kind }: { kind: Kind }) => isForBody(types, kind)
    const own = (sex: Side, kind: Kind) => ({ women, men })[sex][kind]
    /** How many of 100 have it on without a number for it. */
    const byItself = (sex: Side, kind: Kind) => {
      const { people = 0, wear = {} } = plan?.general?.[sex] ?? {}
      if (!people || !isBody({ kind })) return 0
      const those = Object.entries(wear).filter(([one]) => isBelow(kind, one))
      return Math.round((100 * those.reduce((sum, [, n]) => sum + n, 0)) / people)
    }
    const sum = (sex: Side) =>
      Object.entries(general?.[sex] ?? {}).reduce(
        (sum, [kind, n]) => sum + (isBody({ kind }) ? n : 0),
        0,
      )
    /** How many of 100 get a type, if the mods have too little for what the user wants. */
    const reached = (sex: Side, kind: Kind) => {
      const share = looking ? undefined : plan?.general?.[sex]
      if (!share?.short?.[kind]) return
      const n = Math.round((100 * (share.types[kind] ?? 0)) / share.people)
      return n < (own(sex, kind) ?? 0) ? n : undefined
    }
    const sliders = {
      value: (sex: Side, kind: Kind) => own(sex, kind) ?? byItself(sex, kind),
      own,
      told: (sex: Side, kind: Kind) => {
        if (own(sex, kind) === undefined) return 'Automatic'
        const most = reached(sex, kind)
        if (most !== undefined) return `Reaches ${most}%`
        const n = looking ? undefined : plan?.general?.[sex].types[kind]
        return n === undefined ? '' : people(n)
      },
      disabled: saving,
      set: (sex: Side, kind: Kind, share: number) => {
        const { [kind]: _, ...own } = { women, men }[sex]
        setGeneral({ [sex]: share ? { ...own, [kind]: share } : own })
      },
    }
    /** Without the types that there are no clothes for. */
    const startOf = (value: string) => {
      const { numbers } = STARTS.find((one) => one.value === value)!
      const known = tree.flatMap(({ kind, n }) => (n ? [kind] : []))
      return Object.fromEntries(Object.entries(numbers).filter(([kind]) => known.includes(kind)))
    }
    const starts = STARTS.filter(
      ({ value, numbers }) => same(numbers, {}) || !same(startOf(value), {}),
    )
    const isStart = (value: string, { women, men, others }: General) => {
      const numbers = startOf(value)
      return others && same(women, numbers) && same(men, numbers)
    }
    const earlier = (
      <Earlier
        all={is!.earlier ?? []}
        now={[all, is!.saved]}
        about={({ rules, general }) => {
          const own = ownOnes(rules, everybody)
          const groups = rules.filter(({ who }) => !who.npcs).length
          return list([
            ...(general
              ? [starts.find(({ value }) => isStart(value, general))?.name ?? 'Your own sliders']
              : []),
            ...(groups ? [count(groups, 'group')] : []),
            ...(own ? [people(own)] : []),
          ])
        }}
        disabled={saving}
        use={choose}
      />
    )
    const problems = [
      ...waiting.map((one) => waitsFor(one, one.rules)),
      ...(plan?.problems ?? []).map((text) => text.replace(/^Rule "(.*?)": /, '$1: ')),
    ]
    const races = new Map<string, { n: number; of: string[] }>()
    for (const sex of ['women', 'men'] as const)
      for (const [race, n] of Object.entries(plan?.general?.[sex].nothing ?? {})) {
        const { n: before, of } = races.get(race) ?? { n: 0, of: [] }
        races.set(race, { n: before + n, of: [...of, `${race} ${sex}`] })
      }
    const lacking = [...races].sort(([, a], [, b]) => b.n - a.n)
    const lacks = new Map<Kind, number>()
    for (const sex of ['women', 'men'] as const)
      for (const [kind, n] of Object.entries(plan?.general?.[sex].lacks ?? {}))
        lacks.set(kind, (lacks.get(kind) ?? 0) + n)
    const short = [...lacks].sort(([, a], [, b]) => b - a)
    /** "67 of 100 women: your mods have no skimpy clothes for farmers, miners and 9 more." */
    const tooFew = (['women', 'men'] as const).flatMap((sex) =>
      Object.entries(plan?.general?.[sex].short ?? {}).flatMap(([kind, { who, now }]) => {
        const n = reached(sex, kind)
        if (n === undefined) return []
        const most = (all: Record<string, number>) =>
          Object.entries(all)
            .sort(([, a], [, b]) => b - a)
            .map(([name]) => name)
        const named = (kind: Kind) => kindName(types, kind).toLowerCase()
        // With a type of its own, it is clear what is missing.
        const help = split(types, kind).main ? '' : ` Most need ${kind} ${named(most(now)[0]!)}.`
        return `${n} of 100 ${sex}: your mods have no ${named(kind)} for ${list(most(who))}.${help}`
      }),
    )
    const none = [
      short.length &&
        `no ${list(short.map(([kind, n]) => `${kindName(types, kind).toLowerCase()} for ${people(n)}`))}`,
      lacking.length &&
        `no clothes at all for ${people(lacking.reduce((all, [, { n }]) => all + n, 0))}: ${list(
          lacking.map(([race, { of }]) => (of.length > 1 ? race : of[0]!)),
          5,
        )}`,
    ]
    return (
      <>
        {problems.length > 0 && (
          <Part title="Good to know">
            <ul className="at-facts">
              {problems.map((text) => (
                <li key={text} className="t-body">
                  {text}
                </li>
              ))}
            </ul>
          </Part>
        )}
        {zero && (
          <p className="t-body">
            {mods.length
              ? 'Press Dress everyone, or set how many people wear each type of clothes.'
              : 'This gives people new clothes from your mods. Install a mod with clothes first. Until then, the sliders below can only swap the clothes of the game.'}{' '}
            Children never change, and people with special clothes, such as quest characters, keep
            them.
          </p>
        )}
        {zero && earlier}
        {lastGame()}
        {!zero && starts.length > 1 && (
          <Part
            title="How people dress"
            about="A start for the sliders. You can still change each of them below."
          >
            <Tiles
              label="How people dress"
              all={starts}
              chosen={(value) => isStart(value, { women, men, others })}
              disabled={saving}
              press={(value) =>
                setGeneral({ women: startOf(value), men: startOf(value), others: true })
              }
            />
          </Part>
        )}
        {few()}
        <Sliders
          {...sliders}
          title="Clothing types"
          icon={iconOf}
          about="How many of 100 people wear each type. Move a slider to choose, or to 0 to make it automatic again. What is made for a person, a race or a faction always comes first."
          all={tree.filter(isBody)}
          most={(sex, kind) => 100 - sum(sex) + (own(sex, kind) ?? 0)}
        />
        {(none.some(Boolean) || tooFew.length > 0) && (
          <Part
            title="What your mods do not have"
            about={
              none.some(Boolean) &&
              `They have ${none.filter(Boolean).join(', and ')}. These people keep their own.`
            }
            aside={
              <button className="at-btn t-small" onClick={browse}>
                Browse mods
              </button>
            }
          >
            {tooFew.length > 0 && (
              <ul className="at-facts">
                {tooFew.map((text) => (
                  <li key={text} className="t-body">
                    {text}
                  </li>
                ))}
              </ul>
            )}
          </Part>
        )}
        <Sliders
          {...sliders}
          title="On top of their clothes"
          icon={iconOf}
          about="How many of 100 people wear one. It only goes where they wear nothing yet."
          all={tree.filter(({ kind }) => split(types, kind).main?.top)}
        />
        {!shared.length && !general && personal.length > 0 && (
          <Part
            title={`${list(personal.map(({ name }) => name))} ${ownOnes(personal, everybody) === 1 ? 'keeps' : 'keep'} what you chose`}
            about="You chose clothes for them alone, so they do not count as everyone."
            aside={
              <button
                className="at-btn t-small"
                disabled={saving}
                onClick={() => {
                  past.single = [...personal, ...rest(past.single, personal)]
                  setRules([])
                }}
              >
                Turn off too
              </button>
            }
          />
        )}
        <Part
          title="Everyone else"
          about="Those without a type above get new clothes like the ones that they wear now. Armor stays armor, and robes stay robes."
          aside={
            <Switch
              label="New clothes for everyone else"
              on={others}
              disabled={saving || !mods.length}
              set={(on) => setGeneral({ others: on })}
            />
          }
        />
        {!zero && partly.length > 0 && (
          <Part
            title="Clothes that only some people have"
            about={`${count(closed.length || partly.length, 'mod')} ${(closed.length || partly.length) === 1 ? 'dresses' : 'dress'} only some people. If this is on, all others can get these clothes too.`}
            aside={
              <Switch
                label="Clothes that only some people have"
                on={!closed.length}
                disabled={saving}
                set={(on) => setAlso(partly, on)}
              />
            }
          />
        )}
        {(!zero || is!.people.followers) && (
          <Part
            title="Followers"
            about="If this is on, they take off what you gave them each time the game starts. It also counts in NPC looks."
            aside={
              <Switch
                label="New clothes for followers"
                on={is!.people.followers}
                disabled={saving}
                set={followersToo}
              />
            }
          >
            {/* The plugins do not say who that is. */}
            <button className="at-link t-body" onClick={() => go(PEOPLE)}>
              Married? Find your spouse and press Never change
            </button>
          </Part>
        )}
        {(!zero || covered) && (
          <Part
            title="No revealing clothes"
            about="Clothes that show more skin than cloth stay away. Shoes, hats and gloves do not count."
            aside={
              <Switch
                label="No revealing clothes"
                on={!!covered}
                disabled={saving}
                set={(on) => choose({ ...all, covered: on || undefined })}
              />
            }
          >
            {plan && revealing.length > 0 && (
              <button className="at-link t-body" onClick={() => go(BARE)}>
                {away
                  ? `${count(away, 'outfit stays', 'outfits stay')} away`
                  : 'All of them may be worn'}
              </button>
            )}
          </Part>
        )}
        {(is!.patcher || all.sold) && (!zero || all.sold) && (
          <Part
            title="Merchants sell them"
            about="Shops for clothes and armor get up to 20 pieces that people wear. In a game that you play already, they come with new goods, about two days later."
            aside={
              <Switch
                label="Merchants sell them"
                on={!!all.sold}
                disabled={saving}
                set={(on) => choose({ ...all, sold: on || undefined })}
              />
            }
          >
            {all.sold && !is!.patcher ? (
              <span className="t-body">SkyPatcher is missing, and it fills the shops.</span>
            ) : (
              all.sold &&
              plan?.shops !== undefined && (
                <span className="t-body">
                  {plan.shops
                    ? `${count(plan.shops, 'shop sells', 'shops sell')} some of them`
                    : 'No shop deals in them'}
                </span>
              )
            )}
          </Part>
        )}
        {!zero && earlier}
      </>
    )
  }

  const railOf = ({ name }: { name: string }) => {
    const rule = shared.find((one) => one.name === name)
    const on = isOn(name)
    return (
      <RailLine
        key={name}
        name={name}
        icon={isTown({ name }) ? 'house' : signOf(name)}
        about={isOwn(rule) ? 'Your own choice' : on ? undefined : 'They keep their clothes'}
        here={at === name}
        quiet={!on}
        own={isOwn(rule)}
        end={size(name).toLocaleString('en-US')}
        go={() => go(name)}
      />
    )
  }
  return (
    <Bench
      {...frame}
      state={state}
      rail={
        <div className="scroll">
          <RailLine
            name="General"
            icon="settings"
            here={at === EVERYONE || at === BARE || at === CHANGES}
            end={dressed && !looking ? dressed.toLocaleString('en-US') : undefined}
            go={() => go(EVERYONE)}
          />
          <RailLine name="People" icon="people" here={at === PEOPLE} go={() => go(PEOPLE)} />
          {mods.length > 0 && (
            <RailLine
              name="All clothes"
              icon="clothing"
              here={at === CLOTHES}
              end={used
                .reduce((n, mod) => n + closets.get(mod.name)!.things.length, 0)
                .toLocaleString('en-US')}
              go={() => go(CLOTHES)}
            />
          )}
          <RailLine
            name="Your mods"
            icon="mods"
            here={at !== BARE && at !== CHANGES && at !== CLOTHES && at.startsWith(MODS)}
            end={mods.length ? mods.length.toLocaleString('en-US') : undefined}
            go={() => go(MODS)}
          />
          {(personal.length > 0 || one) && (
            <div className="cats">
              <p className="t-small muted">Individual people</p>
              {[...personal, ...(one && !theirs ? [one] : [])].map((rule) => (
                <RailLine
                  key={rule.who.npcs![0]}
                  name={rule.name}
                  icon="person"
                  about={rule.outfits ? 'Your own choice' : undefined}
                  here={!!one && (rule === one || rule === theirs)}
                  own={!!rule.outfits}
                  go={() => meet({ name: rule.name, ids: rule.who.npcs! })}
                />
              ))}
            </div>
          )}
          <div className="cats">
            <p className="t-small muted">Factions and groups</p>
            {groups.map(railOf)}
          </div>
          {towns.length > 0 && (
            <div className="cats">
              <button
                className="at-link t-small"
                aria-expanded={isFar}
                onClick={() => setFar(!isFar)}
              >
                <Arrow />
                Towns and holds
              </button>
              {towns
                .map(({ rule }) => rule)
                // One that is not as everywhere can always be seen.
                .filter((one) => isFar || one === town || isOther(one))
                .map(railOf)}
            </div>
          )}
        </div>
      }
      head={
        <>
          {mod && <Back to="your mods" go={() => go(MODS)} />}
          {(at === BARE || at === CHANGES) && <Back to="General" go={() => go(EVERYONE)} />}
          <h2 className="t-strong">
            {one?.name ??
              (mod
                ? title(mod)
                : at === BARE
                  ? 'Revealing clothes'
                  : at === CHANGES
                    ? 'What changes'
                    : at === PEOPLE
                      ? 'People'
                      : at === CLOTHES
                        ? 'All clothes'
                        : at.startsWith(MODS)
                          ? 'Your mods'
                          : group?.name) ??
              'General'}
          </h2>
          {guest && (
            <Other
              name="Choose a look"
              n={knownAs(guest, those).size}
              go={open('looks', undefined, knownAs(guest, those))}
            />
          )}
          {(at === CLOTHES || (mod && closets.get(mod.name)!.things.length > FEW)) && (
            <Find
              text={mod ? 'Find clothes or a type' : 'Find clothes or a mod'}
              value={wanted}
              set={setWanted}
            />
          )}
          {mod && turnMod(mod)}
          {at === PEOPLE && (
            <div className="every">
              {types.tags && (
                <ByTag names={types.tags} all={everybody} value={tags} set={setTags} />
              )}
              <Find text="Find people or clothes" value={query} set={setQuery} />
            </div>
          )}
          {at === MODS && mods.length > 0 && (
            <Find text="Find a mod or an item" value={wanted} set={setWanted} />
          )}
          {((group && !tagsOf(group.name)) || (at === EVERYONE && !zero)) && (
            <Switch
              label={`New clothes for ${group?.name ?? 'everyone'}`}
              on={group ? isOn(group.name) : shared.length > 0 || !!general}
              disabled={saving}
              set={(on) => (group ? turn(group, on) : turnAll(on))}
            />
          )}
        </>
      }
      buttons={
        <Acts
          {...acts}
          supply={missing && supply(SPID.page, SPID.name)}
          first={
            shared.length || general
              ? undefined
              : mods.length
                ? { name: 'Dress everyone', off: !fresh.length && !partly.length, go: dress }
                : { name: 'Browse mods', go: browse }
          }
        />
      }
    >
      <section className={'at-pane wears' + (mod || at === CLOTHES ? ' closet' : '')} key={at}>
        {at === PEOPLE ? (
          everybodyHere()
        ) : one ? (
          own(one)
        ) : mod ? (
          <>
            {partly.includes(mod) && (
              <Part
                title="For all others too"
                about={`The mod itself gives its clothes to ${people(mod.worn)}. If this is on, all others can get them too.`}
                aside={
                  <Switch
                    label="For all others too"
                    on={isNew(mod)}
                    disabled={saving}
                    set={(on) => setAlso([mod], on)}
                  />
                }
              />
            )}
            {closet([mod], mod)}
          </>
        ) : at === CLOTHES ? (
          closet(used)
        ) : at === BARE ? (
          revealing.length ? (
            <Choices
              title="Press one to allow it anyway"
              label="Revealing clothes"
              find="Find clothes"
              many
              large
              all={revealing.map(({ all: [one], name }) => {
                const { men, women } = bare.get(one!.id) ?? {}
                return {
                  value: one!.id,
                  name,
                  about: men === women ? undefined : men ? 'Only on men' : 'Only on women',
                  picture: (
                    <Picture
                      of={one!.id}
                      icon={iconOf(usually.get(one!.id)?.kind, one!.place)}
                      pictures={pictures}
                    />
                  ),
                  turn: turnOf(pictures, { of: one!.id, name }),
                }
              })}
              chosen={(id) => !stays(id)}
              disabled={saving}
              press={(id) => bring(revealing.find(({ all }) => all[0]!.id === id)!.all)}
            />
          ) : (
            <p className="t-body muted">No clothes stay away for this.</p>
          )
        ) : at === CHANGES ? (
          !changed?.length ? (
            <p className="t-body muted">Nobody changes.</p>
          ) : (
            <People
              title="Once you save"
              lines={lines(changed, false).map(([one, name, more, things]) => {
                const had = [one.id, ...one.other_records].map((id) => was?.[id]).find(Boolean)
                return [one, name, more + (had ? `. Until now: ${nameOf(had)}` : ''), things]
              })}
              {...persons}
            />
          )
        ) : at.startsWith(MODS) ? (
          <>
            {!listed.length && (
              <p className="t-body muted">
                {mods.length
                  ? 'No mod and no item has this name.'
                  : 'No mod in this profile has clothes.'}
              </p>
            )}
            {listed.length > 0 && (
              <ul className="at-facts mods" aria-label="Clothes of your mods">
                {listed.map((mod) => (
                  <li key={mod.name}>
                    {cover(mod)}
                    <div>
                      <button className="at-link t-body" onClick={() => go(MOD + mod.name)}>
                        {title(mod)}
                      </button>
                      <span className="t-small muted">
                        {clothes[mod.name] === null ? 'Nobody gets its clothes' : about(mod)}
                      </span>
                    </div>
                    {turnMod(mod)}
                  </li>
                ))}
              </ul>
            )}
            {unreadable.length > 0 && !query.trim() && (
              <Part
                title="Mods that NPC clothing cannot use"
                about="Their files have special letters in their names, such as ä or ж, so nobody can get their clothes."
              >
                <p className="t-body">{list(unreadable.map(title))}</p>
              </Part>
            )}
            {lost.length > 0 && !query.trim() && (
              <Part
                title="Mods that dress nobody"
                about="They have a list of who wears what, but none of the clothes in it are here."
              >
                <ul className="at-facts problems">
                  {lost.map(({ name, title = name, needs, found = [] }) => (
                    <li key={name}>
                      <div>
                        <span className="t-body">{title}</span>
                        <span className="t-small muted">
                          {needs.length ? whereIs(needs, found) : 'No mod that is on has them'}
                        </span>
                      </div>
                    </li>
                  ))}
                </ul>
              </Part>
            )}
          </>
        ) : group ? (
          <>
            {town && (
              <p className="t-small muted">
                Everybody who lives in {town.name} or its hold. Guards, priests and all others with
                a special group are in their own group instead.
              </p>
            )}
            {isOn(group.name) ? (
              choices(group, rule)
            ) : (
              <p className="t-body muted">They wear their own clothes from the game.</p>
            )}
            <People
              lines={lines(membersOf(group.name), false)}
              aside={isOn(group.name) && getting(group.name)}
              {...persons}
            />
          </>
        ) : (
          overall()
        )}
      </section>
    </Bench>
  )

  /** "Only for cooks" */
  function forWhom(kind?: Kind) {
    const { style } = split(types, kind ?? '')
    return types.styles.find(({ id }) => id === style)?.for
  }
  /** "Heavy armor, or light armor" */
  function wear(own: Kind[]) {
    const [first, ...others] = own.map((kind) => kindName(types, kind))
    if (!first) return 'Match what they wear now'
    return [first, ...others.map((name) => name.toLowerCase())].join(', or ')
  }
  /** What a mod has of each type, first what it has the most of. Its page has the smallest too. */
  function amounts(mod: ClothingMod) {
    const all = shelves(types, '', closets.get(mod.name)!.things)
    all.sort((a, b) => b.all.length - a.all.length)
    const shown: [Kind | undefined, string, number][] = all
      .splice(0, all.length > 4 ? 3 : 4)
      .map(({ kind, name, all }) => [kind, name, all.length])
    const rest = all.reduce((n, { all }) => n + all.length, 0)
    if (rest) shown.push([undefined, 'Other things', rest])
    return shown.map(([kind, name, n]) => [kind, name, n.toLocaleString('en-US')] as const)
  }
  function about(mod: ClothingMod) {
    const { things } = closets.get(mod.name)!
    const worn = sizeOf(wearers.get(mod.name) ?? [])
    const outfits = things.filter((one) => one.kind && !isOver(one))
    const owners = [...new Set(outfits.map((one) => one.for))]
    const odd = things.filter(({ kind, creature }) => !kind && !creature).length
    const skimpy = things.filter(({ kind }) => kind && isBelow('skimpy', kind)).length
    const modern = things.filter(({ kind }) => kind?.endsWith('/modern')).length
    /** Nobody gets skimpy and modern clothes without a word from the user. */
    const isAsked = ({ kind }: Shown) => !takes(types, kind!.split('/')[0]!, kind!)
    const isCounted = dressed > 0 && !looking
    /** All others get nothing of it. */
    const isOnly = isCounted && !worn && partly.includes(mod) && !isNew(mod)
    const more = [
      skimpy && `${skimpy.toLocaleString('en-US')} skimpy`,
      modern && `${modern.toLocaleString('en-US')} modern`,
      odd && `${odd.toLocaleString('en-US')} without a type`,
      mod.worn && (isOnly ? '' : `${people(mod.worn)} may wear it already`),
    ]
    return (
      <>
        {isCounted && (
          <span>
            <Icon name="people" />
            {worn
              ? `For ${people(worn)}`
              : mod.not_for_adults
                ? 'Nobody else gets it by itself: a child or a very small person wears some of it'
                : isOnly
                  ? `Only ${people(mod.worn)} may wear it, because of the mod itself`
                  : owners.length && !owners.includes(undefined)
                    ? `Made for ${list(owners.map(String))}` +
                      (mod.worn ? '' : ', who wear something else')
                    : outfits.length && outfits.every(isAsked)
                      ? 'Nobody gets it until you choose it'
                      : 'Nobody gets it'}
          </span>
        )}
        {amounts(mod).map(([kind, name, n]) => (
          <span key={name}>
            {kind && <Icon name={iconOf(kind)} />}
            {name}: {n}
          </span>
        ))}
        {more.filter(Boolean).map((text) => (
          <span key={text}>{text}</span>
        ))}
      </>
    )
  }
  /** One picture of what a mod has, or of what was searched for. */
  function cover(mod: ClothingMod) {
    const { all } = closets.get(mod.name)!
    const own = all.filter((one) => !search || isNamed(one))
    const one = own.find((one) => one.kind && !isOver(one)) ?? own[0]
    return <Picture of={one?.id} icon={iconOf(one?.kind, one?.place)} pictures={pictures} />
  }
  function turnMod(mod: ClothingMod) {
    const { kinds } = past
    return (
      <Switch
        label={`Clothes of ${title(mod)}`}
        on={clothes[mod.name] !== null}
        disabled={saving}
        set={(on) => {
          if (!on) kinds[mod.name] = clothes[mod.name] ?? undefined
          setMod(mod, on ? kinds[mod.name] : null)
        }}
      />
    )
  }
  function setMod(mod: ClothingMod, to: Kind | null | undefined) {
    const { [mod.name]: _, ...others } = clothes
    choose({ ...all, clothes: to === undefined ? others : { ...others, [mod.name]: to } })
  }
}

/** What somebody can say that something is. */
function Sorts({
  types,
  kind = '',
  first,
  ...select
}: Omit<Parameters<typeof Select>[0], 'all'> & {
  types: Answer['types']
  /** What it is now. */
  kind?: Kind
  /** What there is before the types. */
  first: [string, string][]
}) {
  // It stands below the name of the category.
  const start = `${split(types, kind).main?.name} · `
  const all = sorts(types, kind).map(([kind, name]): [string, string] => [
    kind,
    name.startsWith(start) ? name.slice(start.length) : name,
  ])
  return <Select {...select} all={[...first, ...all]} />
}

type Gets = NonNullable<Answer['plan']>['npcs'][number]
/** Each of them once, with the hat and so on that goes on top of the clothes. */
function once(npcs: Gets[]) {
  const all = new Map<string, Gets & { also: Worn[] }>()
  const isPiece = ({ what }: Gets) => +(what === 'piece')
  for (const one of [...npcs].sort((a, b) => isPiece(a) - isPiece(b))) {
    const same = all.get(one.id)
    if (same) same.also.push(one.gets)
    else all.set(one.id, { ...one, also: [] })
  }
  return [...all.values()]
}

/** Pictures of single things, the first ones at first. */
function Long<T>({ all, children }: { all: T[]; children: (one: T) => ReactNode }) {
  const [most, setMost] = useState(FEW)
  return (
    <>
      <ul className="tiles large">{all.slice(0, most).map(children)}</ul>
      <ShowMore left={all.length - most} go={() => setMost(most * 2)} />
    </>
  )
}

/** A few of those who get new clothes. One alone, or the same for all of them, says nothing. */
function Few({
  everybody,
  group,
  tags,
  names: tagNames,
  thing,
  pictures,
  go,
}: {
  everybody: Somebody[]
  /** Only these, or those with these tags. */
  group?: string
  tags?: string[]
  names?: TagNames
  thing: (gets: Worn, more: Worn[]) => Thing
  pictures: Pictures
  go: (name: string) => void
}) {
  const all = useMemo(
    () =>
      everybody.flatMap((one) => {
        if (!('gets' in one) || one.what === 'piece') return []
        if (tags ? !fits(one, tags, tagNames) : group && ![one.group, one.town].includes(group))
          return []
        const { id, name, woman, or = [] } = one
        const { name: about, of } = thing(one.gets, one.also)
        return [{ id, name, of, about, woman, isExample: or.length > 0 }]
      }),
    [everybody, group, tags],
  )
  if (new Set(all.map(({ of }) => of)).size < 2) return null
  return <Row all={all} room={8} icon="clothing" pictures={pictures} go={({ name }) => go(name)} />
}

/** Those who get something come first, by their groups. Whoever never changes stays in their place.
 * Those whom no rule is about come last. */
function inOrder({ plan, everyone, people, npcs }: Answer) {
  const place = new Map(everyone.map(({ name }, i) => [name, i]))
  const never = new Set(people.never)
  const gets = once(plan?.npcs ?? [])
  // Whoever keeps their clothes can have a hat.
  const dressed = new Set(gets.map(({ id }) => id))
  const not = (plan?.not ?? []).filter(({ id }) => !dressed.has(id))
  const [stay, others] = [true, false].map((is) => not.filter(({ id }) => never.has(id) === is))
  const at = (one: ClothingPerson) => place.get(one.rule) ?? place.get(one.group ?? '') ?? -1
  const first = [...gets, ...stay!].sort(
    (a, b) => at(a) - at(b) || byName(a, b) || a.id.localeCompare(b.id),
  )
  const known = new Set([...first, ...others!].map(({ id }) => id))
  const more = npcs.flatMap(({ placeholder, ...one }) =>
    placeholder || known.has(one.id) ? [] : [{ ...one, rule: '' }],
  )
  // Only the list of all adults says what somebody is.
  const tags = new Map(npcs.map(({ id, tags }) => [id, tags]))
  const all = [...first, ...[...others!, ...more].sort(byName)]
  return all.map((one) => ({ ...one, tags: tags.get(one.id) }))
}
/** "Farmer 9" comes before "Farmer 10". */
const names = new Intl.Collator('en', { numeric: true })
const byName = (a: { name: string }, b: { name: string }) => names.compare(a.name, b.name)

/** What to do about plugins that are missing, by the mods in the library that have them. */
function whereIs(needs: string[], found: FoundMod[]) {
  const steps = found.flatMap((mod, n) =>
    !mod
      ? []
      : mod.on === null
        ? [`add ${mod.name} to this profile`]
        : [`turn on ${mod.on ? `${needs[n]} in Plugins` : `${mod.name} in Mods`}`],
  )
  const start = `Its clothes are in ${list(needs)}`
  if (!steps.length)
    return `${start}, which ${needs.length === 1 ? 'is' : 'are'} in none of your mods`
  return `${start}. To get them, ${list([...new Set(steps)])}`
}

/** A mod is away from which something was chosen, for these people and groups. */
function waitsFor({ needs, found = [] }: { needs: string[]; found?: FoundMod[] }, whom?: string[]) {
  const [mod, name] = [found[0], needs[0]!]
  const where = !mod
    ? `${name} is in none of your mods`
    : mod.on === null
      ? `${mod.name} is not in this profile`
      : mod.on
        ? `${name} is turned off in Plugins`
        : `${mod.name} is turned off`
  return `${where}. What you chose from it${whom ? ` for ${list(whom, 5)}` : ''} comes back with it.`
}

type Shown = Own & { all: Own[] }
/** Each thing of a mod once, by its category. */
function thingsOf(all: Own[], old: Record<string, Kind | undefined>): Shown[] {
  // What was left out stays in its place, so that it can come back.
  const own = all.map((one) => (one.left && old[one.id] ? { ...one, kind: old[one.id] } : one))
  const main = ({ creature, kind = '' }: Own) => (creature ? CREATURES : kind.split('/')[0]!)
  return [...new Set(own.map(main))].flatMap((at) =>
    alike(own.filter((one) => main(one) === at)).map(({ name, all }) => ({
      ...all[0]!,
      name,
      all,
    })),
  )
}

/** How much a mod has of each type. An outfit and its gloves are one, but some mods only have gloves. */
function countsOf({ types }: Answer, all: Own[]): Counts {
  const there = all.filter(({ left, kind }) => !left && kind)
  const isWith = (one: Own) => isOver(one) && isForBody(types, one.kind!)
  const own = there.filter((one) => !isWith(one))
  const counts: Counts = new Map()
  for (const { all } of alike(own.length ? own : there)) {
    const { kind } = all[0]!
    counts.set(kind!, (counts.get(kind!) ?? 0) + 1)
  }
  return counts
}
