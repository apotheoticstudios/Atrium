import { useEffect, useRef, useState } from 'react'
import type { Clothing, ClothingPicture, ClothingRules, Garment, Kind } from '../clothing'
import { Icon } from '../icons'
import { Choices, Select, type Tile } from './Bench'

export const KINDS: Record<Kind, string> = {
  strong: 'Strong armour',
  heavy: 'Heavy armour',
  light: 'Light armour',
  robes: 'Robes',
  fine: 'Fine clothes',
  simple: 'Simple clothes',
}
export const kinds = Object.entries(KINDS) as [Kind, string][]
export const title = (plugin: string) => plugin.replace(/\.es[mpl]$/i, '')
/** Why the program cannot sort clothes that somebody can wear all the same, such as a plain coat. */
const WEARABLE = [
  'nothing says if it is fine or simple',
  'its name says fine and simple',
  'it has pieces of several kinds',
]
/** Outfits only have a name such as `SteelGuardOutfit`, for the one who made the mod. */
export function nameOf(name: string) {
  if (!/^\w*([a-z\d][A-Z]|_)\w*$/.test(name)) return name
  const words = name
    .replace(/_+/g, ' ')
    .replace(/([a-z\d])(?=[A-Z])/g, '$1 ')
    .replace(/([A-Z])(?=[A-Z][a-z])/g, '$1 ')
    .trim()
  const short = words.replace(/( (outfit|set))+$/i, '')
  return short.charAt(0).toUpperCase() + short.slice(1)
}

/** A mod often has a coat as a piece and as an outfit. Both have one name, and look the same. */
export function alike(all: Garment[]) {
  const found = new Map<string, Garment[]>()
  for (const one of all) {
    const same = found.get(nameOf(one.name))
    if (same) same.push(one)
    else found.set(nameOf(one.name), [one])
  }
  return [...found].map(([name, all]) => ({ name, ids: all.map(({ id }) => id) }))
}

type Own = Garment & { mod: string; game: boolean; kind?: Kind }
/** All that somebody can wear for the day. What is in the game already comes last. */
export function garments({ mods }: Clothing, clothes: ClothingRules['clothes']): Own[] {
  const all = mods.flatMap(({ name: mod, game, clothes: own = {}, unsorted = {} }) => [
    ...kinds.flatMap(([kind]) => (own[kind] ?? []).map((one) => ({ ...one, mod, game, kind }))),
    ...WEARABLE.flatMap((why) => (unsorted[why] ?? []).map((one) => ({ ...one, mod, game }))),
  ])
  const seen = new Set<string>()
  return all
    .filter(({ id, name, mod }) => {
      if (clothes[id] === null || (!clothes[id] && clothes[mod] === null)) return false
      const same = mod + '\n' + nameOf(name)
      return !seen.has(same) && seen.add(same)
    })
    .sort((a, b) => +a.game - +b.game)
}

/** How many pictures one question is about. Each has to be drawn the first time. */
const AT_ONCE = 12
/** Pictures of the clothes that are on the screen. */
export function usePictures(ask: (things: string[]) => Promise<ClothingPicture[]>) {
  const [all, setAll] = useState(() => new Map<string, ClothingPicture | null>())
  const known = useRef(new Set<string>())
  const wanted = useRef<string[]>([])
  const works = useRef(false)
  const here = useRef(true)
  useEffect(() => {
    here.current = true
    return () => void (here.current = false)
  }, [])
  async function work() {
    works.current = true
    // All that came to the screen together goes into one question.
    await null
    while (wanted.current.length && here.current) {
      // What came last is what somebody looks at now.
      const some = wanted.current.splice(-AT_ONCE)
      const got = await ask(some).catch(() => [])
      setAll((old) => new Map([...old, ...some.map((id, i) => [id, got[i] ?? null] as const)]))
    }
    works.current = false
  }
  return {
    all,
    want: (id: string) => {
      if (known.current.has(id)) return
      known.current.add(id)
      wanted.current.push(id)
      if (!works.current) void work()
    },
  }
}
export type Pictures = ReturnType<typeof usePictures>

/** Clothes in plain grey, without anybody in them. The name of the thing always stands beside it. */
export function Picture({
  of,
  woman,
  pictures: { all, want },
}: {
  /** Nothing if there is no single thing to show. */
  of?: string
  /** Who wears it. Nothing if it can be both. */
  woman?: boolean | null
  pictures: Pictures
}) {
  useEffect(() => {
    if (of) want(of)
  }, [of])
  const one = of ? all.get(of) : null
  const src = woman === false ? (one?.men ?? one?.women) : (one?.women ?? one?.men)
  return (
    <span className={'picture' + (one === undefined ? ' waits' : '')} aria-hidden="true">
      {src ? <img src={src} alt="" /> : one === null || one ? <Icon name="clothing" /> : null}
    </span>
  )
}

/** Single outfits to choose from, all with a picture. */
export function Pick({
  label,
  all,
  chosen,
  first,
  woman,
  pictures,
  ...more
}: {
  label: string
  all: Own[]
  chosen: string[]
  /** What stands before the clothes. */
  first?: Tile
  woman?: boolean | null
  pictures: Pictures
  many: boolean
  disabled: boolean
  press: (value: string) => void
}) {
  const [kind, setKind] = useState('')
  const there = kinds.filter(([kind]) => all.some((one) => one.kind === kind))
  const tiles = all
    .filter((one) => !kind || one.kind === kind || chosen.includes(one.id))
    .map(({ id, name, mod, game, kind }) => {
      const is = pictures.all.get(id)
      const from = game ? 'Skyrim' : title(mod)
      return {
        value: id,
        name: nameOf(name),
        about: from,
        words: `${name} ${kind ? KINDS[kind] : ''}`,
        picture: <Picture of={id} woman={woman} pictures={pictures} />,
        off:
          woman === false && is?.women && !is.men
            ? 'It is only made for women'
            : woman && is?.men && !is.women
              ? 'It is only made for men'
              : undefined,
      }
    })
  const gone = chosen
    .filter((id) => !all.some((one) => one.id === id))
    .map((id) => ({ value: id, name: 'Not there any more', about: id.split('~')[1] }))
  return (
    <Choices
      {...more}
      key={kind}
      title="Clothes"
      label={label}
      find="Find clothes or a mod"
      large
      tools={
        there.length > 1 && (
          <Select
            label="Kind of clothes"
            value={kind}
            all={[['', 'All kinds'], ...there]}
            set={setKind}
          />
        )
      }
      all={[...(first ? [first] : []), ...gone, ...tiles]}
      chosen={(value) => (value === first?.value ? !chosen.length : chosen.includes(value))}
    />
  )
}
