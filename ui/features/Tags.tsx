import { useMemo } from 'react'
import type { Person, TagNames } from '../people'
import { people } from './dress'

/** What one person is called who has a tag, if it is not the ID of it. */
const ONE_WITH: Record<string, string> = {
  hostler: 'Stable hand',
  god: 'God or voice of one',
  family: 'Family of a ruler',
  'raven-rock': 'Raven Rock',
  cold: 'In the snow',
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
const begin = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)
export const tagged = (id: string) => ONE_WITH[id] ?? begin(id.replace('-', ' '))

type Kind = keyof TagNames
const TAGS: Record<Kind, string> = {
  ...{ work: 'Work', role: 'Role', being: 'What they are' },
  ...{ standing: 'Standing', place: 'Where they live', origin: 'Where they are from' },
  ...{ fights: 'How they fight', age: 'Age' },
}
const KINDS = Object.keys(TAGS) as Kind[]
const kindOf = (id: string, names: TagNames) =>
  KINDS.find((kind) => names[kind]?.some(([own]) => own === id))

/** How many say little. */
const MOST = 5
/** What a card names: at most five, those that say the least last. */
export function best(tags: string[]) {
  const little = (id: string) => +['cold', 'peaceful'].includes(id)
  return [...tags].sort((a, b) => little(a) - little(b)).slice(0, MOST)
}

/** If they have one of these tags of each kind, as the programs for NPCs see it. */
export const fits = ({ tags: own = [] }: { tags?: string[] }, tags: string[], names?: TagNames) =>
  tags.every((id) =>
    tags.some((other) => {
      const isSame = other === id || (names && kindOf(other, names) === kindOf(id, names))
      return isSame && own.includes(other)
    }),
  )

/** Where a rule for these tags comes, since the first rule counts: those with the most kinds of
 * tags are for the fewest people, and several tags of one kind are for more. */
export const placeOf = (tags: string[], names: TagNames = {}) =>
  tags.length / 100 - new Set(tags.map((id) => kindOf(id, names))).size

/** The same for all records of one person. Ulfric has one for each place where he is. */
const whose = ({ id, other_records }: Person) => [id, ...other_records].sort()[0]
/** How many people these are. */
export const sizeOf = (all: Person[]) => new Set(all.map(whose)).size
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

/** All tags that one of these words begins, such as "smiths", with how many people have them. */
export function searchTags(all: Person[], names: TagNames, query: string) {
  const wanted = ' ' + query.trim().toLowerCase()
  return KINDS.flatMap((kind) => names[kind] ?? [])
    .filter(([id, name]) => ` ${name} ${tagged(id)}`.toLowerCase().includes(wanted))
    .map(([id, name]) => {
      const size = sizeOf(all.filter(({ tags = [] }) => tags.includes(id)))
      return { name, ids: [], tags: [id], size }
    })
    .filter(({ size }) => size > 0)
}

/** Words that stay large in the middle of a name. */
const NAMES = ['jarl', 'forsworn', 'companion', 'thalmor', 'dremora']
/** What all with these tags are called, such as "Nord guards in Whiterun". */
export function calledAs(tags: string[], names: TagNames) {
  const nameOf = (id: string) =>
    KINDS.flatMap((kind) => names[kind] ?? []).find(([own]) => own === id)?.[1] ?? tagged(id)
  if (tags.length === 1) return nameOf(tags[0]!)
  const of = (...kinds: Kind[]) =>
    kinds.flatMap((kind) => tags.filter((id) => kindOf(id, names) === kind))
  const small = (id: string) =>
    NAMES.includes(id) ? nameOf(id) : nameOf(id).charAt(0).toLowerCase() + nameOf(id).slice(1)
  const isOne = (id: string) => ['rich', 'poor', 'common'].includes(id)
  const [noun, ...more] = [
    ...of('being', 'work', 'role').map(small),
    ...of('standing').flatMap((id) => (isOne(id) ? [] : [small(id)])),
  ]
  const origin = of('origin')
  // Nobody says "Reach guards".
  const [far, near] = [true, false].map((is) => origin.filter((id) => (id === 'reach') === is))
  const before = [...of('age'), ...of('standing').filter(isOne)].map((id) => tagged(id))
  const parts = [
    ...before.map((word) => word.toLowerCase()),
    ...(noun || !near!.length
      ? [...near!.map(tagged), noun ?? 'people']
      : near!.map((id) => nameOf(id))),
    ...far!.map(() => 'from the Reach'),
    ...of('place').map((id) => (id === 'cold' ? 'in the snow' : `in ${nameOf(id)}`)),
    ...more.map((other) => `who are ${other} too`),
    ...of('fights').map((id) => `who ${small(id)}`),
  ]
  return begin(parts.join(' '))
}

const NOW = '\n'
/** Everybody, or only those with one tag of each kind, such as all Nords who are guards. A press on
 * one that is chosen takes it back. */
export function ByTag({
  names,
  all,
  value,
  set,
}: {
  names: TagNames
  all: Person[]
  value: string[]
  set: (tags: string[]) => void
}) {
  /** For each kind, how many would be left. */
  const sizes = useMemo(() => {
    const left = (tags: string[]) => byTags(all.filter((one) => fits(one, tags, names)))
    const here = left(value)
    return new Map(
      KINDS.map((kind) => {
        const others = value.filter((id) => kindOf(id, names) !== kind)
        return [kind, others.length < value.length ? left(others) : here]
      }),
    )
  }, [names, all, value])
  const press = (id: string) => {
    if (id === NOW) return
    const others = value.filter((one) => kindOf(one, names) !== kindOf(id, names))
    set(!id ? [] : value.includes(id) ? others : [...others, id])
  }
  return (
    <select
      className="t-small"
      aria-label="Which people"
      value={value.length ? NOW : ''}
      onChange={(e) => press(e.currentTarget.value)}
    >
      {value.length > 0 && <option value={NOW}>{calledAs(value, names)}</option>}
      <option value="">Everybody</option>
      {KINDS.map((kind) => {
        const size = (id: string) => sizes.get(kind)!.get(id) ?? 0
        const some = (names[kind] ?? []).filter(([id]) => size(id) > 0 || value.includes(id))
        return (
          <optgroup key={kind} label={TAGS[kind]}>
            {some.map(([id, name]) => (
              <option key={id} value={id}>
                {value.includes(id) ? '✓ ' : ''}
                {name} ({size(id).toLocaleString('en-US')})
              </option>
            ))}
          </optgroup>
        )
      })}
    </select>
  )
}
/** What the page says about those with the tags that are chosen. */
export const howMany = (all: Person[]) =>
  `${people(sizeOf(all))}. If somebody is wrong here, press the name and choose what is right.`
