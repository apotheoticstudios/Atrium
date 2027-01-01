import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import { landing, layout, moveLine, split, step } from '../features/sections'
import type { Desk, Section } from '../requests'
import type { Row } from '../types'
import {
  add,
  app,
  bridge,
  button,
  desk,
  dispatch,
  field,
  key,
  load,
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

const row = (variantId: string): Row => ({ variantId, enabled: true })
const section = (name: string, before: string | null, closed = false): Section => ({
  ...{ name, before, closed },
  mark: '',
})
/** a b [One] c d [Two, closed] e f [Last] */
const lines = layout(
  ['a', 'b', 'c', 'd', 'e', 'f'].map(row),
  [section('One', 'c'), section('Two', 'e', true), section('Last', null)],
  (row) => row.variantId,
)
const said = (all = lines) => all.map((line) => line.section?.name ?? line.row!.variantId).join(' ')

test('mods and whole sections move without losing what is under a heading', () => {
  expect(said()).toBe('a b One c d Two e f Last')
  const { sections } = split(lines, (row) => row.variantId)
  expect(sections.map((s) => s.before)).toEqual(['c', 'e', null])
  // A heading whose mod is gone comes last.
  expect(said(layout([row('a')], sections, (r) => r.variantId))).toBe('a One Two Last')

  const moved = (from: number, gap: number) => said(moveLine(lines, from, gap).lines)
  // A mod goes right behind a heading, or in front of it into the section above.
  expect(moved(0, 3)).toBe('b One a c d Two e f Last')
  expect(moved(3, 2)).toBe('a b c One d Two e f Last')
  // Behind a closed heading is the end of its section.
  expect(landing(lines, 0, 6)).toBe(8)
  expect(moved(0, 8)).toBe('b One c d Two e f a Last')
  expect(landing(lines, 0, 1)).toBeNull()
  // A section takes its mods along and only lands between others.
  expect(landing(lines, 5, 3)).toBe(2)
  expect(landing(lines, 5, 4)).toBeNull()
  expect(landing(lines, 2, 7)).toBe(8)
  expect(moved(5, 2)).toBe('a b Two e f One c d Last')
  expect(moveLine(lines, 2, 8).at).toBe(5)

  expect(step(lines, 1, 'ArrowDown')).toBe(3)
  expect(step(lines, 3, 'ArrowUp')).toBe(2)
  // The keys pass everything that is closed.
  expect(step(lines, 4, 'ArrowDown')).toBe(8)
  expect(step(lines, 5, 'ArrowUp')).toBe(2)
  expect(step(lines, 5, 'ArrowDown')).toBe(9)
  expect(step(lines, 2, 'ArrowUp')).toBeNull()
  expect(step(lines, 0, 'Home')).toBeNull()
  expect(step(lines, 0, 'End')).toBe(9)
})

const three = async () => {
  const rows = [await add('Oak', 1), await add('Snow', 2), await add('Lake', 3)]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
}
const menuOf = async (name: string) => {
  const own = [...document.querySelectorAll('.at-modlist .at-mod')].find((el) =>
    el.querySelector('.name, .path b')!.textContent!.startsWith(name),
  )!
  await act(async () => own.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true })))
}
const shown = () =>
  [...document.querySelectorAll('.at-modlist .at-mod')].map(
    (el) => el.querySelector('.name, .path b')!.textContent,
  )
const sections = () => desk.ask('sections', { profileId: 'default' })

