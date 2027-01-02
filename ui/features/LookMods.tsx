import { useState, type ReactNode } from 'react'
import type { Bag, Looks, LooksRules, LookTags, Sex, Tagged } from '../looks'
import { Sign } from './Garments'
import { hint } from './Hint'
import { FEW, Find, Part, Select, Tiles, type Tile } from './Bench'
import {
  ByWhom,
  decided,
  order as names,
  isOf,
  isOpen,
  samples,
  Tags,
  typeName,
  typesOf,
  WHOM,
  whomFor,
  type Draw,
} from './LookTypes'
import { count, isFound, list } from './words'

type Item = Tagged & {
  name: string
  places?: string[]
  sex?: Sex
  sexes?: Sex[]
  size?: number
  texture?: string
}
/** All shapes, all skins or all tattoos that the mods bring. */
export type Bring = {
  key: Bag
  /** One of them. */
  what: string
  title: string
  /** With a picture of each. */
  tiles: Tile[]
  draw: Draw
  items: Item[]
  /** The names of those that the bodies of this profile can have. */
  fit: Set<string>
}

/** What stands beside the types. */
const [WITHOUT, SPECIAL, AWAY] = ['?', '!', '-']
const GONE = 'gone'
const isIn = (one: Item, kind: string) =>
  kind === AWAY
    ? !!one.out
    : !one.out &&
      (!kind ||
        (kind === WITHOUT ? isOpen(one) : kind === SPECIAL ? !!one.made_for : isOf(one, kind)))
/** All types of these, and the others, each with its own. */
function sorted(is: Looks, { key, items }: Bring) {
  const inside = items.filter(({ out }) => !out)
  const all: [string, string][] = [
    ...typesOf(is, key, inside),
    [WITHOUT!, 'Without a type'],
    [SPECIAL!, 'Made for somebody'],
    [AWAY!, 'Left out'],
  ]
  return all.flatMap(([kind, name]) => {
    const own = items.filter((one) => isIn(one, kind))
    return own.length ? [{ kind, name, own }] : []
  })
}
/** "Is for clothes: 2. Has no shape: 1", the most first. */
function reasons(all: Item[]) {
  const counts = new Map<string, number>()
  for (const { out } of all) counts.set(out!, (counts.get(out!) ?? 0) + 1)
  return [...counts]
    .sort(([, a], [, b]) => b - a)
    .map(([why, n]) => `${why[0]!.toUpperCase()}${why.slice(1)}: ${n.toLocaleString('en-US')}`)
    .join('. ')
}
type Row = ReturnType<typeof sorted>[number] & { find: string }
/** The types of one list as cards, in one or more groups. A tattoo has a place and a style. */
function shelves({ kinds }: Looks, key: Bag, rows: Row[]) {
  const all = kinds[key]
  const styled = new Set(all.filter((kind) => kind.split('/').length > 2).map(mainOf))
  const found = new Map<string, (Row & { kids: Row[] })[]>()
  const put = (title: string, row: Row) =>
    found.set(title, [...(found.get(title) ?? []), { ...row, kids: [] }])
  for (const row of rows) {
    const { kind } = row
    const main = mainOf(kind)
    if (!all.includes(main)) {
      // What stands beside the types has no card.
      if (/\w/.test(kind)) put('By size', row)
    } else if (!styled.has(main)) {
      const title = styled.size ? 'Others' : ''
      const over = found.get(title)?.find((one) => one.kind === main)
      if (over && kind !== main) over.kids.push(row)
      else put(title, row)
    } else if (kind === main) {
      // Its places and styles have cards of their own.
      if (!rows.some((one) => one.kind.startsWith(main + '/'))) put('Others', row)
    } else {
      put(`${kinds.names[main]} by ${all.includes(kind) ? 'place' : 'style'}`, row)
    }
  }
  return [...found]
}
const mainOf = (kind: string) => kind.split('/')[0]!
/** In what a type is called below its own type or its own heading. */
const lastOf = (name: string) => name.split(' · ').at(-1)!
const namesOf = (all: Item[]) => [...new Set(all.map(({ name }) => name))]
const number = (all: Item[]) => namesOf(all).length.toLocaleString('en-US')

/** Tattoos are in three parts, since a mod rarely has them for women and men. */
function parted(bag: Bring): { whom: string; bag: Bring }[] {
  const parts = WHOM.flatMap((whom) => {
    const items = bag.items.filter((one) => whomFor(one) === whom)
    const fit = new Set(namesOf(items).filter((name) => bag.fit.has(name)))
    return items.length ? [{ whom, bag: { ...bag, items, fit } }] : []
  })
  return bag.key === 'paints' && parts.length ? parts : [{ whom: '', bag }]
}

