import { useMemo, useState, type KeyboardEvent } from 'react'
import type { IconName } from '../icons'
import type { Looks, Sex } from '../looks'
import type { TagNames } from '../people'
import { Part } from './Bench'
import { Picture, type Pictures } from './Garments'
import { hint } from './Hint'

/** As many figures as fit in one row of the smallest window. */
const ROOM = 12
type Gets = NonNullable<Looks['plan']>['npcs'][number]
/** If they have one of these tags of each kind, as the programs for NPCs see it. */
export function fits(one: Gets, tags: string[], names: TagNames | undefined) {
  const kindOf = (id: string) =>
    Object.entries(names ?? {}).find(([, all]) => all.some(([own]) => own === id))?.[0]
  return tags.every((id) =>
    tags.some((other) => kindOf(other) === kindOf(id) && one.tags?.includes(other)),
  )
}
/** A guard who is an orc is on both pages. */
export const isIn = (one: Gets, group: string, tags?: string[], names?: TagNames) =>
  tags ? fits(one, tags, names) : one.group === group || one.race === group

/** The same number for the same text each time. */
const dice = (text: string) => {
  let number = 2166136261
  for (let i = 0; i < text.length; i++) number = Math.imul(number ^ text.charCodeAt(i), 16777619)
  return (number ^ (number >>> 15)) >>> 0
}
/** Some of these, always the same ones in each round. */
const few = <One extends { id: string }>(all: One[], round: number, room = ROOM) =>
  all
    .map((one) => ({ one, at: dice(round + one.id) }))
    .sort((a, b) => a.at - b.at)
    .slice(0, room)
    .map(({ one }) => one)
/** A shape on somebody of this weight, for its picture. Without a weight it is somebody heavy, as in BodySlide. */
export const weighing = (shape: string, weight?: number) =>
  weight === undefined ? shape : `${shape}\t${weight}`
/** Some people who get a shape that can be drawn. */
export function someOf(people: Gets[], presets: Looks['presets'], round = 0) {
  const sized = presets.filter(({ size }) => size !== undefined)
  const drawn = new Set(sized.map(({ name, sex }) => sex + name))
  const has = (sex: Sex, shape?: string | null) => drawn.has(sex + shape)
  const all = people.flatMap((one) => {
    const shape = one.example ?? one.shape
    const isWoman = one.woman ?? has('female', shape)
    return shape && has(isWoman ? 'female' : 'male', shape)
      ? [{ id: one.id, one, shape, isWoman }]
      : []
  })
  return { all, some: few(all, round) }
}

/** Somebody in a row, and what is drawn for them. */
export type Figure = {
  id: string
  name: string
  of: string
  about: string
  woman?: boolean | null
  /** The game chooses for each of these. */
  isExample: boolean
}
/** A few of these people in a row, which shows what the numbers and choices do. */
export function Row({
  all,
  room = ROOM,
  icon,
  pictures,
  go,
}: {
  /** The same list as long as nobody changes. */
  all: Figure[]
  /** Fewer if their pictures are wide. */
  room?: number
  icon: IconName
  pictures: Pictures
  go: (one: Figure) => void
}) {
  const [round, setRound] = useState(0)
  // The Tab key stops once here, and the arrows go on from there.
  const [at, setAt] = useState(0)
  const some = useMemo(() => few(all, round, room), [all, round, room])
  if (some.length < 2) return null
  const stop = Math.min(at, some.length - 1)
  function onKeyDown(e: KeyboardEvent<HTMLUListElement>) {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    if (!step) return
    const next = (stop + step + some.length) % some.length
    e.currentTarget.querySelectorAll('button')[next]?.focus()
    e.preventDefault()
  }
  return (
    <Part
      title="A few of them"
      about={
        'Press one to open their page.' +
        (some.some(({ isExample }) => isExample)
          ? ' The game chooses for each guard and bandit, so those are examples.'
          : '')
      }
      aside={
        all.length > room && (
          <button className="at-btn t-small" onClick={() => setRound(round + 1)}>
            Show others
          </button>
        )
      }
    >
      <ul className="crowd" role="toolbar" aria-label="A few of them" onKeyDown={onKeyDown}>
        {some.map((one, i) => (
          <li key={one.id} role="none">
            <button
              aria-label={one.name}
              tabIndex={i === stop ? 0 : -1}
              onFocus={() => setAt(i)}
              {...hint(`${one.name}: ${one.about}`)}
              onClick={() => go(one)}
            >
              <Picture of={one.of} woman={one.woman} icon={icon} pictures={pictures} />
            </button>
          </li>
        ))}
      </ul>
    </Part>
  )
}

/** The same for people as plain figures with their shapes. */
export function Crowd({
  is,
  group,
  tags,
  ...row
}: {
  is: Looks
  /** Only these, or those with these tags. */
  group?: string
  tags?: string[]
  pictures: Pictures
  go: (one: Figure) => void
}) {
  const all = useMemo(() => {
    const people = is.plan?.npcs ?? []
    const own =
      group === undefined ? people : people.filter((one) => isIn(one, group, tags, is.kinds.tags))
    return someOf(own, is.presets).all.map(({ one, shape, isWoman }) => ({
      ...{ id: one.id, name: one.name, of: weighing(shape, one.weight), about: shape },
      ...{ woman: isWoman, isExample: !!one.example },
    }))
  }, [is, group, tags])
  return <Row {...row} all={all} icon="figure" />
}
