import { expect, test } from 'vitest'
import type { Looks } from '../looks'
import { someOf } from '../features/Crowd'
import { comesTo, isOf, isType, shareOf, startOf, STARTS } from '../features/LookTypes'

const KINDS = ['slim', 'slim', 'curvy', 'curvy/very', 'curvy/very', 'other']
const all = (numbers: Record<string, number>) =>
  Object.fromEntries([...comesTo(KINDS, numbers)].map(([kind, n]) => [kind, Math.round(n)]))

// The same as in `tools/looks/src/general.rs`.
test('the sliders say what the program gives out', () => {
  expect(all({})).toEqual({ slim: 33, curvy: 50, 'curvy/very': 33, other: 17 })
  expect(all({ slim: 40 })).toEqual({ slim: 40, curvy: 45, 'curvy/very': 30, other: 15 })
  expect(all({ curvy: 50, 'curvy/very': 10 })).toMatchObject({ curvy: 50, 'curvy/very': 10 })
  // Too much in all, or in one type.
  expect(all({ slim: 100, curvy: 100 })).toMatchObject({ slim: 50, curvy: 50, other: 0 })
  expect(all({ curvy: 30, 'curvy/very': 80 })).toMatchObject({ curvy: 30, 'curvy/very': 30 })
  expect(all({ slim: 20, curvy: 30, other: 0 })).toMatchObject({ slim: 20, curvy: 30, other: 0 })
})

test('nobody goes without a shape by a ready start', () => {
  expect(startOf('natural', ['average', 'slim/petite'])).toBe(STARTS.natural)
  expect(startOf('bold', ['other'])).toBe(STARTS.bold)
  // Without these two, the largest one has the rest.
  const kinds = ['slim', 'curvy/very-curvy', 'heavy']
  const natural = startOf('natural', kinds)
  expect(natural).toEqual({ curvy: 29, heavy: 14 })
  expect(comesTo(kinds, natural).get('slim')).toBe(57)
  expect(startOf('bold', ['athletic', 'athletic/toned'])).toEqual({})
  expect([startOf('natural', []), startOf('mixed', kinds)]).toEqual([{}, {}])
})

test('a type is each part of it in this order, or a tag', () => {
  const one = { kind: 'tattoos/back/dragons', tags: ['large'] }
  const of = ['tattoos', 'tattoos/back', 'tattoos/dragons', 'tattoos/large', 'large']
  expect(of.every((kind) => isOf(one, kind))).toBe(true)
  expect(['back/tattoos', 'tattoos/arms', 'tattoos/back/back'].some((of) => isOf(one, of))).toBe(
    false,
  )
})

test('a name with a star and a slash is no type', () => {
  expect(['*/slim', '*women/slim', '*men/slim'].every(isType)).toBe(true)
  expect(['*', '*women', '*NEW* 3BA/Slim', 'Slim'].some(isType)).toBe(false)
})

test('what is not there any more takes nothing from the others', () => {
  const women = [{ kind: 'slim' }, { kind: 'curvy' }, { kind: 'other' }]
  const shares = { women: { presets: { slim: 20, gone: 50 } } }
  const { most, value } = shareOf('presets', { women, men: [] }, shares, () => {})
  expect([value('women', 'slim'), value('women', 'curvy'), most('women', 'curvy')]).toEqual([
    20, 40, 80,
  ])
  expect(most('men', 'slim')).toBe(0)
})

test('a row shows some of the people, always the same ones', () => {
  const form = [[], [], []] as unknown as Looks['presets'][0]['form']
  const presets = [
    { name: 'Slim', sex: 'female', fits: true, kind: 'slim', form },
    { name: 'Slim', sex: 'male', fits: true, kind: 'slim' },
    { name: 'Wide', sex: 'male', fits: true, kind: 'heavy', form },
  ] as Looks['presets']
  const one = (id: string, shape: string | null, woman: boolean | null, example?: string) =>
    ({ id, name: id, shape, woman, example }) as NonNullable<Looks['plan']>['npcs'][0]
  const women = Array.from({ length: 30 }, (_, i) => one(`0x${i}~A.esm`, 'Slim', true))
  const { all, some } = someOf(women, presets)
  expect([all.length, some.length]).toEqual([30, 12])
  const names = (some: { one: { id: string } }[]) => some.map(({ one }) => one.id)
  expect(names(someOf([...women].reverse(), presets).some)).toEqual(names(some))
  expect(names(someOf(women, presets, 1).some)).not.toEqual(names(some))
  // Without a shape, or if nobody has measured it, there is nothing to draw.
  const others = [one('a', null, true), one('b', 'Slim', false), one('c', 'Gone', true)]
  expect(someOf(others, presets).all).toEqual([])
  // The game chooses for a guard, also whether it is a woman.
  const guards = [one('d', 'one of Slim, Wide', null, 'Wide'), one('e', 'x', false, 'Wide')]
  const drawn = someOf(guards, presets).some.map(({ shape, isWoman }) => [shape, isWoman])
  expect(drawn).toEqual([
    ['Wide', false],
    ['Wide', false],
  ])
})
