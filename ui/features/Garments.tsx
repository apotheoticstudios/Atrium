import { useEffect, useRef, useState, type CSSProperties, type RefObject } from 'react'
import type {
  ClothingMod,
  ClothingModel,
  ClothingPicture,
  ClothingRules,
  Garment,
  Kind,
} from '../clothing'
import { Icon, type IconName } from '../icons'
import { Choices, Select, TURN, type Tile } from './Bench'
import { hint } from './Hint'

export const KINDS: Record<Kind, string> = {
  strong: 'Strong armour',
  heavy: 'Heavy armour',
  light: 'Light armour',
  robes: 'Robes',
  fine: 'Fine clothes',
  simple: 'Simple clothes',
}
export const kinds = Object.entries(KINDS) as [Kind, string][]
export const title = ({ name, title }: Pick<ClothingMod, 'name' | 'title'>) =>
  title ?? name.replace(/\.es[mpl]$/i, '')
/** Why it can be fine or simple clothes. */
export const FINE_OR_SIMPLE = 'nothing says if it is fine or simple'
/** Why the program cannot sort clothes that somebody can wear all the same, such as a plain coat. */
const WEARABLE = [
  FINE_OR_SIMPLE,
  'its name says fine and simple',
  'it has pieces of several kinds',
  'it is one of a kind, such as an artifact or something for a quest',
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
export function alike<One extends Garment>(all: One[]) {
  const found: { name: string; all: One[] }[] = []
  const named = new Map<string, typeof found>()
  for (const one of all) {
    const name = nameOf(one.name)
    const key = name.replace(/ (outfit|set)$/i, '').toLowerCase()
    const own = named.get(key) ?? []
    named.set(key, own)
    // Two that are written the same are two things, such as a "Fur Armor" with and without sleeves.
    const same = own.find(({ all }) => !all.some((other) => other.name === one.name))
    if (same) {
      same.all.push(one)
      continue
    }
    const first = { name, all: [one] }
    own.push(first)
    found.push(first)
  }
  return found
}

type Own = Garment & {
  mod: string
  /** What that mod is called. */
  from: string
  game: boolean
  kind?: Kind
  /** Why the program does not know its kind. */
  why?: string
  /** The user said that it is for nobody. */
  left: boolean
}
/** What the clothes of a mod are, with what the user says about each and about the whole mod. */
export function sorted(is: ClothingMod, clothes: ClothingRules['clothes']): Own[] {
  const { name: mod, game, clothes: own = {}, unsorted = {} } = is
  const from = game ? 'Skyrim' : title(is)
  const whole = clothes[mod]
  const all: (Garment & { kind?: Kind; why?: string })[] = [
    ...kinds.flatMap(([kind]) => (own[kind] ?? []).map((one) => ({ ...one, kind }))),
    ...Object.entries(unsorted).flatMap(([why, all]) => all.map((one) => ({ ...one, why }))),
  ]
  return all.map(({ kind, ...one }) => {
    const said = clothes[one.id]
    // Whoever calls a whole mod fine does not mean its underwear.
    const usual = !one.why || WEARABLE.includes(one.why) ? (whole ?? kind) : undefined
    return { ...one, mod, from, game, kind: said ?? usual, left: whole === null || said === null }
  })
}
/** Whether its place is with those that the user said the kind of, all together. */
export const isPlaced = ({ why, mod }: Own, clothes: ClothingRules['clothes']) =>
  !why || (!!clothes[mod] && WEARABLE.includes(why))
/** All that somebody can wear for the day. What is in the game already comes last. */
export const garments = (all: Own[][]) =>
  all
    .flatMap((own) => {
      const can = ({ left, kind, why = '' }: Own) => !left && (!!kind || WEARABLE.includes(why))
      return alike(own.filter(can)).map(({ all }) => all[0]!)
    })
    .sort((a, b) => +a.game - +b.game)

/** How many pictures one question is about. Each has to be drawn the first time. */
const AT_ONCE = 12
type Views = Pick<ClothingPicture, 'women' | 'men' | 'why'>
/** Clothes that somebody wants to turn around. */
type Turning = { of: string; name: string; woman?: boolean | null }
/** Pictures of what is on the screen. While the game folder changes, there are none. */
export function usePictures(
  ask: (things: string[]) => Promise<Views[]>,
  busy: boolean,
  model?: (thing: string, woman: boolean) => Promise<ClothingModel>,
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
    while (wanted.current.length && here.current) {
      // What came last is what somebody looks at now.
      const some = wanted.current.splice(-AT_ONCE)
      const got = await ask(some).catch(() => undefined)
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

/** Single outfits to choose from, all with a picture. */
export function Pick({
  title: name = 'Clothes',
  find = 'Find clothes or a mod',
  label,
  all,
  known,
  bare,
  chosen,
  first,
  woman,
  pictures,
  ...more
}: {
  title?: string
  about?: string
  find?: string
  label: string
  all: Own[]
  /** What there is of all mods, also what nobody can have. */
  known: Own[][]
  /** What covers too little, so that nobody gets it by chance. */
  bare: (id: string) => boolean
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
  // One that is chosen can be the other one of two that look the same.
  const others = chosen
    .filter((id) => !all.some((one) => one.id === id))
    .map((id) => [id, known.flat().find((one) => one.id === id)] as const)
  const tiles = [...others.flatMap(([, one]) => (one && !one.left ? [one] : [])), ...all]
    .filter((one) => !kind || one.kind === kind || chosen.includes(one.id))
    .map(({ id, name, from, kind }) => {
      const is = pictures.all.get(id)
      return {
        value: id,
        name: nameOf(name),
        about: bare(id) ? `Covers too little. ${from}` : from,
        words: `${name} ${kind ? KINDS[kind] : ''}`,
        picture: <Picture of={id} woman={woman} icon={kind} pictures={pictures} />,
        turn: turnOf(pictures, { of: id, name: nameOf(name), woman }),
        off:
          is?.why && !is.why.startsWith('has no mesh for')
            ? undefined
            : woman === false && is?.women && !is.men
              ? 'It is only made for women'
              : woman && is?.men && !is.women
                ? 'It is only made for men'
                : undefined,
      }
    })
  const gone = others.flatMap(([id, one]) =>
    one?.left
      ? [{ value: id, name: nameOf(one.name), about: 'You left it out' }]
      : one
        ? []
        : [{ value: id, name: 'Not there any more', about: id.split('~')[1] }],
  )
  return (
    <Choices
      {...more}
      title={name}
      label={label}
      find={find}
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