test('sections can be made, moved, closed, renamed and removed, and Undo knows them', async () => {
  await three()
  await mount()
  await menuOf('Snow')
  await press('New section above')
  await type(field('Name'), ' Weather ')
  await press('Add')
  await wait(100)
  expect(shown()).toEqual(['Oak', 'Weather', 'Snow', 'Lake'])
  expect((await sections()).map((s) => s.name)).toEqual(['Weather'])

  // Alt and an arrow take Snow out of it, and the heading stays where it is.
  await key(button('Move Snow')!, 'ArrowUp', { altKey: true })
  expect(shown()).toEqual(['Oak', 'Snow', 'Weather', 'Lake'])
  expect(text('[role=status]')).toBe('Snow moved to position 2 of 3')
  await saved()
  const { variants } = await load()
  const id = (name: string) => variants.find((v) => v.name === name)!.modId
  expect((await sections())[0].before).toBe(id('Lake'))
  await key(document.body, 'z', { ctrlKey: true })
  await saved()
  expect(shown()).toEqual(['Oak', 'Weather', 'Snow', 'Lake'])
  expect((await sections())[0].before).toBe(id('Snow'))

  // What moves into a closed section with the keys opens it.
  await press('Weather')
  await wait(100)
  expect(shown()).toEqual(['Oak', 'Weather'])
  expect((await sections())[0].closed).toBe(true)
  await key(button('Move Oak')!, 'ArrowDown', { altKey: true })
  await saved()
  expect(shown()).toEqual(['Weather', 'Snow', 'Lake', 'Oak'])
  expect((await profile()).rows).toHaveLength(3)

  await menuOf('Weather')
  await press('Rename')
  await type(field('Name'), 'Sky')
  await press('Rename')
  await saved()
  // The library keeps them, and a search shows mods only.
  await mount()
  expect(shown()).toEqual(['Sky', 'Snow', 'Lake', 'Oak'])
  await type(query('[aria-label="Search mods"]'), 'o')
  expect(shown()).toEqual(['Snow', 'Oak'])
  await type(query('[aria-label="Search mods"]'), '')
  await menuOf('Sky')
  await press('Remove section')
  await saved()
  expect(shown()).toEqual(['Snow', 'Lake', 'Oak'])
  expect(await sections()).toEqual([])
})

