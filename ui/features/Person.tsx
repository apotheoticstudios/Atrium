import { useEffect, useRef, useState, type ReactNode } from 'react'
import type { Card, People as Choices, Person, Reason, Said, Tag, TagNames, Tags } from '../people'
import { Arrow, type IconName } from '../icons'
import { Find, Part, Select } from './Bench'
import { Track } from './Downloads'
import { people, same, type Mirror, type Wardrobe } from './dress'
import { failure } from './failure'
import { nameOf, Picture, type Pictures } from './Garments'
import { hint } from './Hint'
import type { LooksPlayed } from '../looks'
import { isFound, list, moment } from './words'

/** How many lines there are at first. */
const MOST = 100
/** How many different things a card names. */
const FEW = 12
/** Without `tagPeople` nobody can say there what somebody is. */
type Craft = Pick<Wardrobe | Mirror, 'saving' | 'neverChange' | 'person'> & {
  tagPeople?: Wardrobe['tagPeople']
  is: { needed: boolean; people: Choices }
}
/** What one person is called who has a tag, if it is not the ID of it. */
const ONE_WITH: Record<string, string> = {
  hostler: 'Stable hand',
  alikr: "Alik'r",
  reach: 'From the Reach',
  'dark-elf': 'Dark Elf',
  'high-elf': 'High Elf',
  'wood-elf': 'Wood Elf',
  'snow-elf': 'Snow Elf',
  magic: 'Fights with magic',
  bow: 'Archer',
  stealth: 'Sneaks',
  heavy: 'Heavy armor',
  light: 'Light armor',
}
export const tagged = (id: string) => ONE_WITH[id] ?? begin(id.replace('-', ' '))

/** One thing that somebody gets, with the ID that a picture is of. If it has several pieces, `parts`
 * says what they are, such as "Shoes: Fur Boots". */
export type Thing = { name: string; of: string; parts?: string[] }
/** The game makes several people of some, and those can get one of `things` that are not the first.
 * `more` starts with `OWN` if they have a rule of their own. */
