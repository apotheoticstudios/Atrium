import { useState, type ReactNode } from 'react'
import type { Bag, Looks, LooksRules, LooksShares, LookTags, Sex, Tagged } from '../looks'
import { Choices, Select, type Tile } from './Bench'
import { Sign } from './Garments'
import { SEXES, type Branch, type Side } from './Kinds'

/** The words of the sliders for what the program calls these. */
const SIDES: Record<Side, Sex> = { women: 'female', men: 'male' }
/** One that the user corrects can still not be for people. */
const CREATURES = 'is for creatures'
type Named = Tagged & { name: string }
type Types = LooksRules['types']

/** All looks with what the user knows better. The program does the same. */
export function corrected(is: Looks, types: Types = {}): Looks {
  const fix = <One extends Named>(bag: Bag, all: One[]) =>
    all.map((one): One => {
      const tags = { ...(one.file && types.files?.[one.file]), ...types[bag]?.[one.name] }
      const kind = is.kinds[bag].includes(tags.kind!) ? tags.kind : undefined
      const isKnown = !tags.for || is.kinds.made_for.includes(tags.for)
      return {
        ...one,
        ...(kind && {
          kind,
          by: ['your choice'],
          out: one.out === CREATURES ? CREATURES : undefined,
        }),
        ...(tags.for !== undefined && isKnown && { made_for: tags.for || undefined }),
      }
    })
  const { presets, skins, paints } = is
  return {
    ...is,
    ...{ presets: fix('presets', presets), skins: fix('skins', skins) },
    paints: fix('paints', paints),
  }
}

/** Whether it is of this type. `tattoos/dragons` are those on all places, and `small` is a tag. */
export function isOf({ kind, tags = [] }: Tagged, of: string) {
  let rest = kind.split('/')
  return of.split('/').every((part) => {
    if (tags.includes(part)) return true
    const at = rest.indexOf(part)
    rest = rest.slice(at + 1)
    return at >= 0
  })
}
/** Whether nothing says what it is. A tattoo on the body can be anywhere on it. */
export const isOpen = ({ kind, by = [], places }: Tagged & { places?: string[] }) =>
  kind === 'other' || (kind === 'tattoos/body' && by.length < 2 && places?.length === 1)

/** "Tattoos · Back · Dragons" */
export const typeName = ({ kinds }: Looks, kind: string) =>
  kind
    .split('/')
    .map((part) => kinds.names[part] ?? part)
    .join(' · ')

/** A rule can give all of a type, such as `*women/athletic`, and then new mods count too. */
export const isType = (value: string) => value.startsWith('*') && value.includes('/')
export const kindIn = (value: string) => value.slice(value.indexOf('/') + 1)

/** The types that there is something of. */
export function typesOf(is: Looks, bag: Bag, all: Tagged[]): [kind: string, name: string][] {
  const parts = is.kinds[bag].map((kind) => kind.split('/'))
  const mains = parts.filter(({ length }) => length === 1).map(([main]) => main!)
  const kinds = mains.flatMap((main) => {
    const own = parts.filter((one) => one[0] === main)
    // A style counts on all places here. With both there would be too many.
    return own.map((one) => (one.length < 3 ? one.join('/') : `${main}/${one[2]}`))
  })
  const tags = all.flatMap(({ tags = [] }) => tags)
  return [...new Set([...kinds, ...tags])]
    .filter((kind) => all.some((one) => isOf(one, kind)))
    .map((kind) => [kind, typeName(is, kind)])
}

/** The same for the sliders, each with those below it. */
export function tree(is: Looks, bag: Bag, all: Tagged[]): Branch[] {
  const make = (kind: string): Branch => ({
    ...{ kind, name: is.kinds.names[kind.split('/').at(-1)!] ?? kind, path: typeName(is, kind) },
    ...{ top: false, n: all.filter((one) => (one.kind + '/').startsWith(kind + '/')).length },
    kids: is.kinds[bag].filter((one) => above(one) === kind).map(make),
  })
  return is.kinds[bag]
    .filter((kind) => !above(kind))
    .map(make)
    .filter(({ n }) => n)
}
const above = (kind: string) => kind.split('/').slice(0, -1).join('/')

type Numbers = Record<string, number>
/** What each type comes to, of 100. Those with a number have that, and the others share what is left,
 * as much for each look. `kinds` has the type of each look. The program does the same. */
