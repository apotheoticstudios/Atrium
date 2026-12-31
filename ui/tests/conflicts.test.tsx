import { act } from 'react'
import { expect, test } from 'vitest'
import type { PreviewFile } from '../preview'
import {
  app,
  bridge,
  button,
  dispatch,
  key,
  labelled,
  mount,
  press,
  profile,
  query,
  saved,
  text,
  type,
  visit,
  wait,
} from './app'
import { previewOf } from './bridge'

/** Adds a mod with these files, which differ from those of every other mod. */
let made = 0
async function pack(name: string, paths: string[]) {
  const details = { name, version: '1.0', category: '', author: '' }
  const files = paths.map((path) => [path, [...new TextEncoder().encode(name)]])
  const done = (await bridge({ fixture: ++made, details, files })) as { variantId: string }
  return { variantId: done.variantId, enabled: true }
}
const PATHS = [
  'textures/actors/character/facegendata/a.dds',
  'textures/actors/character/facegendata/b.dds',
  'textures/landscape/grass.dds',
  'textures/landscape/trees/oak.dds',
  'textures/landscape/trees/pine.dds',
  'textures/sky.dds',
  'meshes/water/river.nif',
  'scripts/one.pex',
  'scripts/two.pex',
]
/** Moss is last, and only has the grass. */
async function start() {
  const rows = [
    await pack('Oak', PATHS),
    await pack('Snow', PATHS),
    await pack('Moss', ['textures/landscape/grass.dds']),
  ]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  await mount()
  await visit('conflicts')
  return rows.map(({ variantId }) => variantId)
}
const all = () => [...document.querySelectorAll<HTMLElement>('.at-files [data-line]')]
/** Every line with its level, and what it says about its files. */
const lines = () =>
  all().map((line) => {
    const [status, name, winner] = [...line.children].map((cell) =>
      [...cell.children].length > 1
        ? [...cell.children]
            .map((part) => part.textContent)
            .join(' ')
            .trim()
        : cell.textContent,
    )
    const level = '  '.repeat(Number(line.ariaLevel ?? line.getAttribute('aria-level')) - 1)
    return level + [name, status, winner].filter(Boolean).join(' | ')
  })
const line = (name: string) =>
  all().find((line) => line.children[1].textContent!.replace(/[\d,]+$/, '') === name)!
const turn = (name: string) => act(async () => line(name).click())
const pressIn = async (name: string, css: string) => {
  await act(async () => line(name).querySelector<HTMLElement>(css)!.click())
  await wait()
}
const picks = async () => Object.keys((await profile()).policy.overrides).sort()

test('folders open at every level, and count all files below them', async () => {
  await start()
  await visit('conflicts', 'Files')
  expect(lines()).toEqual([
    'Textures 6 | 6 unresolved',
    '  Not in a folder 1 | 1 unresolved | Resolve in Mods',
    '  actors/character/facegendata 2 | 2 unresolved | Resolve in Mods',
    '  landscape 3 | 3 unresolved | Resolve in Mods',
    'Meshes 1 | 1 unresolved',
    '  water 1 | 1 unresolved | Resolve in Mods',
    'Scripts 2 | 2 unresolved | Resolve in Mods',
  ])
  await turn('landscape')
  await turn('trees')
  await turn('Meshes')
  expect(lines().slice(3)).toEqual([
    '  landscape 3 | 3 unresolved | Resolve in Mods',
    '    trees 2 | 2 unresolved | Resolve in Mods',
    '      oak.dds | Unresolved | Resolve in Mods',
    '      pine.dds | Unresolved | Resolve in Mods',
    '    grass.dds | Unresolved | Resolve in Mods',
    'Meshes 1 | 1 unresolved',
    'Scripts 2 | 2 unresolved | Resolve in Mods',
  ])
  expect(line('landscape').getAttribute('aria-expanded')).toBe('true')
  expect(line('grass.dds').getAttribute('aria-expanded')).toBeNull()

  // A folder leads to a pair that is still open, too.
  await pressIn('trees', '.go')
  expect(document.activeElement!.closest('[data-pair]')!.textContent).toContain('OakSnow')
  await act(async () => (document.activeElement as HTMLElement).click())
  await visit('conflicts', 'Files')
  // Between Moss and the others nobody chose yet.
  expect(lines()[3]).toBe('  landscape 3 | 1 unresolved | Oak')
  expect(lines()[4]).toBe('    trees 2 | Resolved | Oak')
  expect(lines()[0]).toBe('Textures 6 | 1 unresolved')
})