export type Line = [one: Person, name: string, more: string, things?: Thing[]]
export const OWN = 'Own choice: '
/** Everybody with one name in the list, whether they are all women or men, and how many they are. */
export type Chosen = { name: string; ids: string[]; woman?: boolean | null; size?: number }
/** What a button does that opens the window of another tool, maybe at one place or person. */
export type Open = (kind: string, at?: string, who?: Chosen) => (() => void) | undefined
/** How many people the page is about, and the button that opens them in the other window for people. */
export const Other = ({ name, n = 1, go }: { name: string; n?: number; go?: () => void }) => (
  <div className="every">
    {n > 1 && <span className="t-small muted">{people(n)}</span>}
    {go && (
      <button className="at-btn t-small" onClick={go}>
        {name}
      </button>
    )}
  </div>
)
/** What was saved before. Atrium keeps it by itself. */
export function Earlier<Rules>({
  all,
  now,
  about,
  disabled,
  use,
}: {
  all: { at: number; rules: Rules }[]
  /** What there is already. */
  now: (Rules | null)[]
  /** What is in one of them, in a few words. */
  about: (rules: Rules) => string
  disabled: boolean
  use: (rules: Rules) => void
}) {
  const others = all.filter(({ rules }) => !now.some((one) => same(one, rules)))
  if (!others.length) return null
  return (
    <Part
      title="Earlier lists"
      about="The last ten that you saved, in any profile. Take one back and look at it. It counts once you save."
    >
      <ul className="at-facts earlier">
        {others.map(({ at, rules }) => (
          <li key={at}>
            <span className="t-body">{moment(at)}</span>
            <span className="t-small muted">{about(rules)}</span>
            <button
              className="at-btn t-small"
              aria-label={`Take back the list of ${moment(at)}`}
              disabled={disabled}
              onClick={() => use(rules)}
            >
              Take back
            </button>
          </li>
        ))}
      </ul>
    </Part>
  )
}
/** What a tool for people did in the last game. */
export const LastGame = ({
  played,
  got,
  children,
}: {
  played: LooksPlayed
  got: string
  children?: ReactNode
}) => (
  <Part
    title="In your last game"
    aside={<span className="t-small muted">{moment(played.at)}</span>}
    about={[
      ...(played.people
        ? [
            // Those are the names of all of them if there are as many.
            played.such_as.length === played.people
              ? `${list(played.such_as)} near you had ${got}`
              : `${people(played.people)} near you had ${got}` +
                (played.such_as.length ? `, such as ${list(played.such_as)}` : ''),
          ]
        : []),
      ...played.notes,
      '',
    ]
      .join('. ')
      .trim()}
  >
    {played.problems.length > 0 && (
      <ul className="at-facts problems">
        {played.problems.map((problem) => (
          <li key={problem}>
            <span className="t-body">{problem.replace(/\.?$/, '.')}</span>
          </li>
        ))}
      </ul>
    )}
    {children}
  </Part>
)
/** The symbol of each group that the programs know. */
const SIGNS: Record<string, IconName> = {
  'Jarls and stewards': 'crown',
  Housecarls: 'axe',
  Mages: 'magic',
  Priests: 'sun',
  Guards: 'shield',
  Soldiers: 'swords',
  Thalmor: 'wings',
  Companions: 'wolf',
  'Thieves Guild': 'lock',
  'Dark Brotherhood': 'hood',
  'Vampire hunters and Silver Hand': 'crossbow',
  Vampires: 'bat',
  'Warlocks and necromancers': 'skull',
  Forsworn: 'antlers',
  Bandits: 'dagger',
  Beggars: 'bowl',
  'Shopkeepers, innkeepers and bards': 'mug',
  'Farmers and workers': 'pitchfork',
  Townspeople: 'house',
}
export const signOf = (group: string) => SIGNS[group] ?? 'people'
/** What the place of one person starts with. No group has a name like that. */
export const ONE = '\n'
type Rule = { name: string; who: { groups?: string[]; npcs?: string[] }; except?: object }
/** The rule that is about one of these people. */
export const ruleOf = <One extends Rule>(rules: One[], ids: string[]) =>
  rules.find(({ who }) => who.npcs?.some((id) => ids.includes(id)))
/** Whom a page is about. If some of these people have a rule, the page changes it for all. */
export function together(rules: Rule[], who: Chosen): Chosen {
  const rule = ruleOf(rules, who.ids)
  if (!rule) return who
  return { ...who, name: rule.name, ids: [...new Set([...rule.who.npcs!, ...who.ids])] }
}
/** Changes the rule of the people in `now`, who are in no other one then. A new one comes before
 * all others, where it counts. Without `give` they get what others get. */
export function put<One extends Rule>(rules: One[], now: One, give: boolean, taken: string[]) {
  const ids = now.who.npcs!
  const at = Math.max(0, rules.indexOf(ruleOf(rules, ids)!))
  const others = rules.flatMap((one) => {
    const npcs = one.who.npcs?.filter((id) => !ids.includes(id))
    return !npcs ? [one] : npcs.length ? [{ ...one, who: { npcs } }] : []
  })
  if (!give) return others
  // The programs refuse a name that is there twice, or with a space around it.
  const names = new Set([...others.map(({ name }) => name), ...taken])
  const plain = now.name.trim()
  let name = plain
  for (let n = 2; names.has(name); n++) name = `${plain} (${n})`
  return [...others.slice(0, at), { ...now, name }, ...others.slice(at)]
}
/** The rules of `old` that can come back, since nobody of them has another one in `now`. */
export const rest = <One extends Rule>(old: One[], now: Rule[]) => {
  const ids = new Set(now.flatMap(({ who }) => who.npcs ?? []))
  return old.filter(({ who }) => !who.npcs!.some((id) => ids.has(id)))
}
/** An innkeeper is also one of the townspeople. Only the first group counts, also if it has no
 * rule, so each rule leaves out the groups before its own. */
