import { Fragment, useState, type ReactNode } from 'react'
import type { Bag, Looks, LooksRules, LooksShares, LookTags, Sex, Tagged } from '../looks'
import { Choices, Select, type Tile } from './Bench'
import { Figure, Sign } from './Garments'
import { SEXES, type Branch, type Side } from './Kinds'

/** The words of the sliders for what the program calls these. */
const SIDES: Record<Side, Sex> = { women: 'female', men: 'male' }
/** One that the user corrects can still not be for people. */
const CREATURES = 'is for creatures'
type Named = Tagged & { name: string }
type Types = LooksRules['types']

/** "Slim 9" comes before "Slim 10". */
export const order = new Intl.Collator('en', { numeric: true })
export const byName = (a: { name: string }, b: { name: string }) => order.compare(a.name, b.name)

/** For whom a look is, as a tag. */
export const WHOM = ['Women', 'Men', 'Women and men'] as const
export function whomFor({ sex, sexes = sex ? [sex] : BOTH }: { sex?: Sex; sexes?: Sex[] }) {
  return WHOM[sexes.length > 1 ? 2 : +(sexes[0] === 'male')]!
}
const BOTH: Sex[] = ['female', 'male']
/** One of the words that say what decided it, if only its type does. */
const ITS_TYPE = 'its type'
/** For whom a tattoo is, if the user says it, or its new type does and nothing else. */
function forWhom(is: Looks, by?: string, own?: LookTags['sex'], kind?: string) {
  if (own) return { sexes: own === 'both' ? BOTH : [own], sexes_by: 'your choice' }
  if (!kind || (by && by !== ITS_TYPE)) return {}
  const all = Object.entries(is.kinds.usual ?? {})
  const usual = all.find(([of]) => (kind + '/').startsWith(of + '/'))?.[1]
  return { sexes: usual ? [usual] : BOTH, sexes_by: usual && ITS_TYPE }
}
/** "Probably for women, by its type" */
function whomSaid(one: Tagged & { sexes?: Sex[] }) {
  const whom = `for ${whomFor(one).toLowerCase()}`
  if (!one.sexes_by) return 'Nothing says for whom it is'
  return one.sexes_by === ITS_TYPE
    ? `Probably ${whom}, by ${ITS_TYPE}`
    : `${whom[0]!.toUpperCase()}${whom.slice(1)}, by ${one.sexes_by}`
}

/** All looks with what the user knows better. The program does the same. */
export function corrected(is: Looks, types: Types = {}): Looks {
  const fix = <One extends Named>(bag: Bag, all: One[]) =>
    [...all].sort(byName).map((one): One => {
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
        ...(bag === 'paints' && forWhom(is, one.sexes_by, tags.sex, kind)),
      }
    })
  const { presets, skins, paints } = is
  return {
    ...is,
    ...{ presets: fix('presets', presets), skins: fix('skins', skins) },
    paints: fix('paints', paints),
  }
}

/** Remembers each answer. Thousands of looks and people share a few texts, and asking anew for each of
 * them held the window up. */
export function once<Out>(make: (text: string) => Out) {
  const known = new Map<string, Out>()
  return (text: string) => {
    if (!known.has(text)) known.set(text, make(text))
    return known.get(text)!
  }
}
const partsOf = once((kind) => kind.split('/'))