export function comesTo(
  kinds: string[],
  numbers: Numbers,
  of = '',
  whole = 100,
  to = new Map<string, number>(),
) {
  const start = of ? of.length + 1 : 0
  const kids = new Map<string, string[]>()
  for (const kind of kinds) {
    const end = kind.indexOf('/', start)
    const kid = end < 0 ? kind : kind.slice(0, end)
    const same = kids.get(kid)
    if (same) same.push(kind)
    else kids.set(kid, [kind])
  }
  // What is of no type below this one stays here.
  const number = (kid: string) => (kid === of ? undefined : numbers[kid])
  const all = [...kids]
  const set = all.reduce((sum, [kid]) => sum + (number(kid) ?? 0), 0)
  const open = all.reduce((n, [kid, own]) => n + (number(kid) === undefined ? own.length : 0), 0)
  const part = set > whole || (set && !open && of) ? whole / set : 1
  for (const [kid, own] of all) {
    if (kid === of) continue
    const share = number(kid)
    const now = share === undefined ? (Math.max(0, whole - set) * own.length) / open : share * part
    to.set(kid, now)
    comesTo(own, numbers, kid, now, to)
  }
  return to
}

/** What `Sliders` needs for one of the three lists. Paints are different: somebody can have one of
 * each type, and without a number nobody has any. */
export function shareOf(
  bag: Bag,
  usable: Record<Side, Tagged[]>,
  shares: LooksRules['shares'],
  choose: (shares: LooksRules['shares']) => void,
) {
  const numbersOf = (sex: Side): Numbers => shares?.[sex]?.[bag] ?? {}
  const isFree = (kind: string) => bag === 'paints' && !above(kind)
  const sides = SEXES.map((sex) => {
    const numbers = numbersOf(sex)
    const kinds = usable[sex].map(({ kind }) => kind)
    if (bag !== 'paints') return [sex, comesTo(kinds, numbers)] as const
    const to = new Map<string, number>()
    for (const main of new Set(kinds.map((kind) => kind.split('/')[0]!))) {
      const own = kinds.filter((kind) => (kind + '/').startsWith(main + '/'))
      to.set(main, numbers[main] ?? 0)
      comesTo(own, numbers, main, numbers[main] ?? 0, to)
    }
    return [sex, to] as const
  })
  const comes = Object.fromEntries(sides) as Record<Side, Map<string, number>>
  const value = (sex: Side, kind: string) => Math.round(comes[sex].get(kind) ?? 0)
  /** What the user chose for the types beside this one, if there is still something of them. */
  const beside = (sex: Side, numbers: Numbers, kind: string) =>
    Object.entries(numbers).reduce(
      (sum, [one, n]) =>
        sum + (one !== kind && above(one) === above(kind) && comes[sex].has(one) ? n : 0),
      0,
    )
  const most = (sex: Side, kind: string): number => {
    // Such as shapes for men, if all are for women.
    if (!comes[sex].has(kind)) return 0
    if (isFree(kind)) return 100
    const whole = above(kind) ? most(sex, above(kind)) : 100
    return Math.max(0, whole - beside(sex, numbersOf(sex), kind))
  }
  return {
    value,
    most,
    own: (sex: Side, kind: string) => numbersOf(sex)[kind] !== undefined,
    told: (sex: Side, kind: string) => (numbersOf(sex)[kind] === undefined ? 'Automatic' : ''),
    set: (sex: Side, kind: string, share: number) => {
      const numbers = { ...numbersOf(sex), [kind]: share }
      const below = Object.keys(numbers).filter((one) => one.startsWith(kind + '/'))
      const kids = below.filter((one) => above(one) === kind)
      const sum = kids.reduce((sum, one) => sum + numbers[one]!, 0)
      // Those below it are never more than all of it, and it is never less than those.
      if (sum > share)
        for (const one of below) numbers[one] = Math.floor((numbers[one]! * share) / sum)
      for (let one = kind; above(one); one = above(one)) {
        const all = beside(sex, numbers, one) + numbers[one]!
        if (all <= value(sex, above(one))) break
        numbers[above(one)] = all
      }
      if (isFree(kind) && !share) for (const one of [kind, ...below]) delete numbers[one]
      choose(withNumbers(shares, bag, { [sex]: numbers }))
    },
  }
}
/** Without what says nothing. */
export function withNumbers(
  shares: LooksRules['shares'],
  bag: Bag,
  now: Partial<Record<Side, Numbers>>,
): LooksRules['shares'] {
  const next: Partial<Record<Side, LooksShares>> = {}
  for (const sex of SEXES) {
    const own = { ...shares?.[sex], ...(now[sex] && { [bag]: now[sex] }) }
    const some = Object.entries(own).filter(([, numbers]) => Object.keys(numbers).length)
    if (some.length) next[sex] = Object.fromEntries(some)
  }
  return Object.keys(next).length ? next : undefined
}
/** Whether somebody of this sex can have it. */
export const isForSex = (one: { sex?: Sex; sexes?: Sex[] }, side: Side) =>
  one.sex ? one.sex === SIDES[side] : !one.sexes || one.sexes.includes(SIDES[side])