test('a winner for a folder counts for everything below it', async () => {
  const [oak] = await start()
  await press('Use mod order')
  await visit('conflicts', 'Files')
  await turn('landscape')
  expect(lines().slice(3, 6)).toEqual([
    '  landscape 3 | Resolved | Snow +1',
    '    trees 2 | Resolved | Snow',
    '    grass.dds | Resolved | Moss',
  ])
  const winner = line('landscape').querySelector<HTMLElement>('.at-link')!
  expect(winner.dataset.hint).toBe('Snow: 2\nMoss: 1')
  await act(async () => winner.click())
  const owners = [...document.querySelectorAll('#at-owners button')].map((el) => el.textContent)
  expect(owners).toEqual(['Oak3 files', 'Snow3 files', 'Moss1 file'])
  await press('Oak3 files')
  await saved()
  expect((await profile()).policy.overrides).toEqual({
    'textures/landscape/grass.dds': oak,
    'textures/landscape/trees/oak.dds': oak,
    'textures/landscape/trees/pine.dds': oak,
  })
  expect(lines()[3]).toBe('  landscape 3 | Resolved | Oak')
  expect(lines()[5]).toBe('    grass.dds | Override | Oak')

  // A folder in there gives its own files back.
  await pressIn('trees', '.clear')
  await saved()
  expect(await picks()).toEqual(['textures/landscape/grass.dds'])
  await press('Undo')
  await pressIn('landscape', '.clear')
  await saved()
  expect(await picks()).toEqual([])
})

test('a filter and a search open the way to what they find', async () => {
  await start()
  await press('Use mod order')
  await visit('conflicts', 'Files')
  await turn('landscape')
  await pressIn('grass.dds', '.at-link')
  await act(async () => query('#at-owners button').click())
  await turn('landscape')
  const closed = lines()
  await press('Overrides 1')
  const way = ['Textures 1 | Resolved', '  landscape 1 | Resolved | Oak']
  expect(lines()).toEqual([...way, '    grass.dds | Override | Oak'])
  // It stays there until a filter is pressed again.
  await pressIn('grass.dds', '.clear')
  expect(lines()[2]).toBe('    grass.dds | Resolved | Moss')
  await press('Overrides 0')
  expect(lines()).toEqual(closed.map((line) => line.replace('Oak +1', 'Snow +1')))

  const search = labelled('Search files and mods')
  await type(search, 'river')
  const found = ['Meshes 1 | Resolved', '  water 1 | Resolved | Snow']
  expect(lines()).toEqual([...found, '    river.nif | Resolved | Snow'])
  await turn('water')
  expect(lines()).toEqual(found)
  await type(search, 'moss')
  expect(lines()).toHaveLength(3)
  await type(search, 'nothing')
  expect(lines()).toEqual([])
  expect(text('.at-files .none')).toBe('No files match.')
  await type(search, '')
  expect(lines()).toHaveLength(closed.length)

  await press('Open all')
  expect(lines()).toHaveLength(closed.length + PATHS.length + 1)
  await press('Close all')
  expect(lines()).toHaveLength(closed.length)
})