/** What the mods bring, by types with their numbers. */
export function LookMods({
  is,
  bags,
  out,
  query,
  go,
}: {
  is: Looks
  bags: Bring[]
  /** What nobody gets by chance. */
  out: (key: Bag) => string[]
  query: string
  /** Opens one type, or all without one, and searches there for the same. With `whom`, only theirs. */
  go: (key: Bag, kind: string, query: string, whom: string) => void
}) {
  const wanted = query.trim()
  const parts = bags.flatMap(parted).map(({ whom, bag }) => {
    const rows = sorted(is, bag).flatMap(({ kind, name, own }) => {
      if (isFound(name, wanted)) return [{ kind, name, own, find: '' }]
      const some = own.filter((one) => {
        // A slim one is also found below its size.
        const type = typeName(is, [one.kind, ...(one.tags ?? [])].join('/'))
        return isFound(
          [name, type, one.name, one.mod, one.made_for, whomFor(one)].join(' '),
          wanted,
        )
      })
      return some.length ? [{ kind, name, own: some, find: wanted }] : []
    })
    const found = namesOf(rows.flatMap(({ own }) => own)).filter((name) => bag.fit.has(name))
    return { whom, bag, rows, found: found.length }
  })
  const why = (kind: string, own: Item[]) =>
    kind === SPECIAL
      ? `For ${list([...new Set(own.map(({ made_for }) => made_for!))], 5)}`
      : kind === AWAY
        ? reasons(own)
        : list(namesOf(own))
  return (
    <>
      {parts.map(({ whom, bag, rows, found }) => {
        const open = (kind: string, find: string) => go(bag.key, kind, find, whom)
        const title = bag.title + (whom && ` for ${whom.toLowerCase()}`)
        const beside = rows.filter(({ kind }) => !/\w/.test(kind))
        const off = out(bag.key).filter((name) => bag.fit.has(name)).length
        if (wanted && !rows.length) return null
        return (
          <Part
            key={bag.key + whom}
            title={
              (wanted ? found.toLocaleString('en-US') + ' of ' : '') +
              count(bag.fit.size, bag.what) +
              (whom && ` for ${whom.toLowerCase()}`)
            }
            about={
              [off && `${off} turned off.`, !bag.items.length && 'Your mods have none.']
                .filter(Boolean)
                .join(' ') || undefined
            }
            aside={
              bag.items.length > 0 && (
                <button className="at-btn t-small" onClick={() => open('', wanted)}>
                  {wanted ? 'Show them' : `All ${title.toLowerCase()}`}
                </button>
              )
            }
          >
            {shelves(is, bag.key, rows).map(([heading, cards]) => (
              <section key={heading} className="shelf" aria-label={heading || title}>
                {heading && <h4 className="t-small muted">{heading}</h4>}
                <ul className="tiles large types">
                  {cards.map(({ kind, name, own, find, kids }) => (
                    <li key={kind}>
                      {samples(bag.key, own, bag.draw) ?? <Sign icon="looks" />}
                      <span className="named">
                        <button
                          className="at-link t-strong"
                          onClick={() => open(kind, find)}
                          aria-label={name}
                        >
                          {lastOf(name)}
                        </button>
                        <span className="t-small muted">{number(own)}</span>
                      </span>
                      {kids.length > 0 && (
                        <span className="subs">
                          {kids.map(({ kind, name, own, find }) => (
                            <button
                              key={kind}
                              className="at-link t-small muted"
                              aria-label={`${name}, ${number(own)}`}
                              onClick={() => open(kind, find)}
                            >
                              {lastOf(name)} {number(own)}
                            </button>
                          ))}
                        </span>
                      )}
                    </li>
                  ))}
                </ul>
              </section>
            ))}
            {beside.length > 0 && (
              <ul className="at-facts groups">
                {beside.map(({ kind, name, own, find }) => (
                  <li key={kind}>
                    <button className="at-link t-body" onClick={() => open(kind, find)}>
                      {name}
                    </button>
                    <span className="t-small muted">{why(kind, own)}</span>
                    <span className="t-small muted">{number(own)}</span>
                  </li>
                ))}
              </ul>
            )}
          </Part>
        )
      })}
      {!!wanted && !parts.some(({ rows }) => rows.length) && (
        <p className="t-small muted" role="status">
          Nothing has this name.
        </p>
      )}
    </>
  )
}