export const apart = <One extends Rule>(rules: One[], groups: { name: string }[]) =>
  rules.map((rule) => {
    const at = groups.findIndex(({ name }) => name === rule.who.groups?.[0])
    if (at < 1) return rule
    const before = groups.slice(0, at).map(({ name }) => name)
    return { ...rule, except: { ...rule.except, groups: before } }
  })
/** A comma can be part of one of these. */
const few = (names: string[]) =>
  (names.length > 3 ? [...names.slice(0, 2), `${names.length - 2} more`] : names).join(
    names.some((name) => name.includes(', ')) ? '; ' : ', ',
  )
/** What several people of one line get, or several mods. */
export const several = (names: string[]) =>
  names.some((name) => name.includes(', ')) ? few(names) : list(names)
/** The people of a page as the program knows them now, or else as they were found. */
export const knownAs = (who: Chosen, now: Person[]): Chosen =>
  now.length ? { ...who, woman: sexOf(now), size: sizeOf(now) } : who
/** One of several choices is on or off after a press. It stays on if some did not have it yet. */
export const pressed = (own: string[], value: string, partly: boolean) =>
  !own.includes(value) ? [...own, value] : partly ? own : own.filter((one) => one !== value)
/** If only some of these people have the rule, the first press gives what it has to all of them. */
export const Partly = ({ rule, all }: { rule?: Rule; all: Person[] }) => {
  const [size, own] = [all, all.filter(({ id }) => rule?.who.npcs!.includes(id))].map(sizeOf)
  return (
    rule &&
    own! < size! && (
      <Part
        title={`Only for ${own} of ${people(size!)}`}
        about="The others do not have this choice yet. Press it to give it to all of them."
      />
    )
  )
}
/** Those who share the choice of one person, with a search for more. */
export function Others({
  rule,
  all,
  disabled,
  set,
}: {
  rule: Rule
  /** Everybody in this profile. */
  all: Person[]
  disabled: boolean
  /** What the choice is called now, and whom it is about. */
  set: (who: Chosen) => void
}) {
  const [query, setQuery] = useState('')
  const ids = rule.who.npcs!
  const own = new Set(ids)
  const [mine, more] = [true, false].map((is) =>
    all.filter((one) => [one.id, ...one.other_records].some((id) => own.has(id)) === is),
  )
  const sharing = search(mine!, '')
  // The first one stays the first.
  const at = ({ ids: some }: Chosen) => ids.findIndex((id) => some.includes(id))
  sharing.sort((a, b) => at(a) - at(b))
  const wanted = query.trim().toLowerCase()
  const found = wanted ? search(more!, wanted) : []
  const now = (some: Chosen[], ids: string[]) => {
    const [first, ...others] = some.map(({ name }) => name)
    const name =
      others.length > 1 ? `${first} and ${others.length} others` : list([first!, ...others])
    set({ name, ids })
  }
  const line = (one: Chosen, act: string, go: () => void) => (
    <li key={one.ids[0]}>
      <span className="t-body">{one.name}</span>
      <span className="t-small muted">{one.size! > 1 && people(one.size!)}</span>
      <button
        className="at-btn t-small"
        aria-label={`${act}: ${one.name}`}
        disabled={disabled}
        onClick={(e) => {
          // This button goes away, and the next person comes from there.
          e.currentTarget.closest('.part')!.querySelector('input')!.focus()
          go()
        }}
      >
        {act}
      </button>
    </li>
  )
  return (
    <Part
      title="The same for others"
      aside={<Find text="Add a person" value={query} set={setQuery} />}
      about={
        wanted && !found.length
          ? 'Nobody else has this name.'
          : found.length > FEW
            ? `The first ${FEW} of ${found.length.toLocaleString('en-US')}. Type more of the name.`
            : undefined
      }
    >
      {found.length > 0 ? (
        <ul className="at-facts others" aria-label="People to add">
          {found.slice(0, FEW).map((one) =>
            line(one, 'Add', () => {
              setQuery('')
              now([...sharing, one], [...ids, ...one.ids])
            }),
          )}
        </ul>
      ) : (
        !wanted &&
        sharing.length > 1 && (
          <ul className="at-facts others" aria-label="Who shares it">
            {sharing.map((one) =>
              line(one, 'Take out', () =>
                now(
                  sharing.filter((other) => other !== one),
                  ids.filter((id) => !one.ids.includes(id)),
                ),
              ),
            )}
          </ul>
        )
      )}
    </Part>
  )
}
/** Whether they are all women or all men, if that is known. */
export const sexOf = (all: Person[]) =>
  all.every(({ woman }) => woman === all[0]!.woman) ? all[0]?.woman : undefined

