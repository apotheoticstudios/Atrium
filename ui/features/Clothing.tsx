import { useMemo, useRef, useState, type ReactNode } from 'react'
import type {
  Clothing as Answer,
  ClothingMod,
  ClothingPerson,
  ClothingRule,
  ClothingRules,
  Garment,
  Kind,
  Worn,
} from '../clothing'
import { Icon } from '../icons'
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
import {
  alike,
  FINE_OR_SIMPLE,
  garments,
  isPlaced,
  KINDS,
  kinds,
  nameOf,
  Pick,
  Picture,
  sorted,
  title,
  Sign,
  turnOf,
  usePictures,
} from './Garments'
import {
  apart,
  begin,
  Everybody,
  Kept,
  LastGame,
  ONE,
  Other,
  OWN,
  put,
  rest,
  ruleOf,
  knownAs,
  Partly,
  pressed,
  several,
  signOf,
  sizeOf,
  together,
  type Chosen,
  type Open,
} from './Person'
import { RailLine } from './Rail'
import { Turned } from './Turned'
import { people, same, type Wardrobe } from './dress'
import { count, list } from './words'

/** What a group can get. The next kind counts if the mods do not have the first one. */
const WEAR: [Kind[], string][] = [
  [['strong', 'heavy', 'light'], 'Strong armour'],
  [['heavy', 'light'], 'Heavy armour'],
  ...kinds.slice(2).map(([kind, text]): [Kind[], string] => [[kind], text]),
  [[], 'Same kind as now'],
]
const NONE: ClothingRules = { rules: [], clothes: {} }
const NEW = '*'
const AUTOMATIC = 'automatic'
const PICK = 'pick'
const SPID = { name: 'SPID', page: 36869 }
/** What the window shows apart from the groups. */
const EVERYONE = ''
const MODS = '*'
/** What the place of one mod starts with. No group has a name like that. */
const MOD = '*'
/** The group with both sides of the war. */
const ARMIES = 'Soldiers'
/** Clothes that stay away because they cover too little. */
const BARE = MODS + 'bare'
const hasClothes = (mod: ClothingMod) => Object.keys(mod.kinds).length > 0
const wear = (own: Kind[]) =>
  WEAR.find(([kinds]) => same(kinds, own))?.[1] ?? list(own.map((kind) => KINDS[kind]))

