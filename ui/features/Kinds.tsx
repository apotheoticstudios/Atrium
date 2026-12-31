import { useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import type { ClothingTypes, Kind } from '../clothing'
import { Arrow, type IconName } from '../icons'
import { Find, Part, settled, Tiles, type Tile } from './Bench'
import { list } from './words'

const SKIMPY = 'skimpy'
/** A type in the tree: a category, its subtypes, and the subtypes of its skimpy clothes. */
export type Branch = {
  kind: Kind
  name: string
  /** With the categories before it. */
  path: string
  /** It goes on top of the clothes. */
  top: boolean
  /** How many clothes there are, without those of another type below it. */
  n: number
  kids: Branch[]
}

export function split({ mains }: ClothingTypes, kind: Kind) {
  const parts = kind.split('/')
  const main = mains.find(({ id }) => id === parts[0])
  const skimpy = parts.includes(SKIMPY)
  return { main, skimpy, style: parts.find((one) => one !== SKIMPY && one !== main?.id) }
}
/** Whether a type has this one in it. Skimpy clothes and masks have to be asked for. */
export function takes(types: ClothingTypes, kind: Kind, one: Kind) {
  const [all, own] = [split(types, kind), split(types, one)]
  return (
    all.skimpy === own.skimpy &&
    (own.style !== 'mask' || !!all.style) &&
    (!all.main || all.main === own.main) &&
    (!all.style || all.style === own.style)
  )
}
/** "Light armor · Skimpy · Elven" */
export function kindName(types: ClothingTypes, kind: Kind) {
  const { main, skimpy, style } = split(types, kind)
  return [
    main?.name,
    skimpy && (main ? 'Skimpy' : 'Skimpy clothes'),
    style && (types.styles.find(({ id }) => id === style)?.name ?? style),
  ]
    .filter(Boolean)
    .join(' · ')
}
/** Whether it is for the body, and not a hat or something for below. */
export function isForBody(types: ClothingTypes, kind: Kind) {
  const { main } = split(types, kind)
  return !main || (!main.top && main.id !== 'under')
}
const ICONS: Record<string, IconName> = {
  ...{ strong: 'strong', heavy: 'heavy', light: 'light', robes: 'robes', fine: 'fine' },
  ...{ simple: 'simple', hats: 'hood', cloaks: 'cloak', jewelry: 'crown' },
}
export const iconOf = (kind = '', place?: string): IconName =>
  place === 'feet'
    ? 'boots'
    : place === 'hands'
      ? 'gloves'
      : (ICONS[kind.split('/')[0]!] ?? 'clothing')

/** All types that there is something of, by how many clothes each has. Each category is there. */
export function branches(types: ClothingTypes, counts: Map<Kind, number>): Branch[] {
  const make = (kind: Kind, name: string, kids: Branch[] = []): Branch => ({
    ...{ kind, name, kids, path: kindName(types, kind), top: !isForBody(types, kind) },
    n: [...counts].reduce((sum, [one, n]) => sum + (takes(types, kind, one) ? n : 0), 0),
  })
  const styles = (main: string, start: Kind) =>
    types.styles
      .filter(({ of }) => of.includes(main))
      .map(({ id, name }) => make(`${start}/${id}`, name))
      .filter(({ n }) => n)
  const mains = types.mains.map(({ id, name }) => {
    const skimpy = make(`${id}/${SKIMPY}`, 'Skimpy', styles(id, `${id}/${SKIMPY}`))
    return make(id, name, [...styles(id, id), ...(skimpy.n ? [skimpy] : [])])
  })
  const at = mains.findIndex(({ top }) => top)
  return [...mains.slice(0, at), make(SKIMPY, 'Skimpy clothes'), ...mains.slice(at)]
}
export const flat = (all: Branch[]): Branch[] => all.flatMap((one) => [one, ...flat(one.kids)])
/** For a list with all types that there is something of. */
export const options = (all: Branch[]): [Kind, string][] =>
  flat(all).flatMap(({ kind, path, n }) => (n ? [[kind, path]] : []))
/** What the user can say that something is: each category, and the subtypes of the one that it is. */
export function sorts(types: ClothingTypes, kind: Kind = '', only = types.mains): [Kind, string][] {
  const now = split(types, kind).main
  return only.flatMap(({ id }) => {
    const starts = isForBody(types, id) ? [id, `${id}/${SKIMPY}`] : [id]
    const styles = types.styles.filter(({ of }) => id === now?.id && of.includes(id))
    const all = starts.flatMap((one) => [one, ...styles.map((style) => `${one}/${style.id}`)])
    return all.map((one): [Kind, string] => [one, kindName(types, one)])
  })
}
/** "Robes: 3, light armor: 12", by categories. */
export function amounts(types: ClothingTypes, all: Branch[], only?: Branch[]) {
  const total = (one: Branch): number =>
    one.n + one.kids.reduce((n, kid) => (takes(types, one.kind, kid.kind) ? n : n + kid.n), 0)
  const some = (only ?? all.filter(({ kind }) => kind !== SKIMPY)).filter(total)
  some.sort((a, b) => total(b) - total(a))
  const text = list(
    some.map((one) => `${one.path.toLowerCase()}: ${total(one).toLocaleString('en-US')}`),
  )
  return text.charAt(0).toUpperCase() + text.slice(1)
}

/** One type of clothes to choose, with its subtypes below it. */
export function KindTiles({
  label,
  all,
  first,
  chosen,
  words,
  picture,
  disabled,
  press,
}: {
  label: string
  all: Branch[]
  /** What else there is to choose, before the types. */
  first: Tile[]
  /** One of `first`, or a type. */
  chosen: string
  /** How many clothes there are. */
  words: (n: number) => string
  picture: (kind: Kind) => Tile['picture']
  disabled: boolean
  press: (value: string) => void
}) {
  const [query, setQuery] = useState('')
  const wanted = query.trim().toLowerCase()
  const body = all.filter(({ top }) => !top)
  const skimpy = (one: Branch) => one.kids.find(({ kind }) => kind === `${one.kind}/${SKIMPY}`)
  const tile = (one: Branch, name = one.name): Tile => {
    const only = !one.n && skimpy(one)
    return {
      value: only ? only.kind : one.kind,
      name,
      about: only ? `Only skimpy ones, ${words(only.n)}` : one.n ? words(one.n) : undefined,
      picture: picture(only ? only.kind : one.kind),
      off: one.n || only ? undefined : `These mods have no ${name.toLowerCase()}`,
    }
  }
  /** The category, and what is chosen in it. */
  const main = body.find(({ kind }) => chosen === kind || chosen.startsWith(kind + '/'))
  const second = main && skimpy(main)
  const isSkimpy = !!second && (chosen + '/').startsWith(second.kind + '/')
  const row = (of: Branch, title: string, is: (value: string) => boolean) => (
    <div className="kids">
      <p className="t-small muted">{title}</p>
      <Tiles
        label={`${title}: ${label}`}
        all={[
          ...(of.n ? [{ ...tile(of), name: `Any ${title.toLowerCase()}` }] : []),
          ...of.kids.map((one) => tile(one)),
        ]}
        chosen={is}
        disabled={disabled}
        press={press}
      />
    </div>
  )
  const found = flat(body)
    .filter(({ path, n }) => n && path.toLowerCase().includes(wanted))
    .map((one) => tile(one, one.path))
  return (
    <Part
      title="Clothing types"
      aside={<Find text="Find a type" value={query} set={setQuery} />}
      about="Choose a type, and then a subtype if you want one."
    >
      {wanted ? (
        found.length ? (
          <Tiles
            label={label}
            all={found}
            chosen={(value) => value === chosen}
            disabled={disabled}
            press={press}
          />
        ) : (
          <p className="t-small muted" role="status">
            These mods have no such type.
          </p>
        )
      ) : (
        <>
          <Tiles
            label={label}
            all={[...first, ...body.map((one) => tile(one))]}
            chosen={(value) => value === chosen || (!!main && value.split('/')[0] === main.kind)}
            disabled={disabled}
            press={press}
          />
          {!!main?.kids.length &&
            row(
              main,
              main.name,
              (value) => value === chosen || (isSkimpy && value === second!.kind),
            )}
          {isSkimpy &&
            second!.kids.length > 0 &&
            row(second!, `Skimpy ${main!.name.toLowerCase()}`, (value) => value === chosen)}
        </>
      )}
    </Part>
  )
}

export const SEXES = ['women', 'men'] as const
export type Side = (typeof SEXES)[number]
const NAMES = { women: 'Women', men: 'Men' }

/** One slider for women and one for men, for each type that there is something of. */
export function Sliders({
  title,
  about,
  aside,
  all,
  value,
  own = value,
  most = () => 100,
  told,
  disabled,
  set,
}: {
  title: string
  about?: ReactNode
  /** Stands at the end of the title. */
  aside?: ReactNode
  all: Branch[]
  /** How many of 100. */
  value: (sex: Side, kind: Kind) => number
  /** Whether the user set it, if a slider also shows what a type gets by itself. */
  own?: (sex: Side, kind: Kind) => unknown
  /** Others have the rest, so more than this is not possible. */
  most?: (sex: Side, kind: Kind) => number
  /** What it comes to, if somebody knows it. */
  told: (sex: Side, kind: Kind) => string
  disabled: boolean
  set: (sex: Side, kind: Kind, share: number) => void
}) {
  const [open, setOpen] = useState<string[]>([])
  const has = ({ kind }: Branch) => SEXES.some((sex) => own(sex, kind))
  const row = (one: Branch, depth = 0): ReactNode[] => {
    const { kind, name, path, n, kids } = one
    const there = kids.filter((kid) => flat([kid]).some((one) => one.n || has(one)))
    if (!n && !there.length && !has(one)) return []
    // What is chosen in it can always be seen.
    const stays = flat(kids).some(has)
    const isOpen = stays || open.includes(kind)
    return [
      <li key={kind} style={{ '--deep': depth } as CSSProperties}>
        {there.length ? (
          <button
            className="at-link t-body"
            aria-expanded={isOpen}
            disabled={stays}
            onClick={() => setOpen(isOpen ? open.filter((one) => one !== kind) : [...open, kind])}
          >
            <Arrow />
            <span>{name}</span>
          </button>
        ) : (
          <span className="t-body last">{name}</span>
        )}
        {n || has(one) ? (
          SEXES.map((sex) => (
            <Slide
              key={sex}
              label={`${NAMES[sex]}: ${path}`}
              value={value(sex, kind)}
              most={most(sex, kind)}
              about={value(sex, kind) ? told(sex, kind) : ''}
              disabled={disabled}
              set={(share) => set(sex, kind, share)}
            />
          ))
        ) : (
          <span className="t-small muted">Your mods only have the ones below</span>
        )}
      </li>,
      ...(isOpen ? there.flatMap((kid) => row(kid, depth + 1)) : []),
    ]
  }
  const rows = all.flatMap((one) => row(one))
  return (
    rows.length > 0 && (
      <Part title={title} about={about} aside={aside}>
        <ul className="at-facts sliders" aria-label={title}>
          <li className="t-small muted" aria-hidden="true">
            <span />
            <span>Women</span>
            <span>Men</span>
          </li>
          {rows}
        </ul>
      </Part>
    )
  )
}

function Slide({
  label,
  value,
  most,
  about,
  disabled,
  set,
}: {
  label: string
  value: number
  most: number
  about: string
  disabled: boolean
  set: (value: number) => void
}) {
  const [draft, setDraft] = useState(value)
  useEffect(() => setDraft(value), [value])
  return (
    <div className="slide">
      <input
        type="range"
        min={0}
        max={100}
        aria-label={label}
        aria-valuetext={`${draft}%`}
        value={draft}
        disabled={disabled}
        onChange={(e) => setDraft(Math.min(most, +e.currentTarget.value))}
        ref={settled((text) => {
          const now = Math.min(most, +text)
          if (now !== value) set(now)
        })}
      />
      <span className="t-small">{draft}%</span>
      <span className="t-small muted">{about}</span>
    </div>
  )
}
