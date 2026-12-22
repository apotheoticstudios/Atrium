// In-memory reference behaviour for the synthetic ASCII fixture only.
// No filesystem writes. Replace the model with the app adapter in integration tests.
import test from 'node:test'
import assert from 'node:assert/strict'

const stone = 'textures/stone.dds',
  tree = 'meshes/oak.nif'
const original = { [stone]: 'BASE', 'notes.txt': 'private' }
const variants = {
  Oak: { [stone]: 'OAK', [tree]: 'TREE' },
  Snow: { 'Textures/STONE.dds': 'SNOW' },
}
function profile(...names) {
  return names.map((variantId) => ({ variantId, enabled: true }))
}
function resolve(rows) {
  const providers = {}
  for (const { variantId, enabled } of rows) {
    if (!enabled) continue
    for (const [path, value] of Object.entries(variants[variantId])) {
      ;(providers[path.toLowerCase()] ??= []).push({ variantId, path, value })
    }
  }
  const files = Object.fromEntries(
    Object.entries(providers).map(([path, list]) => [path, list.at(-1).value]),
  )
  return { providers, files }
}
function transition(disk, current, next) {
  const before = resolve(current).files,
    after = resolve(next).files
  const paths = new Set([...Object.keys(before), ...Object.keys(after)])
  const blockers = [...paths].filter((path) => disk[path] !== (before[path] ?? original[path]))
  if (blockers.length) return { disk, blockers }
  const result = { ...disk }
  for (const path of paths) {
    const value = after[path] ?? original[path]
    if (value === undefined) delete result[path]
    else result[path] = value
  }
  return { disk: result, blockers }
}

test('one texture conflict across both spellings, independent clone order', () => {
  const a = profile('Oak', 'Snow'),
    b = structuredClone(a).reverse()
  const { providers, files } = resolve(a)
  assert.deepEqual(
    Object.keys(providers).filter((p) => providers[p].length > 1),
    [stone],
  )
  assert.deepEqual(
    providers[stone].map((p) => p.path),
    [stone, 'Textures/STONE.dds'],
  )
  assert.equal(files[stone], 'SNOW')
  assert.equal(resolve(b).files[stone], 'OAK')
  b[1].enabled = false
  assert.equal(resolve(b).files[stone], 'SNOW')
  assert.equal(a[0].enabled, true)
  b[1].enabled = true
  assert.equal(resolve(b).files[stone], 'OAK')
})
test('A → B → A → purge restores originals and preserves unmanaged files', () => {
  const a = profile('Oak', 'Snow'),
    b = profile('Snow', 'Oak')
  let disk = original,
    current = []
  for (const [next, expected] of [
    [a, 'SNOW'],
    [b, 'OAK'],
    [a, 'SNOW'],
    [[], 'BASE'],
  ]) {
    const result = transition(disk, current, next)
    assert.deepEqual(result.blockers, [])
    disk = result.disk
    assert.equal(disk[stone], expected)
    assert.equal(disk['notes.txt'], 'private')
    assert.equal(disk[tree], next.length ? 'TREE' : undefined)
    current = next
  }
  assert.deepEqual(disk, original)
  assert.deepEqual(transition(disk, [], []).disk, original)
})
test('external edit blocks purge before any changes', () => {
  const a = profile('Oak', 'Snow')
  const edited = { ...transition(original, [], a).disk, [tree]: 'EDIT' }
  const result = transition(edited, a, [])
  assert.deepEqual(result.blockers, [tree])
  assert.equal(result.disk[tree], 'EDIT')
  assert.equal(result.disk[stone], 'SNOW')
})
