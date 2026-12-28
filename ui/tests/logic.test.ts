import { expect, test } from 'vitest'
import { changesOf, moved } from '../features/changes'
import { bytes, inferMetadata, nexusPage } from '../features/format'
import { families } from '../features/Library'
import { move } from '../features/order'
import { chain, conflictsOf, decide, judge, kindOf, Loop, pick } from '../features/pairs'
import { turned } from '../features/Plugins'
import { copyName } from '../features/Profiles'
import { PURGE, sortTools } from '../features/Tools'
import { list } from '../features/words'
import type { Plugin, PreviewFile } from '../preview'
import { queued } from '../queue'
import type { Policy, Profile, Variant } from '../types'

const variant = (name: string, version = '1'): Variant =>
  ({ id: name + version, modId: name, name, version, author: '', category: '' }) as Variant
const row = (name: string, enabled = true) => ({ variantId: name + '1', enabled })
const file = (path: string, owners: Record<string, string>) =>
  ({
    key: path.toLowerCase(),
    path,
    providers: Object.entries(owners).map(([name, digest]) => ({
      variantId: name + '1',
      path,
      digest,
      bytes: 1,
    })),
  }) as unknown as PreviewFile
const nothing: Policy = { rules: [], overrides: {} }

test('names, versions and pages from the names of files', () => {
  expect(inferMetadata('Pines v2.1.0.ZIP')).toEqual({ name: 'Pines', version: '2.1.0' })
  expect(inferMetadata('Oak-1.2.zip')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Pack 2025.zip').name).toBe('Pack 2025')
  expect(inferMetadata('Oak 1.2 (1).zip')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Pack (2).zip').name).toBe('Pack (2)')
  // Nexus Mods adds a mod ID, the version and the upload time.
  const nexus = 'Static-3-Mesh Fix-12345-v1-2-0b-1600000000 (1).zip'
  expect(inferMetadata(nexus)).toEqual({ name: 'Static-3-Mesh Fix', version: '1.2.0b' })
  expect(nexusPage(nexus)).toBe('https://www.nexusmods.com/skyrimspecialedition/mods/12345')
  expect(nexusPage('Oak-1.2.zip')).toBeUndefined()
  expect(inferMetadata('Pines-6289-3-1650000000.zip')).toEqual({ name: 'Pines', version: '3' })
  expect([...inferMetadata('🌲'.repeat(80) + '.zip').name]).toHaveLength(64)
})

test('sizes and lists read well at every length', () => {
  expect([0, 500, 2048, 1023.9 * 1024, 5.25 * 1024 ** 3].map(bytes)).toEqual([
    '0 B',
    '500 B',
    '2 KB',
    '1 MB',
    '5.3 GB',
  ])
  expect(list([])).toBe('')
  expect(list(['a', 'b'])).toBe('a and b')
  expect(list(['a', 'b', 'c', 'd'])).toBe('a, b and 2 more')
})

test('an invalid move leaves the rows as they are', () => {
  const rows = [row('a'), row('b'), row('c')]
  expect(move(rows, 0, 2).map((r) => r.variantId)).toEqual(['b1', 'c1', 'a1'])
  for (const [from, to] of [
    [0, 0],
    [-1, 1],
    [0, 3],
    [0.5, 1],
  ])
    expect(move(rows, from, to)).toBe(rows)
})

test('only the mods that were moved count as moved', () => {
  expect([...moved(['a', 'b', 'c', 'd'], ['b', 'c', 'd', 'a'])]).toEqual(['a'])
  expect([...moved(['a', 'b'], ['x', 'a', 'b'])]).toEqual([])
  const variants = new Map(
    [variant('a'), variant('a', '2'), variant('b'), variant('c')].map((v) => [v.id, v]),
  )
  const deployed = {
    id: 'p',
    rows: [
      { ...row('a'), modId: 'a' },
      { ...row('b'), modId: 'b' },
    ],
  }
  const { changes, total } = changesOf(
    [{ variantId: 'a2', enabled: false }, row('c')],
    variants,
    deployed,
  )
  expect(Object.fromEntries(changes)).toEqual({ a: ['replace', 'off'], c: ['add'] })
  // The one that is gone has no row, but it is a change as well.
  expect(total).toBe(3)
})

test('pairs only have files that differ, and mods that are on', () => {
  const variants = ['a', 'b', 'c'].map((name) => variant(name))
  const files = [
    file('Textures/x.dds', { a: '1', b: '2' }),
    file('same.esp', { a: '1', b: '1' }),
    file('three.esp', { a: '1', b: '1', c: '2' }),
  ]
  const { pairs, files: shared } = conflictsOf(files, [row('b'), row('a'), row('c')], variants)
  expect(pairs.map((p) => [p.id, p.files.length, p.kinds])).toEqual([
    ['b a', 1, 'Textures'],
    ['b c', 1, 'Plugins'],
    ['a c', 1, 'Plugins'],
  ])
  expect(shared.map((f) => f.path)).toEqual(['Textures/x.dds', 'three.esp'])
  expect(conflictsOf(files, [row('a'), row('b', false)], variants).pairs).toEqual([])
  expect(['a/b.txt', 'Sound/x.wav', 'x.BSA', 'x.txt'].map(kindOf)).toEqual([
    'Other',
    'Sounds',
    'Archives',
    'Other',
  ])
})

test('nobody wins a file until every pair of it has a winner', () => {
  const variants = ['a', 'b', 'c'].map((name) => variant(name))
  const files = [file('x.dds', { a: '1', b: '2', c: '3' })]
  const { pairs, files: shared } = conflictsOf(files, [row('a'), row('b'), row('c')], variants)
  const [ab, ac, bc] = pairs
  const all = new Set(['a', 'b', 'c'])
  const winner = (policy: Policy) => judge(policy).file(shared[0]).mod?.name
  let policy = decide(nothing, ab, 0, all)
  expect(judge(policy).winner(ab)).toBe(0)
  expect(winner(policy)).toBeUndefined()
  policy = decide(policy, ac, 0, all)
  expect(winner(policy)).toBe('a')
  // a beats b and c beats a, so b cannot beat c.
  const round = decide(policy, ac, 1, all)
  expect(() => decide(round, bc, 0, all)).toThrow(Loop)
  // A mod that is off is not in the list, so it must not stand in the way.
  expect(() => decide(round, bc, 0, new Set(['b', 'c']))).not.toThrow()
  expect(chain(policy.rules, 'c', 'a')).toEqual(['c', 'a'])

  const picked = pick(policy, shared, variants[1])
  expect(picked.overrides).toEqual({ 'x.dds': 'b1' })
  expect(judge(picked).file(shared[0])).toMatchObject({ mod: { name: 'b' }, picked: true })
  // Picking the mod that wins anyway leaves nothing to remember.
  expect(pick(picked, shared, variants[0]).overrides).toEqual({})
  // A new winner for the pair ends a choice against it.
  expect(decide(picked, ab, 0, all).overrides).toEqual({})
  expect(judge(decide(policy, ab, -1, all)).winner(ab)).toBe(-1)
})

test('a plugin takes along what it needs or what needs it', () => {
  const plugin = (name: string, masters: string[] = [], fixed = false) =>
    ({ name, masters, fixed }) as Plugin
  const all = [plugin('Skyrim.esm', [], true), plugin('a', ['Skyrim.esm']), plugin('b', ['a'])]
  expect([...turned(all, new Set(['a']), false)]).toEqual(['a', 'b'])
  expect([...turned(all, new Set(['b']), true)]).toEqual(['b', 'a'])
  expect([...turned(all, new Set(['Skyrim.esm']), false)]).toEqual([])
})

test('names for copies, order of tools and versions of a mod', () => {
  const profile = (name: string) => ({ id: name, name, rows: [] }) as unknown as Profile
  expect(copyName('Wild', [profile('Wild')])).toBe('Wild copy')
  expect(copyName('Wild', [profile('WILD COPY')])).toBe('Wild copy 2')
  expect(copyName('x'.repeat(64), [])).toHaveLength(64)

  const tool = (id: string) => ({ id, name: id, path: '', status: 'ready' as const })
  const ids = (order: string[], pinned: string[]) =>
    sortTools(['a', 'b', 'c'].map(tool), order, pinned).map((t) => t.id)
  expect(ids([], [])).toEqual([PURGE, 'a', 'b', 'c'])
  expect(ids(['c', 'b'], ['b'])).toEqual([PURGE, 'b', 'c', 'a'])

  const [a] = families(
    [variant('a', '2'), variant('a', '1'), variant('b')],
    [{ ...profile('p'), rows: [row('a')] }],
  )
  expect(a.versions.map((v) => v.version)).toEqual(['2', '1'])
  expect(a.used.get('p')!.version).toBe('1')
})

test('library calls run one at a time and continue after a failure', async () => {
  const log: string[] = []
  const call = (name: string, fails = false) =>
    queued(async () => {
      log.push(name + ' starts')
      await Promise.resolve()
      log.push(name + ' ends')
      if (fails) throw Error(name)
      return name
    })
  const results = await Promise.allSettled([call('first', true), call('second')])
  expect(log).toEqual(['first starts', 'first ends', 'second starts', 'second ends'])
  expect(results.map((r) => r.status)).toEqual(['rejected', 'fulfilled'])
})
