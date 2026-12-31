import { useMemo, useState } from 'react'
import type { IconName } from '../icons'
import type { Looks, Sex } from '../looks'
import { Part } from './Bench'
import { Picture, type Pictures } from './Garments'
import { hint } from './Hint'

/** As many figures as fit in one row of the smallest window. */
const ROOM = 12
type Gets = NonNullable<Looks['plan']>['npcs'][number]
/** A guard who is an orc is on both pages. */
export const isIn = (one: Gets, group: string) => one.group === group || one.race === group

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
/** Some people who get a shape that can be drawn. */
export function someOf(people: Gets[], presets: Looks['presets'], round = 0) {
  const drawn = new Set(presets.flatMap(({ name, sex, form }) => (form ? [sex + name] : [])))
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
  const some = useMemo(() => few(all, round, room), [all, round, room])
  if (some.length < 2) return null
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
      <ul className="crowd" aria-label="A few of them">
        {some.map((one) => (
          <li key={one.id}>
            <button
              aria-label={one.name}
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
  ...row
}: {
  is: Looks
  /** Only these. */
  group?: string
  pictures: Pictures
  go: (one: Figure) => void
}) {
  const all = useMemo(() => {
    const people = is.plan?.npcs ?? []
    const own = group === undefined ? people : people.filter((one) => isIn(one, group))
    return someOf(own, is.presets).all.map(({ one, shape, isWoman }) => ({
      ...{ id: one.id, name: one.name, of: shape, about: shape },
      ...{ woman: isWoman, isExample: !!one.example },
    }))
  }, [is, group])
  return <Row {...row} all={all} icon="figure" />
}