/** All with one name, such as bandits, are one line, because a press counts for all of them. */
function named(lines: Line[], query: string) {
  const all = new Map<string, Line[]>()
  for (const line of lines) {
    const same = all.get(line[1])
    if (same) same.push(line)
    else all.set(line[1], [line])
  }
  const wanted = query.trim()
  const words = ([{ tags = [] }, name, more, things = []]: Line) =>
    [name, more, ...tags.map(tagged), ...things.flatMap(({ parts = [] }) => parts)].join(' ')
  return [...all].filter(([, all]) => all.some((line) => isFound(words(line), wanted)))
}
/** Those whom a search finds: single people, and those who share their name with others. */
export function parted(lines: Line[], query: string) {
  const all = named(lines, query).map(([, all]) => all)
  const isOne = (all: Line[]) => sizeOf(all.map(([one]) => one)) === 1
  return { single: all.filter(isOne).flat(), crowds: all.filter((one) => !isOne(one)).flat() }
}

/** The people of a page, with a search of their own. */
export function People({
  title = 'People',
  aside,
  ...more
}: { title?: string; aside?: ReactNode } & Omit<Parameters<typeof Everybody>[0], 'query'>) {
  const [query, setQuery] = useState('')
  return (
    <Part
      title={title}
      aside={
        <>
          {aside}
          {more.lines.length > FEW && <Find text="Find a person" value={query} set={setQuery} />}
        </>
      }
    >
      <Everybody {...more} query={query} />
    </Part>
  )
}

/**
 * A long list of people. A press on a name says who decides how they look.
 * Those with the same name, such as bandits, are one line, and a press says what they get.
 */
