import { expect, test } from 'vitest'
import { comesTo, isOf, shareOf, startOf, STARTS } from '../features/LookTypes'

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

test('what is not there any more takes nothing from the others', () => {
  const women = [{ kind: 'slim' }, { kind: 'curvy' }, { kind: 'other' }]
  const shares = { women: { presets: { slim: 20, gone: 50 } } }
  const { most, value } = shareOf('presets', { women, men: [] }, shares, () => {})
  expect([value('women', 'slim'), value('women', 'curvy'), most('women', 'curvy')]).toEqual([
    20, 40, 80,
  ])
  expect(most('men', 'slim')).toBe(0)
})