test('the files of a pair come alone, and nothing else changes with them', async () => {
  await start()
  await press('Use mod order')
  await visit('conflicts', 'Files')
  for (const name of ['landscape', 'Scripts']) {
    await pressIn(name, '.at-link')
    await act(async () => query('#at-owners button').click())
  }
  await saved()
  expect(await picks()).toHaveLength(5)
  await visit('conflicts', 'Mods')
  const pair = [...document.querySelectorAll('[data-pair]')].find((row) =>
    row.textContent!.includes('SnowMoss'),
  )!
  await act(async () => pair.querySelector<HTMLElement>('.files')!.click())
  expect(lines()).toEqual([
    'Textures 1 | Resolved',
    '  landscape 1 | Resolved | Oak',
    '    grass.dds | Override | Oak',
  ])
  await press('Clear overrides')
  await saved()
  expect(await picks()).toHaveLength(4)
  await press('Snow and Moss')
  expect(lines()[0]).toBe('Textures 6 | Resolved')
})

test('the keyboard goes through the folders', async () => {
  await start()
  await visit('conflicts', 'Files')
  const now = () => {
    const at = document.activeElement!
    // Tab leaves the list after the line with the focus.
    expect(all().filter((line) => line.tabIndex === 0)).toEqual([at])
    return at.children[1].textContent
  }
  const go = async (...keys: string[]) => {
    for (const one of keys) await key(document.activeElement!, one)
    return now()
  }
  await act(async () => line('Textures').focus())
  expect(await go('ArrowDown', 'ArrowDown', 'ArrowDown')).toBe('landscape3')
  expect(await go('ArrowRight')).toBe('landscape3')
  expect(await go('ArrowRight')).toBe('trees2')
  expect(await go('Enter', 'ArrowDown')).toBe('oak.dds')
  // A file has nothing to open.
  expect(await go('ArrowRight')).toBe('oak.dds')
  expect(await go('ArrowLeft')).toBe('trees2')
  expect(line('oak.dds')).toBeTruthy()
  expect(await go('ArrowLeft')).toBe('trees2')
  expect(line('oak.dds')).toBeUndefined()
  expect(await go('ArrowLeft', 'ArrowLeft')).toBe('landscape3')
  expect(await go('End')).toBe('Scripts2')
  expect(await go('ArrowDown')).toBe('Scripts2')
  expect(await go('Home')).toBe('Textures6')
  expect(await go('ArrowUp')).toBe('Textures6')

  // The search keeps these keys for itself, also after one that led nowhere.
  await go('Home')
  const search = labelled('Search files and mods')
  await act(async () => search.focus())
  await key(search, 'End')
  await type(search, 'oak')
  expect(document.activeElement).toBe(search)
})

test('only the lines in view of 50,000 files are drawn', async () => {
  const [oak, snow] = await start()
  const files = Array.from({ length: 50_000 }, (_, i) => {
    const path = `textures/set ${i % 50}/part ${i % 700}/${i}.dds`
    const providers = [oak, snow].map((variantId) => ({ variantId, digest: variantId, bytes: 1 }))
    return { key: path, path, providers } as unknown as PreviewFile
  })
  const preview = previewOf(app.dir)
  await mount({
    preview: {
      ...preview,
      files: async () => ({ total: files.length, offset: 0, files, selected: null }),
    },
  })
  await visit('conflicts')
  await visit('conflicts', 'Files')
  expect(lines()).toHaveLength(all().length)
  expect(lines().slice(0, 3)).toEqual([
    'Textures 50,000 | 50,000 unresolved',
    '  set 0 1,000 | 1,000 unresolved | Resolve in Mods',
    '  set 1 1,000 | 1,000 unresolved | Resolve in Mods',
  ])
  await press('Open all')
  expect(all().length).toBeLessThan(100)
  const count = Number(query('.at-files').getAttribute('aria-rowcount'))
  expect(count).toBeGreaterThan(50_700)
  await act(async () => line('Textures').focus())
  await key(document.activeElement!, 'End')
  expect(document.activeElement!.getAttribute('aria-rowindex')).toBe(String(count))
  expect(document.activeElement!.children[1].textContent).toMatch(/\.dds$/)
  expect(all().length).toBeLessThan(100)
  expect(button('Close all')).toBeTruthy()
})