export function Everybody({
  lines,
  query,
  none = 'Nobody has this name.',
  pictures,
  give,
  other,
  show,
  names,
  craft: { is, saving, neverChange, tagPeople, person },
}: {
  lines: Line[]
  query: string
  /** What it says if the search finds nobody. */
  none?: string
  /** Of what they get. */
  pictures?: Pictures
  /** The button that chooses something for these people alone. */
  give?: { name: string; go: (who: Chosen) => void }
  /** Gives one person something else, if there is more for them. */
  other?: { is: (id: string) => boolean; go: (ids: string[]) => void }
  /** Where a thing with this name can be changed for everybody. */
  show?: { is: (name: string) => boolean; go: (name: string) => void }
  /** All that people can be. */
  names?: TagNames
  craft: Craft
}) {
  const [card, setCard] = useState<{ id: string; is?: Card; error?: string }>()
  const found = named(lines, query)
  // Another search starts at the top again.
  const at = query + lines.length
  const [long, setLong] = useState({ at, most: MOST })
  const most = long.at === at ? long.most : MOST
  /** Whose card shows all that they get. */
  const [whole, setWhole] = useState('')
  const never = new Set(is.people.never)
  const link = (name: string | undefined, text = name) =>
    name && show?.is(name) ? (
      <button className="at-link" {...hint('Find it in All clothes')} onClick={() => show.go(name)}>
        {text}
      </button>
    ) : (
      text
    )
  async function open(id: string) {
    const next = { id }
    setCard(next)
    const done = await person(id).then(
      (is) => ({ id, is }),
      (err) => ({ id, error: failure(err).message }),
    )
    // Somebody else can be open by now.
    setCard((now) => (now === next ? done : now))
  }
  // After a save, somebody else can decide it.
  const answer = useRef(is)
  useEffect(() => {
    if (answer.current === is) return
    answer.current = is
    if (!card?.is) return
    void person(card.id).then(
      (is) => setCard((now) => (now === card ? { id: card.id, is } : now)),
      () => {},
    )
  }, [is])
  if (!lines.length && !query) return null
  return (
    <>
      {found.length > 0 && (
        <ul className="at-facts people" aria-label="People">
          {found.slice(0, most).map(([name, all]) => {
            const [one] = all[0]!
            const size = sizeOf(all.map(([one]) => one))
            const many = size > 1
            const own = all.some(([{ id }]) => id === card?.id) ? card : undefined
            const stays = all.every(([{ id }]) => never.has(id))
            const text = stays ? 'Can change again' : 'Never change'
            const gets = often(all)
            const some = whole === name ? gets : gets.slice(0, FEW)
            const woman = sexOf(all.map(([one]) => one))
            const [, , more, things = []] = all[0]!
            const shown = many || things.length > (pictures ? 0 : 1)
            // What all of them are.
            const [tags, ...others] = all.map(([{ tags = [] }]) => tags)
            const shared = tags!.filter((tag) => others.every((some) => some.includes(tag)))
            const choices = names ?? own?.is?.clothes?.all_tags
            const said = ids(all).flatMap((id) => is.people.tags?.[id] ?? [])[0]
            return (
              <li key={name}>
                <button
                  className="at-link t-body"
                  aria-expanded={!!own}
                  disabled={saving}
                  onClick={() =>
                    own ? setCard(undefined) : many ? setCard({ id: one.id }) : void open(one.id)
                  }
                >
                  <Arrow />
                  <span>{name}</span>
                </button>
                <span className="t-small muted">
                  {many || things.length < 2
                    ? inShort(all, gets)
                    : (more.startsWith(OWN)
                        ? 'Own choice, one of these: '
                        : 'One of these, by your list: ') + few(things.map(({ name }) => name))}
                </span>
                {shared.length > 0 && (
                  <span className="tags t-small muted">{shared.map(tagged).join(' · ')}</span>
                )}
                {(stays || many) && (
                  <span className={'t-small' + (stays ? '' : ' muted')}>
                    {stays ? 'Never change' + (many ? '' : 's') : people(size)}
                  </span>
                )}
                {own && (
                  <div className="card t-small" role="group" aria-label={`About ${one.name}`}>
                    {many ? null : own.is ? (
                      <dl>
                        {about(own.is).map(([what, text], i) => (
                          <div key={i}>
                            <dt className="muted">{what}</dt>
                            <dd>{text}</dd>
                          </div>
                        ))}
                      </dl>
                    ) : (
                      <>
                        <p role="status">{own.error ?? 'Looking at who decides it'}</p>
                        {!own.error && <Track name="Progress" at={undefined} />}
                      </>
                    )}
                    {choices && tagPeople && !own.error && (many || own.is) && (
                      <Known
                        name={one.name}
                        names={choices}
                        found={own.is?.clothes?.tags ?? shared}
                        said={said}
                        disabled={saving}
                        set={(said) => tagPeople(ids(all), said)}
                      />
                    )}
                    <div className="row">
                      {other?.is(one.id) && !many && !stays && !own.error && (
                        <button
                          className="at-btn t-small"
                          aria-label={`Not this one: ${one.name}`}
                          disabled={saving}
                          {...hint('They get the next one that fits')}
                          onClick={() => other.go(ids(all))}
                        >
                          Not this one
                        </button>
                      )}
                      {give && !stays && !own.error && (
                        <button
                          className="at-btn t-small"
                          aria-label={`${give.name}: ${one.name}`}
                          disabled={saving}
                          onClick={() => give.go({ name: one.name, ids: ids(all), woman, size })}
                        >
                          {give.name}
                        </button>
                      )}
                      {!own.error && (
                        <button
                          className="at-btn t-small"
                          aria-label={`${text}: ${one.name}`}
                          disabled={saving}
                          {...hint('In NPC clothing and in NPC looks')}
                          onClick={() => neverChange(ids(all), !stays)}
                        >
                          {text}
                        </button>
                      )}
                    </div>
                    {own.is && is.needed && (
                      <p className="muted">
                        {shown
                          ? 'This is how it is now. After you save:'
                          : 'This is how it is now. New changes show here after you save.'}
                      </p>
                    )}
                    {shown && (
                      <ul className={'gets' + (pictures ? ' tiles large' : '')}>
                        {some.map(({ name, thing, woman, size }) => (
                          <li key={name + thing?.of}>
                            {pictures && (
                              <Picture
                                of={thing?.of}
                                name={thing?.name ?? name}
                                woman={woman}
                                pictures={pictures}
                              />
                            )}
                            <span className="name">
                              {thing?.parts
                                ? thing.name
                                : link(thing?.name, many ? name : name.replace(OWN, ''))}
                            </span>
                            {thing?.parts && (
                              <span className="muted">
                                {thing.parts.map((part) => {
                                  const at = part.indexOf(': ') + 2
                                  return (
                                    <span key={part}>
                                      {part.slice(0, at)}
                                      {link(part.slice(at))}
                                    </span>
                                  )
                                })}
                              </span>
                            )}
                            {(many || things.length > 1) && (
                              <span className="muted">
                                {!size ? 'Some of them' : many ? people(size) : 'Many of them'}
                              </span>
                            )}
                          </li>
                        ))}
                      </ul>
                    )}
                    {shown && gets.length > some.length && (
                      <button className="at-btn t-small" onClick={() => setWhole(name)}>
                        Show all {gets.length.toLocaleString('en-US')}
                      </button>
                    )}
                  </div>
                )}
              </li>
            )
          })}
        </ul>
      )}
      <p className="t-small muted" aria-live="polite">
        {!found.length && none}
      </p>
      <ShowMore left={found.length - most} go={() => setLong({ at, most: most * 2 })} />
    </>
  )
}

