import { useState, type ReactNode } from 'react'
import type { Bag, Looks, LooksRules, LookTags, Tagged } from '../looks'
import { Choices, Part, Select, type Tile } from './Bench'
import { decided, isOf, isOpen, Tags, typeName, typesOf } from './LookTypes'
import { count, list } from './words'

type Item = Tagged & { name: string; places?: string[] }
/** All shapes, all skins or all tattoos that the mods bring. */
export type Bring = {
  key: Bag
  /** One of them. */
  what: string
  title: string
  /** With a picture of each. */
  tiles: Tile[]
  items: Item[]
  /** The names of those that the bodies of this profile can have. */
  fit: Set<string>
}

/** What stands beside the types. */
const [WITHOUT, SPECIAL, AWAY] = ['?', '!', '-']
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
    .map(([why, n]) => `${why[0]!.toUpperCase()}${why.slice(1)}: ${n}`)
    .join('. ')
}
const namesOf = (all: Item[]) => [...new Set(all.map(({ name }) => name))]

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
  /** Opens one type, or all without one. */
  go: (key: Bag, kind?: string) => void
}) {
  const wanted = query.trim().toLowerCase()
  const parts = bags.map((bag) => {
    const rows = sorted(is, bag).flatMap(({ kind, name, own }) => {
      if (name.toLowerCase().includes(wanted)) return [{ kind, name, own }]
      const some = own.filter(({ name }) => name.toLowerCase().includes(wanted))
      return some.length ? [{ kind, name, own: some }] : []
    })
    return { bag, rows }
  })
  const why = (kind: string, own: Item[]) =>
    kind === SPECIAL
      ? `For ${list([...new Set(own.map(({ made_for }) => made_for!))], 5)}`
      : kind === AWAY
        ? reasons(own)
        : list(namesOf(own))
  return (
    <>
      {parts.map(({ bag, rows }) => {
        const off = out(bag.key).filter((name) => bag.fit.has(name)).length
        if (wanted && !rows.length) return null
        return (
          <Part
            key={bag.key}
            title={count(bag.fit.size, bag.what)}
            about={
              [off && `${off} turned off.`, !bag.items.length && 'Your mods have none.']
                .filter(Boolean)
                .join(' ') || undefined
            }
            aside={
              bag.items.length > 0 && (
                <button className="at-btn t-small" onClick={() => go(bag.key)}>
                  All {bag.title.toLowerCase()}
                </button>
              )
            }
          >
            {rows.length > 0 && (
              <ul className="at-facts groups">
                {rows.map(({ kind, name, own }) => (
                  <li key={kind}>
                    <button className="at-link t-body" onClick={() => go(bag.key, kind)}>
                      {name}
                    </button>
                    <span className="t-small muted">{why(kind, own)}</span>
                    <span className="t-small muted">
                      {namesOf(own).length.toLocaleString('en-US')}
                    </span>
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
  about?: ReactNode
  out: string[]
  types: LooksRules['types']
  disabled: boolean
  setOut: (names: string[]) => void
  setTags: (key: Bag | 'files', names: string[], own?: LookTags) => void
}) {
  const { key, what, title, tiles, items, fit } = bag
  const [kind, setKind] = useState(start)
  const [mod, setMod] = useState('')
  /** Which one can be corrected now. It stays where it is. */
  const [open, setOpen] = useState('')
  const there = sorted(is, bag)
  const mods = [...new Set(items.flatMap(({ mod }) => mod ?? []))].sort()
  const known = new Map<string, Item[]>()
  for (const one of items) known.set(one.name, [...(known.get(one.name) ?? []), one])
  const shown = tiles.filter(({ value }) => {
    // What is chosen and gone can still be taken back.
    const all = known.get(value)
    return !all || value === open || all.some((one) => isIn(one, kind) && (!mod || one.mod === mod))
  })
  const files = [...new Set(items.flatMap((one) => (one.mod === mod && one.file) || []))]
  const every = files.map((file) => types.files?.[file])
  const all = shown.map((tile): Tile => {
    const [one] = known.get(tile.value) ?? []
    if (!one) return tile
    const name = tile.value
    return {
      ...tile,
      about: [`${typeName(is, one.kind)}. ${decided(one)}`, tile.about].filter(Boolean).join('. '),
      off: one.out ? `Nobody gets it, because it ${one.out}` : tile.off,
      more: (
        <div className="tags">
          {open === name ? (
            <Tags
              {...{ is, name, disabled }}
              bag={key}
              found={one}
              own={types[key]?.[name]}
              set={(own) => setTags(key, [name], own)}
            />
          ) : (
            <button
              className="at-btn t-small"
              aria-label={`Change the type of ${name}`}
              disabled={disabled}
              onClick={() => setOpen(name)}
            >
              Change type
            </button>
          )}
        </div>
      ),
    }
  })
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
      <Choices
        key={kind + mod}
        title={`${count(shown.length, what)}`}
        about={about}
        label={title}
        find={`Find a ${what}`}
        many
        large
        tools={
          <>
            <Select
              label={`Type of ${title.toLowerCase()}`}
              value={kind}
              all={[
                ['', 'All types'],
                ...there.map(({ kind, name }): [string, string] => [kind, name]),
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
          </>
        }
        all={all}
        chosen={(name) => fit.has(name) && !out.includes(name)}
        seen={(name) => out.includes(name)}
        every={(found) => {
          const those = found.filter((name) => fit.has(name))
          const on = those.filter((name) => !out.includes(name))
          const n = (on.length || those.length).toLocaleString('en-US')
          return (
            those.length > 1 && (
              <button
                className="at-btn t-small more"
                disabled={disabled}
                onClick={() =>
                  setOut(on.length ? [...out, ...on] : out.filter((name) => !those.includes(name)))
                }
              >
                Turn {on.length ? 'off' : 'on'} these {n}
              </button>
            )
          )
        }}
        disabled={disabled}
        press={(name) =>
          setOut(out.includes(name) ? out.filter((one) => one !== name) : [...out, name])
        }
      />
    </>
  )
}
