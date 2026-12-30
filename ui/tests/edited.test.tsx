import { readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Edited } from '../requests'
import {
  app,
  bridge,
  button,
  desk,
  load,
  mount,
  press,
  query,
  text,
  twoMods,
  visit,
  wait,
} from './app'

const pine = (mod: string) => join(app.dir, 'library.library', 'Mods', mod + ' 1.0', 'pine.txt')
/** Saves it the way most editors do: as a new file in place of the old one. */
function edit(mod: string, value: string) {
  rmSync(pine(mod))
  writeFileSync(pine(mod), value)
  const before = Date.now() / 1000 - 20
  utimesSync(pine(mod), before, before)
}
const look = (): Promise<Edited[]> => bridge({ tidy: null })
let tell = async () => {}
/** The desktop tells the page what it found again and again. */
const watched = {
  ...desk,
  edited: async (cb: (files: Edited[]) => void) => {
    tell = async () => {
      const files = await look()
      await act(async () => cb(files))
      await wait(100)
    }
    return () => {}
  },
}

test('a file that was changed in the folder of its mod is kept as a mod, or put back', async () => {
  await twoMods()
  await look()
  edit('Oak', 'mine')
  await mount({ desk: watched })
  await tell()
  expect(text('.at-note')).toContain('A mod file was changed')
  expect(text('.at-note')).toContain(
    'pine.txt in the folder of Oak is different now. Which one do you want?',
  )
  // Nothing is decided by closing it, and it does not come back at once.
  await act(async () => query('.at-note .x').click())
  await tell()
  expect(document.querySelector('.at-note')).toBeNull()
  expect(readFileSync(pine('Oak'), 'utf8')).toBe('mine')

  edit('Snow', 'yours')
  await tell()
  expect(text('.at-note')).toContain('2 mod files were changed')
  await press('Keep the changed files')
  await wait(300)
  // Both are for the same place in the game, so one mod cannot have them both.
  expect(text('.at-note')).toContain('Added Changed files')
  await act(async () => query('.at-note .x').click())
  await wait(100)
  expect(text('.at-note')).toContain('A mod file was changed')
  await press('Use the original file')
  await wait(300)
  expect(document.querySelector('.at-note')).toBeNull()
  expect([pine('Oak'), pine('Snow')].map((path) => readFileSync(path, 'utf8'))).toEqual(['1', '2'])
  const { variants, profiles } = await load()
  const made = variants.filter(({ name }) => name === 'Changed files')
  expect(made).toHaveLength(1)
  expect(profiles[0].rows.at(-1)).toMatchObject({ variantId: made[0].id, enabled: true })
  expect(await look()).toEqual([])
})

test('nothing asks about a changed file while a program runs', async () => {
  await twoMods()
  await look()
  edit('Oak', 'mine')
  const files = await look()
  const run = { game: false, subject: 'Forge', program: 'Forge.exe', files: [], code: null }
  await bridge({ run, target: null })
  let found = (_: Edited[]) => {}
  await mount({ desk: { ...watched, edited: async (cb) => ((found = cb), () => {}) } })
  await wait(100)
  await act(async () => found(files))
  await wait(100)
  expect(document.querySelector('.at-note')).toBeNull()
})

test('the menus of a mod open the folder of its version', async () => {
  await twoMods()
  const asked: unknown[] = []
  const ask: typeof desk.ask = (type, more) => (asked.push([type, more]), desk.ask(type, more))
  await mount({ desk: { ...desk, ask } })
  for (const page of ['library', 'mods'] as const) {
    await visit(page)
    asked.length = 0
    await act(async () => {
      const row = query(page === 'mods' ? '.at-modlist .at-mod' : '[data-id]')
      row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }))
    })
    expect(button('Open folder')).toBeDefined()
    await press('Open folder')
    await wait(50)
    expect(asked).toContainEqual(['modFolder', { id: expect.any(String) }])
  }
  expect(readFileSync(pine('Oak'), 'utf8')).toBe('1')
  expect(document.querySelector('.at-note')).toBeNull()
})

test('a question about a changed file goes once the original is back', async () => {
  await twoMods()
  await look()
  edit('Oak', 'mine')
  await mount({ desk: watched })
  await tell()
  expect(text('.at-note')).toContain('A mod file was changed')
  edit('Oak', '1')
  await tell()
  expect(document.querySelector('.at-note')).toBeNull()
  // The next change is a new question, and another message stays where it is.
  edit('Oak', 'mine')
  await tell()
  expect(text('.at-note')).toContain('A mod file was changed')
  // It is changed back right before the click.
  edit('Oak', '1')
  await press('Keep the changed file')
  await wait(300)
  expect(document.querySelector('.at-note')).toBeNull()
  expect((await load()).variants.map(({ name }) => name)).not.toContain('Changed files')
})