/** How many people have each tag. */
export function byTags(everybody: Person[]) {
  const all = new Map<string, Person[]>()
  for (const one of everybody)
    for (const tag of one.tags ?? []) {
      const same = all.get(tag)
      if (same) same.push(one)
      else all.set(tag, [one])
    }
  return new Map([...all].map(([tag, all]) => [tag, sizeOf(all)]))
}
const TAGS = {
  ...{ work: 'Work', role: 'Role', being: 'What they are' },
  ...{ standing: 'Standing', origin: 'Where they are from' },
  ...{ fights: 'How they fight', age: 'Age' },
}
/** Everybody, or only those with one tag, such as all cooks. */
export const ByTag = ({
  names,
  sizes,
  value,
  set,
}: {
  names: TagNames
  sizes: Map<string, number>
  value: string
  set: (tag: string) => void
}) => (
  <select
    className="t-small"
    aria-label="Which people"
    value={value}
    onChange={(e) => set(e.currentTarget.value)}
  >
    <option value="">Everybody</option>
    {(Object.keys(TAGS) as (keyof typeof TAGS)[]).map((part) => (
      <optgroup key={part} label={TAGS[part]}>
        {names[part]
          .filter(([id]) => sizes.has(id) || id === value)
          .map(([id, name]) => (
            <option key={id} value={id}>
              {name} ({(sizes.get(id) ?? 0).toLocaleString('en-US')})
            </option>
          ))}
      </optgroup>
    ))}
  </select>
)