/** The window of the tool: one button that gives everybody clothes of the mods, and its rules. */
export function Clothing({
  clothing: maker,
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
  /** The button that brings a mod from Nexus Mods into the game. */
  supply: (page: number, name: string) => ReactNode
  /** Opens Browse, where whoever has no mod for this finds one. */
  browse: () => void
  close: () => void
  /** What Atrium says or asks meanwhile. */
  children: ReactNode
}) {
  const { is, looking, error, saving, busy, rules: all, choose } = maker
  const { neverChange, person, followersToo, played } = maker
  const [first] = useState(() => who && together(all.rules, who))
  const [at, setAt] = useState(first ? ONE + first.ids[0] : EVERYONE)
  const [query, setQuery] = useState('')
  const [wanted, setWanted] = useState('')
  /** The group whose clothes are chosen one by one, as long as none is. */
  const [picking, setPicking] = useState('')
  const pictures = usePictures(maker.pictures, saving || busy, maker.model)
  const note = (
    <>
      {children}
      <Turned pictures={pictures} />
    </>
  )
  const works = percent ?? (is ? saving || looking : !error && !deploy)
  const frame = { title: 'NPC clothing', works, close, note }
  const acts = { maker, none: NONE, idle: !all.rules.length && !is?.saved, off, deploy }
  const { rules, clothes } = all
  const [past] = useState(() => {
    /** What was turned off in this window. Turned on again, it is as it was. */
    const past = maker.memory({
      all: [] as ClothingRule[],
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
    })
    if (first) past.people[ONE + first.ids[0]] = first
    return past
  })
  const everybody = useMemo(() => (is ? inOrder(is) : []), [is])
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
          const all = sorted(mod, clothes)
          const given = all.filter(({ id }) => !stays(id))
          return [mod.name, { all, kinds: kindsOf(mod, given, clothes) }]
        }),
      ),
    [is, clothes, bare],
  )
  /** What each piece is without what the user says about it alone. */
  const usually = useMemo(() => {
    const all = (covered && is?.mods) || []
    const own = all.flatMap((mod) => {
      const whole = clothes[mod.name]
      return sorted(mod, whole === undefined ? {} : { [mod.name]: whole })
    })
    return new Map(own.map((one) => [one.id, one]))
  }, [is, clothes, covered])
  /** Who gets a thing, by its ID. */
  const wearers = useMemo(() => {
    const all = new Map<string, string[]>()
    for (const { id: who, gets, or = [] } of is?.plan?.npcs ?? [])
      for (const { id, pieces = [] } of [gets, ...or])
        for (const one of [id, ...pieces]) {
          const own = all.get(one)
          if (own) own.push(who)
          else all.set(one, [who])
        }
    return all
  }, [is])
  const known = useMemo(() => [...closets.values()].map(({ all }) => all), [closets])
  /** Nobody gets it but those that it is chosen for. */
  const bared = (id: string) => !!covered && !!past.bare[id] && !clothes[id]
  /** Nobody gets one by itself, so they are chosen apart from all else. */
  const cloaks = useMemo(() => {
    const ids = new Set(is?.mods.flatMap(({ cloaks = [] }) => cloaks.map(({ id }) => id)))
    const all = known
      .flatMap((own) => alike(own.filter(({ id, left }) => ids.has(id) && !left)))
      .map(({ all }) => all[0]!)
      .sort((a, b) => +a.game - +b.game)
    return { ids, all }
  }, [is, known])
  const single = useMemo(
    () => garments(known).filter(({ id }) => !cloaks.ids.has(id)),
    [known, cloaks],
  )
  /** "2 outfits, 1 cloak" */
  const picked = (outfits: string[]) => {
    const { under, over } = parted(outfits)
    return [
      ...(under.length ? [count(under.length, 'outfit')] : []),
      ...(over.length ? [count(over.length, 'cloak')] : []),
    ].join(', ')
  }
  /** The clothes that were chosen, and the cloaks over them. */
  const parted = (outfits: string[] = []) => ({
    under: outfits.filter((id) => !cloaks.ids.has(id)),
    over: outfits.filter((id) => cloaks.ids.has(id)),
  })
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

  const { plan, everyone, distributor, needed } = is
  const mods = is.mods.filter(
    (mod) => !mod.game && (hasClothes(mod) || Object.keys(mod.unsure).length > 0),
  )
  /** The clothes of single people. All other rules are about groups. */
  const personal = rules.filter(({ who }) => who.npcs)
  const shared = rules.filter(({ who }) => !who.npcs)
  // The new ones come first, and those without anything to give last.
  const order = (mod: ClothingMod) => (hasClothes(mod) ? +!!mod.worn : 2)
  mods.sort((a, b) => order(a) - order(b) || title(a).localeCompare(title(b)))
  // What the user says about a mod counts too.
  const kindsIn = (mod: ClothingMod) => closets.get(mod.name)!.kinds
  const gives = (mod: ClothingMod) => Object.keys(kindsIn(mod)).length > 0
  const fresh = mods.filter((mod) => !mod.worn && gives(mod))
  const size = (group: string) => is.groups.find(({ name }) => name === group)?.npcs ?? 0
  // Skyrim does not have all groups if it is another version.
  const usual = everyone.filter(({ name }) => size(name) > 0)
  const place = ({ name }: { name: string }) => everyone.findIndex((one) => one.name === name)
  const groups = [
    ...usual,
    ...shared.filter((rule) => !usual.some(({ name }) => name === rule.name)),
  ]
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
  if (at !== EVERYONE && !at.startsWith(MOD) && !one && !groups.some(({ name }) => name === at))
    groups.push(past.rules[at] ?? { name: at, who: { groups: [at] }, mods: [NEW], kinds: [] })
  const rule = shared.find((one) => one.name === at)
  const group = groups.find((one) => one.name === at)

  const dressed = plan?.npcs.length ?? 0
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
          : rules.length
            ? dressed
              ? `${people(dressed)} ${dressed === 1 ? 'gets' : 'get'} new clothes${needed ? ' once you save.' : ', and it is saved.'}`
              : 'Nobody gets new clothes with this list.'
            : needed
              ? 'Everybody gets their own clothes back once you save.'
              : fresh.length
                ? `${count(fresh.length, 'mod')} ${fresh.length === 1 ? 'has' : 'have'} clothes that nobody wears yet.`
                : 'No mod has clothes that nobody wears yet. Install one, then deploy.'
  const setRules = (rules: ClothingRules['rules']) =>
    choose({ ...all, rules: apart(rules, is.groups) })
  const turn = (group: ClothingRule, on: boolean) => {
    const { rules: old } = past
    if (on)
      // The first rule counts, so special people come before the townspeople.
      return setRules([...rules, old[group.name] ?? group].sort((a, b) => place(a) - place(b)))
    old[group.name] = rules.find(({ name }) => name === group.name)!
    setRules(rules.filter(({ name }) => name !== group.name))
  }
  const change = (now: Partial<ClothingRule>) =>
    setRules(rules.map((one) => (one === rule ? { ...one, ...now } : one)))
  /** Single people get their own choice again too, if they have no other one by now. */
  const back = () => {
    const taken = is.groups.map(({ name }) => name)
    const all = rest(past.single, personal).reduce(
      (all, one) => put(all, one, true, taken),
      personal,
    )
    past.single = []
    return all
  }
  /** All groups get something, and those with a choice of their own keep it. */
  const dress = () => {
    const old = [...shared, ...Object.values(past.rules)]
    setRules([
      ...back(),
      ...usual.map((one) => old.find(({ name }) => name === one.name) ?? one),
      ...shared.filter((rule) => !usual.some(({ name }) => name === rule.name)),
    ])
  }
  const turnAll = (on: boolean) => {
    if (on) {
      const single = back()
      return past.all.length ? setRules([...single, ...past.all]) : dress()
    }
    past.all = shared
    for (const rule of shared) past.rules[rule.name] = rule
    setRules(personal)
  }
  const isOwn = (rule?: ClothingRule) => {
    const usual = everyone.find(({ name }) => name === rule?.name)
    return !!rule && (!same(rule.kinds, usual?.kinds) || !same(rule.mods, usual?.mods))
  }
  /** Exactly these clothes for the people of a rule, or what others get without any. */
  const give = (rule: ClothingRule, outfits: string[]) => {
    const taken = is.groups.map(({ name }) => name)
    // What was turned off before does not come back any more.
    past.single = rest(past.single, [rule])
    setRules(put(rules, { ...rule, outfits }, outfits.length > 0, taken))
  }
  /** What the program says about this rule alone. */
  const troubles = (rule: ClothingRule) => {
    const start = `Rule "${rule.name}": `
    const own = plan?.problems.filter((text) => text.startsWith(start)) ?? []
    return (
      own.length > 0 &&
      !looking && (
        <Part title="Good to know">
          <ul className="at-facts">
            {own.map((text) => (
              <li key={text} className="t-body">
                {text.slice(start.length)}
              </li>
            ))}
          </ul>
        </Part>
      )
    )
  }

  const thing = ({ id, name, pieces }: Worn) => ({
    name: name.split(', ').map(nameOf).join(', '),
    of: pieces?.join('|') ?? id,
  })
  const alone = new Set(personal.map(({ name }) => name))
  /** Those in a group who have a choice of their own. They are not in its rule. */
  const chosenIn = (group: string) =>
    everybody.filter((one) => alone.has(one.rule) && one.group === group)
  /** Somebody can have several records, and not each of them is in a group. */
  const groupOf = (one: ClothingPerson) =>
    one.group ?? everybody.find(({ id, group }) => group && one.other_records.includes(id))?.group
  const membersOf = (group: string) => [
    ...chosenIn(group),
    ...everybody.filter(({ rule }) => rule === group),
  ]
  const lines = (all: typeof everybody, group: boolean) =>
    all.map((one): [ClothingPerson, string, string, { name: string; of: string }[]?] => {
      const isOwn = alone.has(one.rule)
      // A rule that is gone since then was one of their own.
      const of = groupOf(one) ?? (shared.some(({ name }) => name === one.rule) && one.rule)
      const name = one.name + (group && of ? ` (${of})` : '')
      if (!('gets' in one)) return [one, name, 'Keeps their clothes: ' + one.why]
      const things = [one.gets, ...(one.or ?? [])].map(thing)
      const keeps = one.keeps?.length ? `. Keeps ${list(one.keeps.map(({ name }) => name))}` : ''
      return [one, name, (isOwn ? OWN : '') + things[0]!.name + keeps, things]
    })
  const craft = { is, saving, neverChange, person }
  const meet = (who: Chosen) => {
    const to = ONE + who.ids[0]
    past.people[to] = { ...past.people[to], ...who }
    go(to)
  }
  const persons = {
    craft,
    pictures,
    give: { name: 'Choose clothes', go: (who: Chosen) => meet(together(personal, who)) },
  }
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
  const named = mods.filter((mod) => title(mod).toLowerCase().includes(wanted.trim().toLowerCase()))
  const go = (to: string) => {
    setQuery('')
    setWanted('')
    setAt(to)
  }

  /** Which cloak goes over the clothes that somebody chose. */
  const cloak = (
    name: string,
    chosen: string[],
    many: boolean,
    woman: boolean | null | undefined,
    press: (id: string) => void,
  ) =>
    (cloaks.all.length > 0 || chosen.length > 0) && (
      <Pick
        title="Cloak"
        about={`It goes over the clothes.${many ? ' Of several, each person always gets the same one.' : ''}`}
        find="Find a cloak or a mod"
        label={`Cloak for ${name}`}
        all={cloaks.all}
        chosen={chosen}
        first={{ value: '', name: 'None', picture: <Picture pictures={pictures} /> }}
        known={known}
        bare={() => false}
        woman={woman}
        pictures={pictures}
        many={many}
        disabled={saving}
        press={press}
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
    const usual = lines(now, false)[0]?.[3]?.[0]?.of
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
        {!looking && plan && outfits.length > 0 && !now.length && (
          <Part
            title="Nothing changes yet"
            about="Nobody with this name can get clothes in this profile."
          />
        )}
        {troubles(rule)}
        <Pick
          label={`Clothes for ${rule.name}`}
          all={single}
          chosen={under}
          first={{
            value: AUTOMATIC,
            name: over.length ? 'Their own clothes' : 'Automatic',
            about: over.length ? 'From the game, below the cloak' : 'What their group gets',
            picture: (
              <Picture of={outfits.length ? undefined : usual} woman={woman} pictures={pictures} />
            ),
          }}
          known={known}
          bare={bared}
          woman={woman}
          pictures={pictures}
          many={many}
          disabled={saving}
          press={(id) =>
            give(rule, [
              ...(id === AUTOMATIC ? [] : !many ? [id] : pressed(under, id, partly)),
              ...over,
            ])
          }
        />
        {cloak(rule.name, over, many, woman, (id) =>
          give(rule, [...under, ...(!id ? [] : !many ? [id] : pressed(over, id, partly))]),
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

  /** All clothes of a mod, to leave some of them out. */
  function closet(mod: ClothingMod) {
    if (clothes[mod.name] === null)
      return <p className="t-body muted">Nobody gets clothes of this mod.</p>
    const { kinds: old } = past
    // What was left out stays in its place, so that it can come back.
    const all = closets
      .get(mod.name)!
      .all.map((one) => (one.left && old[one.id] ? { ...one, kind: old[one.id] } : one))
    // One that has a kind is with the others of that kind.
    const over = alike(all.filter((one) => cloaks.ids.has(one.id) && !isPlaced(one, clothes)))
    return (
      <>
        <Part title="What it is">
          <Tiles
            label={`What ${title(mod)} is`}
            all={[
              {
                value: '',
                name: 'Automatic',
                picture: <Sign icon="suggested" />,
                about: gives(mod) || hasClothes(mod) ? 'As it is below' : 'Atrium is not sure',
              },
              ...kinds.map(([value, name]) => ({ value, name, picture: <Sign icon={value} /> })),
            ]}
            chosen={(kind) => kind === (clothes[mod.name] ?? '')}
            disabled={saving}
            press={(kind) => setMod(mod, (kind as Kind) || undefined)}
          />
        </Part>
        {kinds.map(([kind, name]) => {
          const own = alike(all.filter((one) => one.kind === kind && isPlaced(one, clothes)))
          return (
            own.length > 0 && (
              <Choices
                key={kind}
                title={name}
                about="Press one that nobody should wear."
                label={`${name} of ${title(mod)}`}
                find="Find clothes"
                many
                large
                all={own.map(({ all, name }) => {
                  const { id, left } = all[0]!
                  const n = new Set(all.flatMap(({ id }) => wearers.get(id) ?? [])).size
                  return {
                    value: id,
                    name,
                    about: left
                      ? 'Nobody wears it'
                      : stays(id)
                        ? 'Covers too little'
                        : n && !looking
                          ? `For ${people(n)}`
                          : undefined,
                    picture: <Picture of={id} icon={kind} pictures={pictures} />,
                    turn: turnOf(pictures, { of: id, name }),
                  }
                })}
                chosen={(id) => clothes[id] !== null && !stays(id)}
                disabled={saving}
                press={(id) => {
                  const { all } = own.find(({ all }) => all[0]!.id === id)!
                  if (stays(id)) return bring(all)
                  if (clothes[id] === null) return say(all, (id) => old[id])
                  for (const { id } of all) old[id] = clothes[id] ?? undefined
                  say(all, () => null)
                }}
              />
            )
          )
        })}
        {over.length > 0 && (
          <Part
            title="Cloaks"
            about="Nobody gets one by itself. Open a group or a person, choose their clothes, and then the cloak."
          >
            <ul className="tiles large">
              {over.map(({ name, all }) => (
                <li key={all[0]!.id}>
                  <Picture of={all[0]!.id} name={name} icon="cloak" pictures={pictures} />
                  <span className="t-strong name">{name}</span>
                </li>
              ))}
            </ul>
          </Part>
        )}
        {Object.keys(mod.unsorted ?? {}).map((why) => {
          const own = alike(
            all.filter(
              (one) => one.why === why && !cloaks.ids.has(one.id) && !isPlaced(one, clothes),
            ),
          )
          return (
            own.length > 0 && (
              <Part key={why} title="Not sure" about={`Nobody gets these: ${why}.`}>
                <ul className="tiles large">
                  {own.map(({ name, all }) => (
                    <li key={all[0]!.id}>
                      <Picture of={all[0]!.id} name={name} pictures={pictures} />
                      <span className="t-strong name">{name}</span>
                      <Select
                        label={`What ${name} is`}
                        value={all[0]!.left ? '' : (all[0]!.kind ?? '')}
                        all={[['', 'For nobody'], ...kinds]}
                        disabled={saving}
                        set={(kind) => say(all, () => (kind as Kind) || undefined)}
                      />
                    </li>
                  ))}
                </ul>
              </Part>
            )
          )
        })}
      </>
    )
  }

  function choices(rule: ClothingRule) {
    const usual = everyone.find(({ name }) => name === rule.name)
    const outfits = rule.outfits ?? []
    const { under, over } = parted(outfits)
    const picks = outfits.length > 0 || picking === rule.name
    const old = past
    const to = (now: ClothingRule) => setRules(rules.map((one) => (one === rule ? now : one)))
    const plain = () => {
      const { outfits: _, ...own } = rule
      const { mods, kinds } = outfits.length
        ? (old.plain[rule.name] ?? usual ?? { mods: [NEW], kinds: [] })
        : rule
      return { ...own, mods, kinds }
    }
    const pick = (ids: string[]) => {
      if (!outfits.length) old.plain[rule.name] = rule
      setPicking(rule.name)
      to(ids.length ? { ...rule, mods: [], kinds: [], outfits: ids } : plain())
    }
    const auto = !!usual && same(rule.kinds, usual.kinds)
    const from = outfits.length || rule.mods.includes(NEW) ? [...fresh] : []
    from.push(...mods.filter((mod) => rule.mods.includes(mod.name) && !from.includes(mod)))
    /** One picture says more than the name of a kind or a mod. */
    const like = (kinds: Kind[], mods: ClothingMod[]) => {
      const names = new Set(mods.map(({ name }) => name))
      const own = single.filter((one) => names.has(one.mod) && !stays(one.id))
      const kind = kinds.find((kind) => own.some((one) => one.kind === kind))
      const one = own.find((one) => (kinds.length ? kind && one.kind === kind : true))
      return <Picture of={one?.id} icon={kinds[0]} pictures={pictures} />
    }
    /** What automatic comes to if the mods do not have the first kind. */
    const next = usual?.kinds.find((kind) => from.some((mod) => kindsIn(mod)[kind]))
    const instead =
      next && next !== usual!.kinds[0]
        ? `${KINDS[next]}. These mods have no ${KINDS[usual!.kinds[0]!].toLowerCase()}`
        : undefined
    const wears: Tile[] = WEAR.filter(([kinds]) => !same(kinds, usual?.kinds)).map(
      ([kinds, name]) => {
        const n = from.reduce((n, mod) => n + (kindsIn(mod)[kinds[0]!] ?? 0), 0)
        return {
          value: kinds.join(),
          name,
          about: kinds.length ? count(n, 'outfit') : 'Armour stays armour, robes stay robes',
          picture: kinds.length ? like([kinds[0]!], from) : <Picture pictures={pictures} />,
          off: kinds.length && !n ? `None of these mods has ${name.toLowerCase()}` : undefined,
        }
      },
    )
    wears.push({
      value: PICK,
      name: 'Your pick',
      about: picked(outfits) || 'Choose them by picture',
      picture: <Picture of={outfits[0]} icon="hand" pictures={pictures} />,
      off: single.length ? undefined : 'No mod has clothes',
    })
    if (usual)
      wears.unshift({
        value: AUTOMATIC,
        name: 'Automatic',
        about: instead ?? wear(usual.kinds),
        picture: like(usual.kinds, from),
      })
    const fits = (mod: ClothingMod) => {
      const own = kindsIn(mod)
      return !rule.kinds.length || rule.kinds.some((kind) => own[kind])
    }
    const gone = rule.mods.filter((name) => name !== NEW && !mods.some((mod) => mod.name === name))
    const sources: Tile[] = [
      {
        value: NEW,
        name: 'All new clothes',
        about: count(fresh.length, 'mod'),
        picture: like(rule.kinds, fresh),
      },
      ...mods
        .filter((mod) => hasClothes(mod) || gives(mod))
        .sort((a, b) => +fits(b) - +fits(a))
        .map((mod) => ({
          value: mod.name,
          name: title(mod),
          about: has(kindsIn(mod), rule.kinds) || has(kindsIn(mod)),
          picture: like(fits(mod) ? rule.kinds : [], [mod]),
          off:
            clothes[mod.name] === null
              ? 'You turned it off in Your mods'
              : fits(mod)
                ? undefined
                : 'It has nothing of this kind',
        })),
      ...gone.map((name) => ({ value: name, name: title({ name }), about: 'Not in this profile' })),
    ]
    const press = (name: string) => {
      if (name === NEW || rule.mods.includes(NEW)) return change({ mods: [name] })
      const left = rule.mods.includes(name)
        ? rule.mods.filter((one) => one !== name)
        : [...rule.mods, name]
      change({ mods: left.length ? left : [NEW] })
    }
    const members = membersOf(rule.name)
    const not = members.flatMap((one) => ('why' in one ? [one] : []))
    // The program says a reason as of one person, so the number stands apart from it.
    const whys = [...new Set(not.map(({ why }) => why))].map(
      (why) => `${begin(why)}: ${people(not.filter((one) => one.why === why).length)}.`,
    )
    /** The program does not name those whose kind of clothes these mods do not have. */
    const missed = size(rule.name) - members.length - asPicked(rule.name)
    if (!picks && !rule.kinds.length && missed > 0)
      whys.push(
        `These mods have nothing of the kind that they wear now: ${people(missed)}.${from.some(gives) ? ' Choose a kind here, and they get it too.' : ''}`,
      )
    return (
      <>
        {troubles(rule)}
        {plan && !looking && whys.length > 0 && (
          <Part title="Who keeps their own clothes" about={whys.join(' ')} />
        )}
        <Part title="What they wear">
          <Tiles
            label={`Clothes for ${rule.name}`}
            all={wears}
            chosen={(value) => value === (picks ? PICK : auto ? AUTOMATIC : rule.kinds.join())}
            disabled={saving}
            press={(value) => {
              if (value === PICK) {
                const { [rule.name]: before } = old.outfits
                if (before && !picks) return pick(before)
                return setPicking(rule.name)
              }
              setPicking('')
              if (outfits.length) old.outfits[rule.name] = outfits
              const kinds =
                value === AUTOMATIC ? usual!.kinds : (value.split(',').filter(Boolean) as Kind[])
              to({ ...plain(), kinds })
            }}
          />
        </Part>
        {picks ? (
          <>
            {!outfits.length && (
              <p className="t-body muted">Choose one or more. Nothing changes before that.</p>
            )}
            {!under.length && over.length > 0 && (
              <p className="t-body">They keep the clothes of the game, with the cloak over them.</p>
            )}
            {under.length === 1 && rule.name === ARMIES && (
              <p className="t-body">
                The two armies never look the same. Choose one more, or one of them keeps its own
                clothes.
              </p>
            )}
            {under.length > 1 && rule.uniform && (
              <p className="t-body">
                {rule.name === ARMIES
                  ? 'All soldiers of one army wear the same, so each army gets one of these.'
                  : 'All guards of one hold wear the same, so each hold gets one of these.'}
              </p>
            )}
            <Pick
              label={`Outfits for ${rule.name}`}
              all={single}
              bare={bared}
              known={known}
              chosen={under}
              pictures={pictures}
              many
              disabled={saving}
              press={(id) => pick([...pressed(under, id, false), ...over])}
            />
            {cloak(rule.name, over, true, undefined, (id) =>
              pick([...under, ...(id ? pressed(over, id, false) : [])]),
            )}
          </>
        ) : (
          <Choices
            title="From these mods"
            about="Choose one or more."
            label={`Mods for ${rule.name}`}
            find="Find a mod"
            many
            all={sources}
            chosen={(name) => rule.mods.includes(name)}
            disabled={saving}
            press={press}
          />
        )}
      </>
    )
  }

  const found = query.trim().toLowerCase()
  const zero = !rules.length && !needed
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
              here={!found && (at === EVERYONE || at === BARE)}
              end={dressed && !looking ? dressed.toLocaleString('en-US') : undefined}
              go={() => go(EVERYONE)}
            />
            <RailLine
              name="Your mods"
              icon="mods"
              here={!found && at !== BARE && at.startsWith(MODS)}
              end={mods.length ? mods.length.toLocaleString('en-US') : undefined}
              go={() => go(MODS)}
            />
            {(personal.length > 0 || one) && (
              <div className="cats">
                {[...personal, ...(one && !theirs ? [one] : [])].map((rule) => (
                  <RailLine
                    key={rule.who.npcs![0]}
                    name={rule.name}
                    icon="person"
                    about={rule.outfits ? 'Your own choice' : undefined}
                    here={!found && !!one && (rule === one || rule === theirs)}
                    own={!!rule.outfits}
                    go={() => meet({ name: rule.name, ids: rule.who.npcs! })}
                  />
                ))}
              </div>
            )}
            <div className="cats">
              {groups.map(({ name }) => {
                const rule = rules.find((one) => one.name === name)
                return (
                  <RailLine
                    key={name}
                    name={name}
                    icon={signOf(name)}
                    about={
                      isOwn(rule) ? 'Your own choice' : rule ? undefined : 'They keep their clothes'
                    }
                    here={!found && at === name}
                    quiet={!rule}
                    own={isOwn(rule)}
                    end={size(name).toLocaleString('en-US')}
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
          {!found && mod && <Back to="your mods" go={() => go(MODS)} />}
          {!found && at === BARE && <Back to="everyone" go={() => go(EVERYONE)} />}
          <h2 className="t-strong">
            {found
              ? 'People'
              : (one?.name ??
                (mod
                  ? title(mod)
                  : at === BARE
                    ? 'Clothes that cover too little'
                    : at.startsWith(MODS)
                      ? 'Your mods'
                      : group?.name) ??
                'Everyone')}
          </h2>
          {!found && guest && (
            <Other
              name="Choose a look"
              n={knownAs(guest, those).size}
              go={open('looks', undefined, knownAs(guest, those))}
            />
          )}
          {!found && mod && turnMod(mod)}
          {!found && at === MODS && mods.length > FEW && (
            <Find text="Find a mod" value={wanted} set={setWanted} />
          )}
          {!found && !at.startsWith(MODS) && !one && (group || !zero) && (
            <Switch
              label={`New clothes for ${group?.name ?? 'everyone'}`}
              on={group ? !!rule : shared.length > 0}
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
            shared.length
              ? undefined
              : mods.length
                ? { name: 'Dress everyone', off: !fresh.length, go: dress }
                : { name: 'Browse mods', go: browse }
          }
        />
      }
    >
      <section className={'at-pane' + (mod && !found ? ' closet' : '')} key={found ? 'found' : at}>
        {found ? (
          <Everybody
            lines={lines(everybody, true)}
            query={found}
            none={
              plan
                ? 'No adult in the groups that are on has this name.'
                : 'Dress everyone first. Then you find people here.'
            }
            {...persons}
          />
        ) : one ? (
          own(one)
        ) : mod ? (
          closet(mod)
        ) : at === BARE ? (
          revealing.length ? (
            <Choices
              title="Press one to allow it anyway"
              label="Clothes that cover too little"
              find="Find clothes"
              many
              large
              all={revealing.map(({ all: [one], name }) => {
                const { men, women } = bare.get(one!.id) ?? {}
                return {
                  value: one!.id,
                  name,
                  about: men === women ? undefined : men ? 'Only on men' : 'Only on women',
                  picture: <Picture of={one!.id} pictures={pictures} />,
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
        ) : at.startsWith(MODS) ? (
          <ul className="at-facts mods" aria-label="Clothes of your mods">
            {named.map((mod) => (
              <li key={mod.name}>
                <Picture
                  of={Object.values({ ...mod.clothes, ...mod.unsorted })[0]?.[0]?.id}
                  pictures={pictures}
                />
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
            {!named.length && (
              <li>
                <span className="t-body muted">
                  {mods.length ? 'No mod has this name.' : 'No mod in this profile has clothes.'}
                </span>
              </li>
            )}
          </ul>
        ) : group ? (
          rule ? (
            <>
              {choices(rule)}
              <Part title="People" aside={getting(rule.name)}>
                <Everybody lines={lines(membersOf(rule.name), false)} query="" {...persons} />
              </Part>
            </>
          ) : chosenIn(group.name).length ? (
            <>
              <p className="t-body muted">
                They wear their own clothes from the game. Those below have a choice of their own.
              </p>
              <Part title="People">
                <Everybody lines={lines(chosenIn(group.name), false)} query="" {...persons} />
              </Part>
            </>
          ) : (
            <p className="t-body muted">They wear their own clothes from the game.</p>
          )
        ) : (
          <>
            {(plan?.problems.length ?? 0) > 0 && (
              <Part title="Good to know">
                <ul className="at-facts">
                  {plan!.problems.map((text) => (
                    <li key={text} className="t-body">
                      {text.replace(/^Rule "(.*?)": /, '$1: ')}
                    </li>
                  ))}
                </ul>
              </Part>
            )}
            {zero && (
              <p className="t-body">
                Atrium can give each group what suits them. Children and people with clothes of
                their own, such as quest characters, stay as they are.
              </p>
            )}
            {played && !zero && <LastGame played={played} got="new clothes" />}
            {!shared.length && personal.length > 0 && (
              <Part
                title={`${list(personal.map(({ name }) => name))} ${personal.length === 1 ? 'keeps' : 'keep'} what you chose`}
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
            {(!zero || is.people.followers) && (
              <Part
                title="Followers"
                about="If this is on, they take off what you gave them each time the game starts. It also counts in NPC looks."
                aside={
                  <Switch
                    label="New clothes for followers"
                    on={is.people.followers}
                    disabled={saving}
                    set={followersToo}
                  />
                }
              />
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
                {plan && revealing.length > 0 && !looking && (
                  <button className="at-link t-body" onClick={() => go(BARE)}>
                    {away
                      ? `${count(away, 'outfit stays', 'outfits stay')} away`
                      : 'All of them may be worn'}
                  </button>
                )}
              </Part>
            )}
            <Part
              title="Groups"
              aside={
                shared.length > 0 &&
                usual.some((one) => !shared.some(({ name }) => name === one.name)) && (
                  <button className="at-btn t-small" disabled={saving} onClick={dress}>
                    Dress the others too
                  </button>
                )
              }
            >
              <ul className="at-facts groups">
                {groups.map((group) => {
                  const rule = shared.find(({ name }) => name === group.name)
                  const now = zero ? group : rule
                  const { mods } = now ?? { mods: [NEW] }
                  const own = now?.outfits
                  return (
                    <li key={group.name}>
                      <button className="at-link t-body" onClick={() => go(group.name)}>
                        {group.name}
                      </button>
                      <span className="t-small muted">
                        {!own && now && <Icon name={now.kinds[0] ?? 'clothing'} />}
                        {own
                          ? `Your pick, ${picked(own)}`
                          : now
                            ? wear(now.kinds)
                            : 'Their own clothes'}
                        {!own &&
                          !mods.includes(NEW) &&
                          ` from ${several(mods.map((name) => title(is.mods.find((mod) => mod.name === name) ?? { name })))}`}
                      </span>
                      {rule && getting(group.name)}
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

  /** "8 fine clothes, 4 robes. Not sure about 3: nothing says if it is fine or simple." */
  function about(mod: ClothingMod) {
    const left = closets.get(mod.name)!.all.filter((one) => !one.kind && !one.left)
    const over = alike(left.filter(({ id }) => cloaks.ids.has(id))).length
    const own = left.filter(({ id }) => !cloaks.ids.has(id))
    const all = [has(kindsIn(mod)), over ? count(over, 'cloak') : ''].filter(Boolean).join(', ')
    const odd = Object.entries(mod.unsure).flatMap(([why, n]) => {
      const left = mod.unsorted ? alike(own.filter((one) => one.why === why)).length : n
      return !left
        ? []
        : why === FINE_OR_SIMPLE
          ? [
              `Not sure if ${left} ${left === 1 ? 'is' : 'are'} fine or simple. Say it, and people get ${left === 1 ? 'it' : 'them'}.`,
            ]
          : [`Not sure about ${left}: ${why}.`]
    })
    if (!odd.length && !mod.worn) return all
    const texts = all ? [all + '.', ...odd] : odd
    return [...texts, ...(mod.worn ? [`${people(mod.worn)} may wear it already.`] : [])].join(' ')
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

/** Those who get something come first, by their groups. Whoever never changes stays in their place. */
function inOrder({ plan, everyone, people }: Answer) {
  const place = new Map(everyone.map(({ name }, i) => [name, i]))
  const never = new Set(people.never)
  const [stay, others] = [true, false].map((is) =>
    (plan?.not ?? []).filter(({ id }) => never.has(id) === is),
  )
  const first = [...(plan?.npcs ?? []), ...stay!].sort(
    (a, b) =>
      (place.get(a.rule) ?? -1) - (place.get(b.rule) ?? -1) ||
      a.name.localeCompare(b.name) ||
      a.id.localeCompare(b.id),
  )
  return [...first, ...others!]
}

/** What a mod has of each kind, with what the user says about it. */
function kindsOf(
  mod: ClothingMod,
  all: ReturnType<typeof sorted>,
  clothes: ClothingRules['clothes'],
): ClothingMod['kinds'] {
  const whole = clothes[mod.name]
  if (whole === null) return {}
  if (!mod.clothes && !whole) return mod.kinds
  if (!mod.clothes && whole) {
    const some = [...Object.values(mod.kinds), ...Object.values(mod.unsure)]
    return { [whole]: some.reduce((sum, n) => sum + n, 0) }
  }
  const of = (kind: Kind) => alike(all.filter((one) => one.kind === kind && !one.left)).length
  return Object.fromEntries(kinds.map(([kind]) => [kind, of(kind)]).filter(([, n]) => n))
}

const SINGLE: Partial<Record<Kind, string>> = {
  robes: 'robe',
  fine: 'fine outfit',
  simple: 'simple outfit',
}
/** "8 fine clothes, 1 robe", or only of the kinds that count. */
const has = (own: ClothingMod['kinds'], only: Kind[] = []) =>
  kinds
    .filter(([kind]) => !only.length || only.includes(kind))
    .flatMap(([kind, text]) =>
      own[kind] ? [count(own[kind], SINGLE[kind] ?? text.toLowerCase(), text.toLowerCase())] : [],
    )
    .join(', ')