test('headings that cannot be saved say so and go back', async () => {
  await three()
  const ask = (async (type: string, more: object) => {
    if (type === 'setSections') throw { code: 'LIBRARY_BUSY', message: 'Try again later.' }
    return desk.ask(type as 'events', more as Record<string, unknown>)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await menuOf('Snow')
  await press('New section above')
  await type(field('Name'), 'Weather')
  await press('Add')
  await wait(200)
  expect(text('.at-note')).toContain('Try again later.')
  expect(shown()).toEqual(['Oak', 'Snow', 'Lake'])
})

test('names, notes and marks change for one mod or for several', async () => {
  await three()
  await mount()
  await menuOf('Oak')
  await press('Edit')
  await type(field('Name'), 'Snow')
  await type(field('Note'), 'Needs a patch\nfor Lake')
  await press('Save')
  await wait(100)
  expect(text('dialog [role=alert]')).toContain('Another mod in the library has this name')
  await type(field('Name'), 'Old oak')
  await type(field('Mark'), 'Testing')
  await press('Save')
  await wait(200)
  expect(document.querySelector('dialog')).toBeNull()
  expect(text('[data-i="0"] .name')).toBe('Old oakTesting')
  expect(query('[data-i="0"] .name [role=img]').dataset.hint).toBe('Needs a patch\nfor Lake')
  await type(query('[aria-label="Search mods"]'), 'patch')
  expect(shown()).toEqual(['Old oakTesting'])
  await menuOf('Old oak')
  await press('Details')
  expect(text('.at-details')).toContain('Needs a patch')
  await press('Done')

  // Several at once: what differs stays unless someone fills it in.
  await visit('library')
  await act(async () => query('[role=row][data-id]').click())
  await key(query('[role=row][data-id]'), 'a', { ctrlKey: true })
  await press('Edit')
  expect(document.querySelector('dialog')!.textContent).toContain('Edit 3 mods')
  expect(field('Note').placeholder).toBe('Different')
  await type(field('Author'), 'Halden')
  await press('Save')
  await wait(200)
  const { variants } = await load()
  expect(variants.map((v) => v.author)).toEqual(['Halden', 'Halden', 'Halden'])
  const notes = await desk.ask('modDetails')
  expect(Object.values(notes)).toEqual([{ note: 'Needs a patch\nfor Lake', mark: 'Testing' }])
})

test('the mod list can be read, copied and saved', async () => {
  await three()
  let locked = true
  const ask = (async (type: 'listText', more: never) => {
    if (type === 'listText' && locked) throw { code: 'IO', message: 'The library is locked.' }
    return desk.ask(type, more)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await visit('profiles')
  await press('Export')
  await wait(100)
  expect(text('.at-export [role=alert]')).toBe('The library is locked.')
  locked = false
  await press('Try again')
  await wait(100)
  expect(document.querySelector('.at-export [role=alert]')).toBeNull()
  expect(text('.at-export pre')).toContain('1. Oak 1.0')
  await press('Table')
  await wait(100)
  expect(text('.at-export pre')).toContain('"yes","Oak","1.0"')
  await press('Save as')
  await wait(100)
  expect(existsSync(join(app.dir, 'picked'))).toBe(true)
  expect(readFileSync(join(app.dir, 'picked'), 'utf8')).toContain('"yes","Lake"')
  expect(text('.at-note')).toContain('Saved the mod list')
  expect(document.querySelector('dialog')).toBeNull()
})

/** A BSA archive for Skyrim SE that has these files, all in the folder textures. */
function bsa(...files: string[]) {
  const numbers = (...all: number[]) => [...new Uint8Array(new Uint32Array(all).buffer)]
  const text = (word: string) => [...new TextEncoder().encode(word), 0]
  const names = files.flatMap(text)
  return [
    ...[...new TextEncoder().encode('BSA'), 0],
    ...numbers(0x69, 36, 3, 1, files.length, 9, names.length, 0),
    ...[...numbers(0, 0), ...numbers(files.length), ...numbers(0, 0, 0)],
    ...[9, ...text('textures')],
    ...files.flatMap(() => [...numbers(0, 0), ...numbers(5, 0)]),
    ...names,
  ]
}

test('Conflicts shows which mod wins the files that are inside archives', async () => {
  const pack = async (fixture: number, name: string, files: [string, number[]][]) => {
    const details = { name, version: '1.0', category: '', author: '' }
    return row((bridge({ fixture, details, files }) as { variantId: string }).variantId)
  }
  const rows = [
    await pack(1, 'Early', [
      ['Early.esp', [1]],
      ['Early.bsa', bsa('sky.dds', 'own.dds')],
    ]),
    await pack(2, 'Late', [
      ['Late.esp', [1]],
      ['Late.bsa', bsa('sky.dds', 'sea.dds')],
    ]),
    await pack(3, 'Loose', [['textures/SEA.dds', [7]]]),
    await pack(4, 'Broken', [
      ['Broken.esp', [1]],
      ['Broken.bsa', [1, 2, 3]],
    ]),
  ]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  const real = previewOf(app.dir)
  let fails = true
  const archives: typeof real.archives = async (...args) => {
    if (fails) throw { code: 'LIBRARY_BUSY', message: 'The library is busy.' }
    return real.archives(...args)
  }
  await mount({ preview: { ...real, archives } })
  await visit('conflicts')
  // No loose files are in conflict, but the page still opens.
  expect(text('.at-pairs')).toContain('No conflicts.')
  await press('Archives')
  await wait(100)
  expect(text('.at-packed [role=alert]')).toContain('The library is busy.')
  fails = false
  await press('Try again')
  await wait(100)
  const cells = () =>
    [...document.querySelectorAll('.at-packed .dir')].map((el) =>
      [...el.children].map((cell) => cell.textContent),
    )
  expect(cells()).toEqual([
    ['Loose', 'Late', '1', 'Loose files'],
    ['Late', 'Early', '1', 'Loads later'],
  ])
  expect(text('.at-logbar [role=alert]')).toBe('Can’t read Broken.bsa')
  await press('Files that Late wins over Early')
  expect(text('.at-packed .f')).toBe('textures/sky.dds' + 'Early.bsa')
  await type(query('[aria-label="Search mods and files"]'), 'sea.dds')
  expect(cells().map(([name]) => name)).toEqual(['Loose'])
  await press('Open Plugins')
  expect(query('nav a[href="#plugins"]').getAttribute('aria-current')).toBe('page')
})

test('Ctrl+F goes to the search of the page, or of the window in front of it', async () => {
  await three()
  await mount()
  await visit('mods')
  // Browse stays behind the other pages, with its own search.
  const behind = document.createElement('div')
  behind.hidden = true
  behind.innerHTML = '<input type="search">'
  document.body.prepend(behind)
  const find = () => key(document.activeElement!, 'f', { ctrlKey: true })
  // The page behind a window is out of reach.
  await menuOf('Snow')
  await press('New section above')
  const name = field('Name')
  await act(async () => name.focus())
  await find()
  expect(document.activeElement).toBe(name)
  await press('Cancel')

  await find()
  const search = query<HTMLInputElement>('.at-modlist [type=search]')
  expect(document.activeElement).toBe(search)
  await type(search, 'Oak')
  await act(async () => query('nav a').focus())
  await find()
  // Whoever types now looks for something else.
  expect([search.selectionStart, search.selectionEnd]).toEqual([0, 3])
  behind.remove()
})