/** What somebody is and why, and what the user can say better. It counts in both tools. */
function Known({
  name,
  names,
  found,
  said = {},
  disabled,
  set,
}: {
  name: string
  names: TagNames
  /** For several people it is only what all of them are. */
  found: Tags | string[]
  said?: Said
  disabled: boolean
  set: (said: Said) => void
}) {
  const own = Array.isArray(found) ? undefined : found
  const tags = own
    ? { work: own.work, standing: [own.standing] }
    : { work: pick(names.work), standing: pick(names.standing) }
  function pick(some: [string, string][]): Tag[] {
    return some.flatMap(([id]) => ((found as string[]).includes(id) ? [{ id, why: '' }] : []))
  }
  const why = ({ id, why }: Tag) => `${tagged(id)}, ${why}`
  const choose = (what: keyof Said, title: string, none: [string, string][]) => {
    const { [what]: now, ...others } = said
    const all = tags[what]
    const auto = all.map(({ id }) => tagged(id)).join(', ')
    const choices = names[what].map(([id]): [string, string] => [id, tagged(id)])
    return (
      <div>
        <dt className="muted">{title}</dt>
        <dd>
          <Select
            label={`${title} of ${name}`}
            value={now ?? ''}
            all={[
              ['', now || !auto ? 'Automatic' : `Automatic: ${auto}`],
              ...none,
              ...choices.sort(([, a], [, b]) => a.localeCompare(b)),
            ]}
            disabled={disabled}
            set={(id) => set(id ? { ...others, [what]: id } : others)}
          />
          <span className="muted">
            {now
              ? 'You chose it'
              : own &&
                (all.map(all.length > 1 ? why : ({ why }) => begin(why)).join('. ') || NO_WORK)}
          </span>
        </dd>
      </div>
    )
  }
  const more: [string, Tag?][] = [
    ['They are', own?.being],
    ...(own?.role ?? []).map((tag): [string, Tag] => ['Role', tag]),
    ['From', own?.origin],
    ['Fights', own?.fights],
    ['Age', own?.old],
  ]
  return (
    <dl className="known">
      {choose('work', 'Work', [['none', 'No special work']])}
      {choose('standing', 'Standing', [])}
      {more.map(
        ([title, tag]) =>
          tag && (
            <div key={tag.id}>
              <dt className="muted">{title}</dt>
              <dd>{why(tag)}</dd>
            </div>
          ),
      )}
    </dl>
  )
}
const NO_WORK = 'Nothing says what they do'

/** The button below a list that goes on. */
export const ShowMore = ({ left, go }: { left: number; go: () => void }) =>
  left > 0 && (
    <button className="at-btn t-small more" onClick={go}>
      Show more ({left.toLocaleString('en-US')})
    </button>
  )

/** The same for all records of one person. Ulfric has one for each place where he is. */
const whose = ({ id, other_records }: Person) => [id, ...other_records].sort()[0]
/** How many people these are. */
export const sizeOf = (all: Person[]) => new Set(all.map(whose)).size
/** How many people have a choice of their own. Several can share one. */
export function ownOnes(rules: { who: { npcs?: string[] } }[], all: Person[]) {
  const ids = new Set(rules.flatMap(({ who }) => who.npcs ?? []))
  return sizeOf(all.filter(({ id }) => ids.has(id)))
}

const ids = (all: Line[]) => all.flatMap(([{ id, other_records }]) => [id, ...other_records])
/** All people whose name has these words in it, by their names. Those that begin with it come first. */
export function search(all: Person[], query: string): Chosen[] {
  const found = new Map<string, Person[]>()
  for (const one of all)
    if (isFound(one.name, query)) {
      const same = found.get(one.name)
      if (same) same.push(one)
      else found.set(one.name, [one])
    }
  const later = (name: string) => +!name.toLowerCase().startsWith(query)
  return [...found]
    .sort(([a], [b]) => later(a) - later(b) || a.localeCompare(b, 'en', { numeric: true }))
    .map(([name, all]) => ({
      name,
      ids: all.flatMap(({ id, other_records }) => [id, ...other_records]),
      woman: sexOf(all),
      size: sizeOf(all),
    }))
}

/** What they get, each once, with how many surely get it. The most common one comes first. */
function often(all: Line[]) {
  type One = { name: string; thing?: Thing; woman: Person['woman']; size: number }
  const found = new Map<string, One>()
  const add = (name: string, { woman }: Person, size: number, thing?: Thing) => {
    const key = [name, ...(thing?.parts ?? [])].join('\n')
    const same = found.get(key)
    if (same) same.size += size
    else found.set(key, { name, thing, woman, size })
  }
  for (const [one, , more, things = []] of all) {
    const own = more.startsWith(OWN) ? OWN : ''
    add(more, one, 1, things[0])
    for (const thing of things.slice(1)) add(own + thing.name, one, 0, thing)
  }
  return [...found.values()].sort((a, b) => b.size - a.size)
}

