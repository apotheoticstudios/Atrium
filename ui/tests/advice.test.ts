import { expect, test } from 'vitest'
import type { Fits, Needs } from '../problems'
import type { Row, Variant } from '../types'
import { adviceOf, type Option } from '../features/advice'
import { dependants } from '../features/Mods'

const option = (fits: Fits | null, id: number): Option => ({ id, name: fits ?? '', note: '', fits })
const advise = (
  options: (Fits | null)[],
  bodies: Fits[],
  { runtime = '1.6.1170' as string | null, here = [] as number[] } = {},
) => {
  const found = adviceOf(options.map(option), {
    ...{ bodies: new Set(bodies), runtime },
    ...{ on: () => false, here: (id) => here.includes(id) },
  })
  return found && `${found.option.name}: ${found.why}`
}

test('the profile says which one of several is right, or nothing does', () => {
  expect(advise(['cbbe', 'bhunp'], ['cbbe'])).toBe('cbbe: you use CBBE')
  expect(advise(['cbbe', '3ba', 'bhunp'], ['3ba'])).toBe('3ba: you use CBBE 3BA')
  // One that is made on top of another counts.
  expect(advise(['cbbe', '3ba'], ['cbbe', '3ba'])).toBe('3ba: you use CBBE 3BA')
  // The skins of these are the same.
  expect(advise(['cbbe', 'unp'], ['coco'])).toBe('cbbe: you use COCO')
  expect(advise(['cbbe', 'unp'], ['bhunp'])).toBe('unp: you use BHUNP')
  expect(advise(['himbo', 'vanilla'], ['himbo', 'cbbe'])).toBe('himbo: you use HIMBO')
  for (const [options, bodies] of [
    [['cbbe', 'bhunp'], []],
    [
      ['cbbe', 'bhunp'],
      ['cbbe', 'bhunp'],
    ],
    [['3ba', 'coco', 'bhunp'], ['cbbe']],
    [['cbbe', 'bhunp'], ['ube']],
    [['cbbe', 'bhunp'], ['himbo']],
    [['himbo', 'vanilla'], ['cbbe']],
    [['cbbe', 'cbbe'], ['cbbe']],
  ] as [Fits[], Fits[]][])
    expect(advise(options, bodies), `${options} with ${bodies}`).toBeUndefined()

  expect(advise(['se', 'ae'], [])).toBe('ae: your Skyrim is 1.6.1170')
  expect(advise(['se', 'ae'], [], { runtime: '1.5.97' })).toBe('se: your Skyrim is 1.5.97')
  expect(advise(['se', 'ae'], [], { runtime: null })).toBeUndefined()

  expect(advise([null, null], [], { here: [1] })).toBe(': it is in your library')
  expect(advise([null, null], [], { here: [0, 1] })).toBeUndefined()
  // Whatever is there for a body can be from another profile.
  expect(advise(['cbbe', 'bhunp'], [], { here: [1] })).toBeUndefined()
})

test('a mod is not missed while another one does the same job', () => {
  const mod = (id: string, page: number) =>
    ({ id, modId: id, archive: { nexus: { modId: page, fileId: 1 } } }) as Variant
  const all = [mod('oak', 1), mod('cbbe', 2), mod('bhunp', 3), mod('elm', 4)]
  const variants = new Map(all.map((variant) => [variant.id, variant]))
  const need = (nexusMod: number, more = {}) => ({
    ...{ modId: null, nexusMod, name: '', note: '', optional: false },
    ...more,
  })
  const page = [need(2, { choice: 0 }), need(3, { choice: 0 }), need(4, { check: true })]
  const needs: Record<string, Needs> = { oak: { own: [], page } }
  const left = (id: string, off: string[] = []) => {
    const rows: Row[] = all.map((v) => ({ variantId: v.id, enabled: !off.includes(v.id) }))
    return dependants(id, rows, variants, undefined, needs).map((v) => v.id)
  }
  expect(left('cbbe')).toEqual([])
  expect(left('cbbe', ['bhunp'])).toEqual(['oak'])
  expect(left('elm')).toEqual([])
})