/** Whether it is of this type. `tattoos/dragons` are those on all places, and `small` is a tag. */
export function isOf({ kind, tags = [] }: Tagged, of: string) {
  const own = partsOf(kind)
  let from = 0
  return partsOf(of).every((part) => {
    if (tags.includes(part)) return true
    const at = own.indexOf(part, from)
    from = at + 1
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

/** The same on a page of tattoos: "Back · Dragons" */
export const shortName = (is: Looks, kind: string) => typeName(is, kind.replace(/^tattoos\//, ''))

/** A rule can give all of a type, such as `*women/athletic`, and then new mods count too. */
export const isType = (value: string) => /^\*(women|men)?\//.test(value)
export const kindIn = (value: string) => value.slice(value.indexOf('/') + 1)

/** The tags of shapes, in the order to show them. */
const SIZES = ['small', 'medium-size', 'large']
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
  tags.sort((a, b) => SIZES.indexOf(a) - SIZES.indexOf(b))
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
const above = once((kind) => kind.split('/').slice(0, -1).join('/'))

/** How large a shape is, as a sign. An athletic one has broad shoulders. */
export const Build = ({
  kind = '',
  size,
  woman,
}: {
  kind?: string
  size?: number
  woman: boolean
}) =>
  kind.startsWith('athletic') ? (
    <span className="picture figure" aria-hidden="true">
      <svg className="i" viewBox="0 0 24 24" fill="currentColor">
        <circle cx="12" cy="4.7" r="3" />
        <path d={woman ? STRONG.woman : STRONG.man} />
      </svg>
    </span>
  ) : (
    <Figure size={size} woman={woman} />
  )
const STRONG = {
  woman: 'M6.4 8.9h11.2l-2.9 7.3V22H9.3v-5.8z',
  man: 'M5.6 8.9h12.8a2.6 2.6 0 0 1 2.6 2.6v4.6h-2.8v-3.4l-2.4 4.2V22H8.2v-5.1l-2.4-4.2v3.4H3v-4.6a2.6 2.6 0 0 1 2.6-2.6z',
}

/** The picture of one look. For a shape it can be the one for women or for men. */
export type Draw = (name: string, woman?: boolean, weight?: number) => ReactNode
/** Some looks of one type, as its picture: the usual shape of each sex, or up to four others. */
export function samples(
  bag: Bag,
  all: (Named & { sex?: Sex; size?: number; texture?: string })[],
  draw: Draw,
): ReactNode {
  if (bag === 'presets') {
    const both = SEXES.flatMap((side) => {
      const own = all.filter((one) => one.sex === SIDES[side])
      const middle = own.sort((a, b) => (a.size ?? 0) - (b.size ?? 0))[own.length >> 1]
      return middle ? <Fragment key={side}>{draw(middle.name, side === 'women')}</Fragment> : []
    })
    return several(both)
  }
  const drawn = bag === 'paints' ? all.filter(({ texture }) => texture) : all
  // Fewer than four pictures would leave holes, and one symbol says as much as four.
  const few = bag === 'paints' && drawn.length < 4
  const from = few ? (drawn.length ? drawn : all).slice(0, 1) : drawn
  const step = Math.max(1, from.length / 4)
  // Those of one mod stand together, so these are from all over the list.
  const some = [0, 1, 2, 3].flatMap((i) => from[Math.floor(i * step)] ?? [])
  return several(some.map(({ name }) => <Fragment key={name}>{draw(name)}</Fragment>))
}
export const several = (all: ReactNode[]) =>
  all.length > 1 ? (
    <span className="picture several" aria-hidden="true">
      {all}
    </span>
  ) : (
    all[0]
  )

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
    there: (sex: Side, kind: string) => comes[sex].has(kind),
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
/** Ready numbers for shapes, as in `tools/looks/src/general.rs`. Average ones, and those without a type,
 * have the rest. */
export const STARTS = {
  natural: { slim: 20, athletic: 20, curvy: 10, heavy: 5 },
  mixed: {},
  bold: { slim: 10, athletic: 30, curvy: 35, heavy: 10 },
} satisfies Record<string, Numbers>
export type Start = keyof typeof STARTS
/** The same for shapes of these types, so that nobody goes without one. */
export function startOf(start: Start, kinds: string[]): Numbers {
  const numbers: Numbers = STARTS[start]
  const mains = new Set(kinds.map((kind) => kind.split('/')[0]!))
  if (mains.has('average') || mains.has('other')) return numbers
  const own = Object.entries(numbers).filter(([kind]) => mains.has(kind))
  const sum = own.reduce((sum, [, n]) => sum + n, 0)
  // Here the largest one has the rest.
  const [, ...others] = own.sort(([, a], [, b]) => b - a)
  return Object.fromEntries(others.map(([kind, n]) => [kind, Math.round((n * 100) / sum)]))
}

/** Without what says nothing. Numbers for shapes take the place of a ready start. */
export function withNumbers(
  shares: LooksRules['shares'],
  bag: Bag,
  now: Partial<Record<Side, Numbers>>,
): LooksRules['shares'] {
  const next: LooksRules['shares'] = {}
  if (shares?.start && bag !== 'presets') next.start = shares.start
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

/** Those of one type stand together, and each says which it is. `of` is what is known about them. */
export function inTypes(is: Looks, bag: Bag, all: Tile[], of: (Named & { fits?: boolean })[]) {
  const known = new Map(of.map((one) => [one.name, one]))
  const place = ({ value }: Tile) => {
    const one = known.get(value)
    // Those for another body come last.
    return one ? (one.fits === false ? 1e4 : 0) + is.kinds[bag].indexOf(one.kind) : 1e5
  }
  return [...all]
    .sort((a, b) => place(a) - place(b))
    .map((tile): Tile => {
      const one = known.get(tile.value)
      const type = one && one.kind !== 'other' && shortName(is, one.kind)
      const about = [type, tile.about].filter(Boolean).join('. ')
      return { ...tile, about: about || undefined }
    })
}

/** Only looks with one of these tags, with how many there are. Nothing if all have the same. */
export function ByWhom({
  label,
  all,
  first = 'Everybody',
  value,
  set,
}: {
  label: string
  all: { name: string; sex?: Sex; sexes?: Sex[] }[]
  /** What it says if no tag is chosen. */
  first?: string
  value: string
  set: (value: string) => void
}) {
  const there = WHOM.flatMap((whom): [string, string][] => {
    const own = new Set(all.filter((one) => whomFor(one) === whom).map(({ name }) => name))
    return own.size ? [[whom, `${whom} (${own.size.toLocaleString('en-US')})`]] : []
  })
  return (
    (there.length > 1 || !!value) && (
      <Select label={`For whom: ${label}`} value={value} all={[['', first], ...there]} set={set} />
    )
  )
}

/** Looks to choose from, also by their types. */
export function ByType({
  is,
  bag,
  of: everything,
  only,
  any,
  draw,
  ...choices
}: Parameters<typeof Choices>[0] & {
  is: Looks
  bag: Bag
  /** What is known about them. */
  of: (Named & {
    fits?: boolean
    sex?: Sex
    sexes?: Sex[]
    size?: number
    texture?: string
  })[]
  /** If all whom it is for are women or men, and so all of these fit them. */
  only?: Sex
  /** How a rule calls all of a type. */
  any: (kind: string) => string
  draw: Draw
}) {
  const [kind, setKind] = useState('')
  const [whom, setWhom] = useState('')
  const { all, chosen } = choices
  const known = new Map(everything.map((one) => [one.name, one]))
  const isFor = (one: (typeof everything)[number]) => !whom || whomFor(one) === whom
  const of = everything.filter(isFor)
  const there = typesOf(is, bag, of)
  const types = there.map(([kind]) => any(kind))
  const isDrawn = all.some(({ picture }) => picture)
  // The large types are there to see, and the list has the others.
  const mains = there.filter(
    ([kind]) => is.kinds[bag].includes(kind) && !/\/|^(other|private)$/.test(kind),
  )
  const large = mains.length > 1 ? mains.map(([kind]) => any(kind)) : []
  // A type that is chosen is always there, also if its mods are gone.
  const wanted = all.map(({ value }) => value).filter(isType)
  const shown = [...new Set([...(kind ? [any(kind)] : large), ...wanted, ...types.filter(chosen)])]
  const tiles = shown.map((value): Tile => {
    const own = of.filter(
      (one) => isOf(one, kindIn(value)) && one.fits !== false && !one.out && !one.made_for,
    )
    const n = new Set(own.map(({ name }) => name)).size
    const now = n > 1 ? `Any of these ${n.toLocaleString('en-US')}` : 'The only one there is'
    const about = n ? `${now}, and those of new mods` : 'Your mods have none now'
    const picture = isDrawn && (samples(bag, own, draw) || <Sign icon="suggested" />)
    const name = `Any ${typeName(is, kindIn(value)).toLowerCase()}`
    return { value, name, about, picture }
  })
  const fitting = all.filter(({ value }) => {
    const one = known.get(value)
    if (isType(value)) return false
    return !one || chosen(value) || (isFor(one) && (!kind || isOf(one, kind)))
  })
  const looks = inTypes(
    is,
    bag,
    fitting.filter(({ value }) => known.has(value)),
    everything,
  )
  // "Any" stands before the looks, and what is gone comes last.
  const others = fitting.filter(({ value }) => !known.has(value))
  const start = others.filter(({ value }) => /^\*?(women|men)?$/.test(value)).length
  return (
    <Choices
      {...choices}
      all={[...others.slice(0, start), ...tiles, ...looks, ...others.slice(start)]}
      tools={
        <>
          <ByWhom
            label={choices.label}
            all={everything}
            first={only && `All for ${whomFor({ sex: only }).toLowerCase()}`}
            value={whom}
            set={(whom) => {
              setWhom(whom)
              setKind('')
            }}
          />
          {there.length > 1 && (
            <Select
              label={`Type for ${choices.label}`}
              value={kind}
              all={[['', 'All types'], ...there]}
              set={setKind}
            />
          )}
        </>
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
  found?: Tagged & { sexes?: Sex[] }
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
      {bag === 'paints' && (
        <Select
          label={`Women or men: ${name}`}
          value={own.sex ?? AUTOMATIC}
          all={[
            [AUTOMATIC, auto(found && whomFor(found).toLowerCase())],
            ...(['female', 'male', 'both'] as const).map((sex, i): [string, string] => [
              sex,
              WHOM[i]!,
            ]),
          ]}
          disabled={disabled}
          set={(sex) =>
            put({ ...own, sex: sex === AUTOMATIC ? undefined : (sex as LookTags['sex']) })
          }
        />
      )}
    </>
  )
}

/** What decided the type of a look, and for whom a tattoo is. */
export function decided(bag: Bag, one: Tagged & { sexes?: Sex[] }) {
  const type = one.by?.length ? `By ${one.by.join(' and ')}` : 'Nothing says what it is'
  return bag === 'paints' ? `${type}. ${whomSaid(one)}` : type
}
