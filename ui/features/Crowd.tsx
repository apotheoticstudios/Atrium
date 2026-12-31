import { useMemo, useState } from 'react'
import type { Looks, Sex } from '../looks'
import { Part } from './Bench'
import { Picture, type Pictures } from './Garments'
import { hint } from './Hint'

/** As many as fit in one row of the smallest window. */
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
/** Some people who get a shape that can be drawn, always the same ones in each round. */
export function someOf(people: Gets[], presets: Looks['presets'], round = 0) {
  const drawn = new Set(presets.flatMap(({ name, sex, form }) => (form ? [sex + name] : [])))
  const has = (sex: Sex, shape?: string | null) => drawn.has(sex + shape)
  const all = people.flatMap((one) => {
    const shape = one.example ?? one.shape
    const isWoman = one.woman ?? has('female', shape)
    return shape && has(isWoman ? 'female' : 'male', shape)
      ? [{ one, shape, isWoman, at: dice(round + one.id) }]
      : []
  })
  return { all: all.length, some: all.sort((a, b) => a.at - b.at).slice(0, ROOM) }
}

/** A row of people as plain figures, which shows what the numbers and choices do. */
export function Crowd({
  is,
  group,
  pictures,
  go,
}: {
  is: Looks
  /** Only these. */
  group?: string
  pictures: Pictures
  go: (one: Gets) => void
}) {
  const [round, setRound] = useState(0)
  const { all, some } = useMemo(() => {
    const people = is.plan?.npcs ?? []
    const own = group === undefined ? people : people.filter((one) => isIn(one, group))
    return someOf(own, is.presets, round)
  }, [is, group, round])
  if (some.length < 2) return null
  const isExample = some.some(({ one }) => one.example)
  return (
    <Part
      title="A few of them"
      about={
        'Press one to open their page.' +
        (isExample ? ' The game chooses for each guard and bandit, so those are examples.' : '')
      }
      aside={
        all > ROOM && (
          <button className="at-btn t-small" onClick={() => setRound(round + 1)}>
            Show others
          </button>
        )
      }
    >
      <ul className="crowd" aria-label="A few of them">
        {some.map(({ one, shape, isWoman }) => (
          <li key={one.id}>
            <button
              aria-label={one.name}
              {...hint(`${one.name}: ${shape}`)}
              onClick={() => go(one)}
            >
              <Picture of={shape} woman={isWoman} icon="figure" pictures={pictures} />
            </button>
          </li>
        ))}
      </ul>
    </Part>
  )
}