/** Looks to choose from, also by their types. */
export function ByType({
  is,
  bag,
  of,
  any,
  ...choices
}: Parameters<typeof Choices>[0] & {
  is: Looks
  bag: Bag
  /** What is known about them. */
  of: (Named & { fits?: boolean })[]
  /** How a rule calls all of a type. */
  any: (kind: string) => string
}) {
  const [kind, setKind] = useState('')
  const { all, chosen } = choices
  const known = new Map(of.map((one) => [one.name, one]))
  const there = typesOf(is, bag, of)
  const types = there.map(([kind]) => any(kind))
  const picture = all.some(({ picture }) => picture) && <Sign icon="suggested" />
  // A type that is chosen is always there, also if its mods are gone.
  const wanted = all.map(({ value }) => value).filter(isType)
  const shown = [...new Set([...wanted, ...types.filter(chosen), ...(kind ? [any(kind)] : [])])]
  const tiles = shown.map((value): Tile => {
    const own = of.filter(
      (one) => isOf(one, kindIn(value)) && one.fits !== false && !one.out && !one.made_for,
    )
    const n = new Set(own.map(({ name }) => name)).size
    const about = n ? `Any of these ${n}, and of new mods` : 'Your mods have none now'
    return { value, name: typeName(is, kindIn(value)), about, picture }
  })
  const rest = all.filter(({ value }) => {
    const one = known.get(value)
    return !isType(value) && (!kind || !one || chosen(value) || isOf(one, kind))
  })
  const first = rest.findIndex(({ value }) => known.has(value))
  const at = first < 0 ? rest.length : first
  return (
    <Choices
      {...choices}
      all={[...rest.slice(0, at), ...tiles, ...rest.slice(at)]}
      tools={
        there.length > 1 && (
          <Select
            label={`Type for ${choices.label}`}
            value={kind}
            all={[['', 'All types'], ...there]}
            set={setKind}
          />
        )
      }
    />
  )
}

const AUTOMATIC = '*'
/** What one look is, or all looks of one mod, if the program is wrong. */
export function Tags({
  is,
  bag,
  name,
  found,
  own = {},
  disabled,
  set,
}: {
  is: Looks
  bag: Bag
  name: string
  /** What the program says about it, if it is one look. */
  found?: Tagged
  own?: LookTags
  disabled: boolean
  /** Nothing if all of it is as the program says. */
  set: (own?: LookTags) => void
}) {
  const now = own.kind ?? found?.kind ?? ''
  const [main, second] = now.split('/')
  const kinds = is.kinds[bag].filter((kind) => {
    const parts = kind.split('/')
    return parts.length === 1 || (parts[0] === main && (parts.length === 2 || parts[1] === second))
  })
  const put = (now: LookTags) => {
    const some = Object.entries(now).filter(([, value]) => value !== undefined)
    set(some.length ? Object.fromEntries(some) : undefined)
  }
  const auto = (text?: string) => 'Automatic' + (text ? `: ${text}` : '')
  return (
    <>
      <Select
        label={`Type of ${name}`}
        value={own.kind ?? AUTOMATIC}
        all={[
          [AUTOMATIC, auto(found && typeName(is, found.kind))],
          ...kinds.map((kind): [string, string] => [kind, typeName(is, kind)]),
        ]}
        disabled={disabled}
        set={(kind) => put({ ...own, kind: kind === AUTOMATIC ? undefined : kind })}
      />
      <Select
        label={`Who can get ${name}`}
        value={own.for ?? AUTOMATIC}
        all={[
          [AUTOMATIC, auto(found && (found.made_for ? `only ${found.made_for}` : 'everyone'))],
          ['', 'Everyone'],
          ...is.kinds.made_for.map((who): [string, string] => [who, `Only ${who}`]),
        ]}
        disabled={disabled}
        set={(who) => put({ ...own, for: who === AUTOMATIC ? undefined : who })}
      />
    </>
  )
}

/** What decided the type of a look. */
export const decided = (one: Tagged): ReactNode =>
  one.by?.length ? `By ${one.by.join(' and ')}` : 'Nothing says what it is'