/** All of one list, to turn some off and to correct their types. */
export function LookBag({
  is,
  bag,
  start,
  find,
  for: forWhom,
  about,
  out,
  types = {},
  disabled,
  setOut,
  setTags,
}: {
  is: Looks
  bag: Bring
  /** The type that is open first. */
  start: string
  /** What is searched for first. */
  find: string
  /** Whose are shown first. */
  for: string
  about?: ReactNode
  out: string[]
  types: LooksRules['types']
  disabled: boolean
  setOut: (names: string[]) => void
  setTags: (key: Bag | 'files', names: string[], own?: LookTags) => void
}) {
  const { key, what, title, tiles, fit } = bag
  const [whom, setWhom] = useState(forWhom)
  const isTheirs = (one: Item) => !whom || whomFor(one) === whom
  const items = bag.items.filter(isTheirs)
  const [kind, setKind] = useState(start)
  const [mod, setMod] = useState('')
  /** Which one can be corrected now. It stays where it is. */
  const [open, setOpen] = useState({ name: '', at: '' })
  const [query, setQuery] = useState(find)
  /** How many there are to see of a type that has many. */
  const [most, setMost] = useState<Record<string, number>>({})
  // What was off can always be seen, so that it can come back.
  const [stay] = useState(out)
  const there = sorted(is, { ...bag, items })
  const mods = [...new Set(items.flatMap(({ mod }) => mod ?? []))].sort(names.compare)
  const known = new Map<string, Item[]>()
  for (const one of bag.items) known.set(one.name, [...(known.get(one.name) ?? []), one])
  const wanted = query.trim()
  const shown = tiles.filter(({ value, name, words }) => {
    // What is chosen and gone can still be taken back.
    const all = known.get(value)
    return (
      value === open.name ||
      (isFound([name, words, ...(all ?? []).map(whomFor)].join(' '), wanted) &&
        (!all || all.some((one) => isTheirs(one) && isIn(one, kind) && (!mod || one.mod === mod))))
    )
  })
  const files = [...new Set(items.flatMap((one) => (one.mod === mod && one.file) || []))]
  const every = files.map((file) => types.files?.[file])
  /** Gives all of the mod what the user said about this one. */
  const sameFor = ({ name, mod, file }: Item) => {
    const own = types[key]?.[name]
    const all = bag.items.filter((one) => mod && one.mod === mod && one.file)
    const n = namesOf(all).length
    const files = [...new Set(all.map(({ file }) => file!))]
    return (
      own &&
      file &&
      n > 1 && (
        <button
          className="at-btn t-small"
          disabled={disabled}
          {...hint(`What you chose here counts for all of ${mod}`)}
          onClick={() => setTags('files', files, { ...types.files?.[file], ...own })}
        >
          All {n.toLocaleString('en-US')} of this mod
        </button>
      )
    )
  }
  const depth = (main: string) =>
    is.kinds[key].some((one) => one.startsWith(main + '/') && one.split('/').length > 2) ? 2 : 1
  /** Under which heading it stands: its main type, or the ones below the type that is open. */
  const headOf = ({ kind: own, out }: Item) => {
    if (out) return AWAY!
    const parts = own.split('/')
    const below = (own + '/').startsWith(kind + '/') ? kind.split('/').length + 1 : 0
    return parts.slice(0, Math.max(depth(parts[0]!), below)).join('/')
  }
  const sections = new Map<string, Tile[]>()
  for (const tile of shown) {
    const name = tile.value
    const all = known.get(name)
    const one = all?.find((one) => isIn(one, kind)) ?? all?.[0]
    const isOpened = open.name === name
    const at = isOpened ? open.at : one ? headOf(one) : GONE
    const about = one && [
      one.out && `${one.out[0]!.toUpperCase()}${one.out.slice(1)}`,
      typeName(
        is,
        one.kind
          .split('/')
          .slice(at === AWAY ? 0 : at.split('/').length)
          .join('/'),
      ),
      tile.about,
    ]
    sections.set(at, [
      ...(sections.get(at) ?? []),
      !one
        ? tile
        : {
            ...tile,
            about: about!.filter(Boolean).join('. ') || undefined,
            off: one.out ? `Nobody gets it, because it ${one.out}` : tile.off,
            more: (
              <div className="tags">
                {isOpened ? (
                  <>
                    <Tags
                      {...{ is, name, disabled }}
                      bag={key}
                      found={one}
                      own={types[key]?.[name]}
                      set={(own) => setTags(key, [name], own)}
                    />
                    <span className="t-small muted">{decided(key, one)}</span>
                    {sameFor(one)}
                  </>
                ) : (
                  <button
                    className="at-link t-small muted"
                    aria-label={`Change the type of ${name}`}
                    disabled={disabled}
                    onClick={() => setOpen({ name, at })}
                  >
                    Change type
                  </button>
                )}
              </div>
            ),
          },
    ])
  }
  // Those of the open type that are nothing more special come after the others.
  const order = [...is.kinds[key].filter((one) => one !== kind), kind, AWAY, GONE]
  const heads = [...sections].sort(([a], [b]) => order.indexOf(a) - order.indexOf(b))
  const opened = kind && typeName(is, kind) + ' · '
  const headName = (at: string) => {
    if (at === AWAY) return 'Left out'
    if (at === GONE) return 'Not in this profile'
    if (at === kind && sections.size > 1) return 'Others'
    const name = typeName(is, at)
    return opened && name.startsWith(opened) ? name.slice(opened.length) : name
  }
  /** All that were searched for. */
  const those = wanted ? shown.map(({ value }) => value).filter((name) => fit.has(name)) : []
  const on = those.filter((name) => !out.includes(name))
  return (
    <>
      <p className="t-body">
        Press one to turn it off, then nobody gets it by chance. You can still choose it for a group
        or a person.
        {key === 'skins' && ' People who get no other skin keep the one they have now.'}
      </p>
      {mod && files.length > 0 && (
        <Part
          title={`${title} of ${mod}`}
          about="Choose a type only if all of them are the same."
          aside={
            <Tags
              {...{ is, disabled }}
              bag={key}
              name={`all ${title.toLowerCase()} of ${mod}`}
              own={every[0]}
              set={(own) => setTags('files', files, own)}
            />
          }
        />
      )}
      <div className="shelved">
        <Part
          title={count(shown.length, what)}
          about={about}
          aside={
            <>
              <ByWhom
                label={title.toLowerCase()}
                all={bag.items}
                value={whom}
                set={(whom) => {
                  setWhom(whom)
                  setKind('')
                  setMod('')
                }}
              />
              <Select
                label={`Type of ${title.toLowerCase()}`}
                value={kind}
                all={[
                  ['', 'All types'],
                  ...there.map(({ kind, name, own }): [string, string] => [
                    kind,
                    `${name} (${number(own)})`,
                  ]),
                ]}
                set={setKind}
              />
              {mods.length > 0 && (
                <Select
                  label={`Mod of ${title.toLowerCase()}`}
                  value={mod}
                  all={[['', 'All mods'], ...mods.map((mod): [string, string] => [mod, mod])]}
                  set={setMod}
                />
              )}
              {tiles.length > FEW && <Find text={`Find a ${what}`} value={query} set={setQuery} />}
            </>
          }
        >
          {those.length > 1 && (
            <button
              className="at-btn t-small"
              disabled={disabled}
              onClick={() =>
                setOut(on.length ? [...out, ...on] : out.filter((name) => !those.includes(name)))
              }
            >
              Turn {on.length ? 'off' : 'on'} these{' '}
              {(on.length || those.length).toLocaleString('en-US')}
            </button>
          )}
          {!shown.length && (
            <p className="t-small muted" role="status">
              Nothing has this name.
            </p>
          )}
        </Part>
        {heads.map(([at, all]) => {
          const n = most[at] ?? FEW
          const some = all.filter(
            ({ value }, i) => i < n || [open.name, ...out, ...stay].includes(value),
          )
          const name = headName(at)
          return (
            <Part
              key={at}
              title={name}
              aside={<span className="t-small muted">{all.length.toLocaleString('en-US')}</span>}
            >
              <Tiles
                label={`${title}: ${name}`}
                many
                large
                all={some}
                chosen={(name) => fit.has(name) && !out.includes(name)}
                disabled={disabled}
                press={(name) =>
                  setOut(out.includes(name) ? out.filter((one) => one !== name) : [...out, name])
                }
              />
              {all.length > some.length && (
                <button
                  className="at-btn t-small more"
                  onClick={() => setMost({ ...most, [at]: n + FEW })}
                >
                  Show more ({(all.length - some.length).toLocaleString('en-US')})
                </button>
              )}
            </Part>
          )
        })}
      </div>
    </>
  )
}
