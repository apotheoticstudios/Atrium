import { useEffect, useRef, useState, type CSSProperties, type RefObject } from 'react'
import type {
  ClothingMod,
  ClothingModel,
  ClothingPicture,
  ClothingRules,
  ClothingTypes,
  Garment,
  Kind,
} from '../clothing'
import { Icon, type IconName } from '../icons'
import { Choices, Tiles, TURN, type Tile } from './Bench'
import { hint } from './Hint'
import { iconOf, isBelow, isForBody, KindBar, kindName, split } from './Kinds'

/** What the files of the Creation Club with clothes are called in the game. */
const CREATIONS: Record<string, string> = {
  asvsse001: 'Ghosts of the Tribunal',
  bgssse008: 'Sunder & Wraithguard',
  bgssse014: 'Arcane Accessories',
  bgssse020: 'The Gray Cowl Returns!',
  bgssse021: "Lord's Mail",
  bgssse025: 'Saints & Seducers',
  bgssse031: "Dead Man's Dread",
  bgssse037: 'Rare Curios',
  bgssse040: 'Goblins',
  bgssse041: 'Netch Leather Armor',
  bgssse050: 'Alternative Armors - Daedric Plate',
  bgssse051: 'Alternative Armors - Daedric Mail',
  bgssse052: 'Alternative Armors - Iron',
  bgssse053: 'Alternative Armors - Leather',
  bgssse054: 'Alternative Armors - Orcish Plate',
  bgssse055: 'Alternative Armors - Orcish Scaled',
  bgssse056: 'Alternative Armors - Silver',
  bgssse057: 'Alternative Armors - Stalhrim Fur',
  bgssse058: 'Alternative Armors - Steel Soldier',
  bgssse059: 'Alternative Armors - Dragon Plate',
  bgssse060: 'Alternative Armors - Dragonscale',
  bgssse061: 'Alternative Armors - Dwarven Plate',
  bgssse062: 'Alternative Armors - Dwarven Mail',
  bgssse063: 'Alternative Armors - Ebony Plate',
  bgssse064: 'Alternative Armors - Elven Hunter',
  bgssse067: 'The Cause',
  bgssse068: 'Bloodchill Manor',
  bgssse069: 'The Contest',
  cbhsse001: 'Fearsome Fists',
  edhsse001: 'Nordic Jewelry',
  edhsse002: 'Spell Knight Armor',
  edhsse003: 'Redguard Elite Armaments',
  ffbsse001: 'Civil War Champions',
  fsvsse001: "Adventurer's Backpack",
  mtysse001: 'Divine Crusader',
  mtysse002: 'Vigil Enforcer Armor Set',
  pewsse002: 'Arms of Chaos',
  twbsse001: 'Forgotten Seasons',
  vsvsse001: 'Saturalia Holiday Pack',
  vsvsse003: 'Necromantic Grimoire',
}
/** What a mod is called, also if it is no mod of the library. */
export function title({ name, title }: Pick<ClothingMod, 'name' | 'title'>) {
  if (title) return title
  const file = name.replace(/\.es[mpl]$/i, '')
  const [, code, rest] = /^cc([a-z]+\d{3})[-_](.+)$/i.exec(file) ?? []
  return code && rest ? (CREATIONS[code.toLowerCase()] ?? `Creation Club: ${nameOf(rest)}`) : file
}
/** Outfits only have a name such as `SteelGuardOutfit`, for the one who made the mod. */
export function nameOf(name: string) {
  if (/\s/.test(name) || !/[\p{Ll}\p{Lo}\d]\p{Lu}|_/u.test(name)) return name
  const words = name
    .replace(/_+/g, ' ')
    .replace(/([\p{Ll}\p{Lo}\d])(?=\p{Lu})/gu, '$1 ')
    .replace(/(\p{Lu})(?=\p{Lu}\p{Ll})/gu, '$1 ')
    .trim()
  const short = words.replace(/( (outfit|set))+$/i, '')
  return short.charAt(0).toUpperCase() + short.slice(1)
}

/** It goes with clothes, such as gloves and hats. An outfit has no place. */
export const isOver = ({ place }: Garment) => !!place && place !== 'body'