/** The same in one line, which only counts those who get nothing. */
function inShort(all: Line[], gets: ReturnType<typeof often>) {
  const names = (some: typeof gets) => several([...new Set(some.map(({ name }) => name))])
  const [some, none] = [true, false].map((is) => gets.filter(({ thing }) => !!thing === is))
  if (!some!.length || !none!.length) return names(gets)
  const stay = sizeOf(all.flatMap(([one, , , things]) => (things?.length ? [] : [one])))
  return `${names(some!)}. ${people(stay)} ${stay === 1 ? 'keeps' : 'keep'} their clothes`
}

/** What the program says if no choice is about somebody. */
export const NOBODY = 'no rule that fits has one'
/** Who decides what, with the one that counts most first. */
function about({ clothes, look }: Card) {
  const lines: [what: string, text: string][] = []
  if (clothes) {
    lines.push(['Clothes', clothes.day.map(reason).join('. Else ') || 'None'])
    if (clothes.night.length) lines.push(['In bed', clothes.night.map(reason).join('. Else ')])
    for (const piece of clothes.pieces) lines.push(['Also', reason(piece)])
  }
  if (look) {
    const by = (is: string | null, by: string) =>
      is ? `${is}, ${by}` : by === NOBODY ? 'As in the game' : `As in the game, ${by}`
    lines.push(['Shape', by(look.shape, look.shape_by)])
    lines.push(['Skin', by(look.skin, look.skin_by)])
    for (const paint of look.paints) lines.push(['Tattoo', paint])
  }
  return lines.map(([what, text]) => [what, plainer(text)])
}
/** The program does not know what Atrium calls it. */
export const plainer = (text: string) =>
  text
    .replace(/by the rule "(Women|Men)"/g, 'because everyone gets a look')
    .replace(/by the rule "(.*?)"/g, 'by your choice for $1')
    .replace(/for (\d+) of 100\b/g, 'with a chance of $1%')

function reason({ gives, place, sure, chance }: Reason) {
  const by =
    place === 'the NPC itself'
      ? 'their own'
      : /^[!~]Atrium clothing_DISTR\.ini/.test(place)
        ? 'from NPC clothing'
        : 'by ' + place
  const when = sure
    ? ''
    : chance === undefined
      ? ', only in some games or places'
      : `, with a chance of ${+chance.toFixed(1)}%`
  return `${nameOf(gives.name) || 'Clothes without a name'}, ${by}${when}`
}

export const begin = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)
/** Says why some or all of the people of a page stay as they are. */
export function Kept<One extends Person>({
  all,
  why,
  children,
}: {
  all: One[]
  /** Nothing if somebody changes. */
  why: (one: One) => string | undefined
  children?: (whys: string[]) => ReactNode
}) {
  const kept = all.filter((one) => why(one) !== undefined)
  const size = sizeOf(all)
  // Somebody can change in one place and stay in another.
  const stay = size - sizeOf(all.filter((one) => !kept.includes(one)))
  const whys = [...new Set(kept.map((one) => why(one)!))]
  const names = [...new Set(kept.map(({ name }) => name))]
  // Of those with one name, some can change.
  const isAll =
    names.length < 4 && !all.some((one) => !kept.includes(one) && names.includes(one.name))
  return (
    <>
      {stay > 0 && (
        <Part
          title={
            stay === size
              ? 'Nothing changes yet'
              : isAll
                ? `Nothing changes for ${list(names)}`
                : `${stay.toLocaleString('en-US')} of ${people(size)} stay as they are`
          }
          about={whys.map((why) => begin(why) + '.').join(' ')}
          aside={children?.(whys)}
        />
      )}
    </>
  )
}