/** A mod often has a coat as a piece and as an outfit. Both have one name, and look the same. */
export function alike<One extends Garment>(all: One[]) {
  const found: { name: string; all: One[] }[] = []
  const named = new Map<string, typeof found>()
  for (const one of all) {
    const name = nameOf(one.name)
    // Gloves can have the name of the outfit that they are made for.
    const short = name.replace(/ (outfit|set)$/i, '').toLowerCase()
    // A "T-Shirt" is a `TShirt` too.
    const key = (short.replace(/[\s'-]/g, '') || short) + (isOver(one) ? one.place : '')
    const own = named.get(key) ?? []
    named.set(key, own)
    // Two that are written the same are two things, such as a "Fur Armor" with and without sleeves.
    const same = own.find(({ all }) => !all.some((other) => other.name === one.name))
    if (same) {
      same.all.push(one)
      // A piece has the name that the game shows.
      if (one.place) same.name = name
      continue
    }
    const first = { name, all: [one] }
    own.push(first)
    found.push(first)
  }
  return found
}

export type Own = Garment & {
  mod: string
  /** What that mod is called. */
  from: string
  game: boolean
  kind?: Kind
  /** Why the program does not know its type. */
  why?: string
  /** It is made for creatures. */
  creature?: boolean
  /** The user said that it is for nobody. */
  left: boolean
}
/** What the clothes of a mod are, with what the user says about each and about the whole mod. */
export function sorted(
  types: ClothingTypes,
  is: ClothingMod,
  clothes: ClothingRules['clothes'],
): Own[] {
  const { name: mod, game, clothes: own, unsorted, creatures = [] } = is
  const from = game ? 'Skyrim' : title(is)
  const whole = clothes[mod]
  const all: (Garment & Partial<Own>)[] = [
    ...Object.entries(own).flatMap(([kind, all]) => all.map((one) => ({ ...one, kind }))),
    ...Object.entries(unsorted).flatMap(([why, all]) => all.map((one) => ({ ...one, why }))),
    ...creatures.map((one) => ({ ...one, creature: true })),
  ]
  /** Whoever calls a whole mod fine does not mean its hats, its underwear and what is skimpy. */
  const usual = (one: Garment, kind?: Kind) => {
    if (!whole || (kind ? !isForBody(types, kind) : isOver(one))) return kind
    const skimpy = !!kind && split(types, kind).skimpy && !split(types, whole).skimpy
    return skimpy ? whole.replace(/^[^/]+/, '$&/skimpy') : whole
  }
  return all.map(({ kind, ...one }) => {
    const said = clothes[one.id]
    const now = one.creature ? undefined : (said ?? usual(one, kind))
    return { ...one, mod, from, game, kind: now, left: whole === null || said === null }
  })
}
/** All that somebody can wear. What is in the game already comes last, and creatures after that. */
export const garments = (all: Own[][]) =>
  all
    .flatMap((own) => alike(own.filter(({ left }) => !left)).map(({ all }) => all[0]!))
    .sort((a, b) => +!!a.creature - +!!b.creature || +a.game - +b.game)

/** How many pictures one question is about. Each has to be drawn the first time. */
const AT_ONCE = 12
/** It asks again after so many milliseconds, if the program could not answer. */
const AGAIN = [1000, 3000, 9000]
type Views = Pick<ClothingPicture, 'women' | 'men' | 'why'>
/** Clothes that somebody wants to turn around. */
type Turning = {
  of: string
  name: string
  woman?: boolean | null
  /** How heavy they are, if it is a shape of somebody. */
  weight?: number
}
/** Pictures of what is on the screen. While the game folder changes, there are none. */
export function usePictures(
  ask: (things: string[]) => Promise<Views[]>,
  busy: boolean,
  model?: (thing: string, woman: boolean, weight?: number) => Promise<ClothingModel>,
) {
  const [turning, turn] = useState<Turning>()
  const [all, setAll] = useState(() => new Map<string, Views | null>())
  const known = useRef(new Set<string>())
  const wanted = useRef<string[]>([])
  /** Where each of these is on the screen. Two tiles can show the same thing. */
  const places = useRef(new Map<string, Set<object>>())
  const works = useRef(false)
  const off = useRef(busy)
  off.current = busy
  const here = useRef(true)
  useEffect(() => {
    here.current = true
    return () => void (here.current = false)
  }, [])
  useEffect(() => {
    if (busy) return
    // The files can be others now, so it asks again for what is on the screen.
    wanted.current = [...places.current].flatMap(([id, own]) => (own.size ? id : []))
    known.current = new Set(wanted.current)
    if (wanted.current.length && !works.current) void work()
  }, [busy])
  async function work() {
    works.current = true
    // All that came to the screen together goes into one question.
    await null
    let failed = 0
    while (wanted.current.length && here.current && !off.current) {
      // What came last is what somebody looks at now.
      const some = wanted.current.splice(-AT_ONCE)
      const got = await ask(some).catch(() => undefined)
      if (got) failed = 0
      // Until it gives up, the place still looks like waiting.
      else if (failed < AGAIN.length) {
        wanted.current.push(...some)
        await new Promise((done) => setTimeout(done, AGAIN[failed++]))
        continue
      }
      setAll((old) => new Map([...old, ...some.map((id, i) => [id, got?.[i] ?? null] as const)]))
      if (got) continue
      // It asks again with the next one that somebody looks at, or once the game is ready.
      wanted.current.push(...some)
      break
    }
    works.current = false
  }
  return {
    all,
    /** Only for what can be seen in 3D. `turn` opens it. */
    ...(model && { model, turning, turn }),
    want: (id: string, place: object) => {
      places.current.set(id, (places.current.get(id) ?? new Set()).add(place))
      if (known.current.has(id)) return
      known.current.add(id)
      wanted.current.push(id)
      if (!works.current && !off.current) void work()
    },
    /** It is not on the screen any more. */
    drop: (id: string, place: object) => {
      const own = places.current.get(id)
      own?.delete(place)
      if (own?.size || !wanted.current.includes(id)) return
      wanted.current = wanted.current.filter((one) => one !== id)
      known.current.delete(id)
    },
  }
}
export type Pictures = ReturnType<typeof usePictures>

/** Opens these clothes in 3D. Nothing if there is nothing to see. */
export function turnOf({ all, turn }: Pictures, one: Omit<Turning, 'of'> & { of?: string }) {
  const { of, ...more } = one
  const views = of ? all.get(of) : undefined
  return turn && (views?.men || views?.women) ? () => turn({ of: of!, ...more }) : undefined
}

/** A symbol in the place of a picture. */
export const Sign = ({ icon }: { icon: IconName }) => (
  <span className="picture" aria-hidden="true">
    <Icon name={icon} />
  </span>
)
/** A figure as on a sign, slimmer or wider by this many percent. It is much plainer than anybody. */
export const Figure = ({ size = 0, woman }: { size?: number; woman?: boolean }) => (
  <span
    className="picture figure"
    aria-hidden="true"
    style={{ '--wide': Math.max(0.55, Math.min(1.5, 1 + size / 35)) } as CSSProperties}
  >
    <Icon name={woman ? 'woman' : 'figure'} />
  </span>
)

/** Clothes or a tattoo, without anybody in them. The name of the thing always stands beside it. */
export function Picture({
  of,
  name,
  woman,
  icon = 'clothing',
  pictures,
}: {
  /** Nothing if there is no single thing to show. */
  of?: string
  /** If it can be pressed, to turn it around in 3D. This cannot be inside of a button. */
  name?: string
  /** Who wears it. Nothing if it can be both. */
  woman?: boolean | null
  /** Instead of a picture, if there is none. */
  icon?: IconName
  pictures: Pictures
}) {
  const { all, want, drop } = pictures
  const box = useRef<HTMLElement>(null)
  const turn = name ? turnOf(pictures, { of, name, woman }) : undefined
  useEffect(() => {
    if (!of) return
    const place = box.current!
    const watch = new IntersectionObserver((seen) =>
      seen.at(-1)!.isIntersecting ? want(of, place) : drop(of, place),
    )
    watch.observe(place)
    return () => {
      watch.disconnect()
      drop(of, place)
    }
  }, [of, !turn])
  const one = of ? all.get(of) : null
  const src = woman === false ? (one?.men ?? one?.women) : (one?.women ?? one?.men)
  const inside = src ? <img src={src} alt="" /> : one === null || one ? <Icon name={icon} /> : null
  return turn ? (
    <button
      ref={box as RefObject<HTMLButtonElement>}
      className="picture"
      aria-label={`Turn ${name} around`}
      {...hint(TURN)}
      onClick={turn}
    >
      {inside}
    </button>
  ) : (
    <span ref={box} className={'picture' + (one === undefined ? ' waits' : '')} aria-hidden="true">
      {inside}
    </span>
  )
}

/** Where something is worn. */
const PLACES: Record<string, [string, IconName]> = {
  head: ['Hats and helmets', 'hood'],
  hands: ['Gloves', 'gloves'],
  feet: ['Shoes', 'boots'],
  neck: ['Around the neck', 'necklace'],
  back: ['Cloaks and bags', 'cloak'],
  ring: ['Rings', 'ring'],
  shield: ['Shields', 'shield'],
  other: ['Other', 'bag'],
}
/** What is no type, but stands beside them. */
export const CREATURES = '*creatures'
export const madeForCreatures = (n: number): Tile => ({
  value: CREATURES,
  name: 'Made for creatures',
  about: n.toLocaleString('en-US'),
  picture: <Icon name="wolf" />,
})

/** Single things to choose from, all with a picture. */
export function Pick({
  title: name = 'Clothes',
  find = 'Find clothes or a mod',
  label,
  types,
  kinds,
  all,
  known,
  bare,
  rank = () => 0,
  chosen,
  first,
  woman,
  pictures,
  ...rest
}: {
  title?: string
  about?: string
  find?: string
  label: string
  types: ClothingTypes
  /** It goes by the types, and otherwise by the places. */
  kinds?: boolean
  all: Own[]
  /** What there is of all mods, also what nobody can have. */
  known: Own[][]
  /** What covers too little, so that nobody gets it by chance. */
  bare: (id: string) => boolean
  /** What suits them comes first, with the smallest number. It may not depend on what they get, or
   * the clothes would change places under the mouse. */
  rank?: (one: Own) => number
  chosen: string[]
  /** What stands before the clothes. */
  first?: Tile
  woman?: boolean | null
  pictures: Pictures
  many: boolean
  disabled: boolean
  press: (value: string) => void
}) {
  const [sort, setSort] = useState('')
  const isOf = (one: Own) =>
    sort === CREATURES
      ? !!one.creature
      : kinds
        ? !!one.kind && isBelow(sort, one.kind)
        : one.place === sort
  const beasts = all.filter(({ creature }) => creature).length
  const more = beasts ? [madeForCreatures(beasts)] : []
  const there = Object.entries(PLACES).flatMap(([place, [name, icon]]): Tile[] => {
    const n = all.filter((one) => one.place === place).length
    const about = n.toLocaleString('en-US')
    return n ? [{ value: place, name, about, picture: <Icon name={icon} /> }] : []
  })
  const bar = kinds ? (
    <KindBar
      {...{ types, all, more }}
      label={`Types of ${name.toLowerCase()}`}
      chosen={sort}
      set={setSort}
    />
  ) : (
    there.length + beasts > 1 && (
      <div className="bar">
        <Tiles
          small
          label="Where it is worn"
          all={[
            { value: '', name: 'All', about: all.length.toLocaleString('en-US') },
            ...[...there, ...more],
          ]}
          chosen={(value) => value === sort}
          press={setSort}
        />
      </div>
    )
  )
  // One that is chosen can be the other one of two that look the same.
  const others = chosen
    .filter((id) => !all.some((one) => one.id === id))
    .map((id) => [id, known.flat().find((one) => one.id === id)] as const)
  const tiles = [...others.flatMap(([, one]) => (one && !one.left ? [one] : [])), ...all]
    .sort((a, b) => rank(a) - rank(b))
    .filter((one) => !sort || isOf(one) || chosen.includes(one.id))
    .map((one) => {
      const { id, name, from, kind, place, creature } = one
      const is = pictures.all.get(id)
      const only =
        is?.why && !is.why.startsWith('has no mesh for')
          ? ''
          : woman === false && is?.women && !is.men
            ? 'women'
            : woman && is?.men && !is.women
              ? 'men'
              : ''
      const about = [
        only && `Only for ${only}`,
        creature && 'Made for creatures, so it can look broken',
        bare(id) && 'Too revealing',
        one.for && `Made for ${one.for}`,
        from,
      ]
      return {
        value: id,
        name: nameOf(name),
        about: about.filter(Boolean).join('. '),
        words: [name, kind && kindName(types, kind), place && PLACES[place]?.[0]].join(' '),
        picture: <Picture of={id} woman={woman} icon={iconOf(kind, place)} pictures={pictures} />,
        turn: turnOf(pictures, { of: id, name: nameOf(name), woman }),
        off: only && `It is only made for ${only}`,
      }
    })
  const gone = others.flatMap(([id, one]) =>
    one?.left
      ? [{ value: id, name: nameOf(one.name), about: 'You left it out' }]
      : one
        ? []
        : [{ value: id, name: 'Not here now', about: id.split('~')[1] }],
  )
  return (
    <Choices
      {...rest}
      title={name}
      label={label}
      find={find}
      large
      bar={bar}
      all={[...(first ? [first] : []), ...gone, ...tiles]}
      chosen={(value) => (value === first?.value ? !chosen.length : chosen.includes(value))}
    />
  )
}
