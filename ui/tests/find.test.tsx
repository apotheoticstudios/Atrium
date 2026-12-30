import { chmodSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Event, GameFiles } from '../history'
import type { Desk } from '../requests'
import {
  add,
  app,
  bridge,
  button,
  deployment,
  desk,
  dispatch,
  field,
  launcher,
  load,
  mount,
  press,
  query,
  text,
  type,
  visit,
  wait,
} from './app'

/** Oak, Snow, Lake and Pine, all of them on. */
async function fourMods() {
  const rows = []
  for (const [i, name] of ['Oak', 'Snow', 'Lake', 'Pine'].entries()) rows.push(await add(name, i))
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
}
const panel = () => text('.at-search')
/** Which mods are on in the open profile. */
async function on() {
  const { variants, profiles, selectedId } = await load()
  const { rows } = profiles.find(({ id }) => id === selectedId)!
  return rows
    .filter((row) => row.enabled)
    .map((row) => variants.find(({ id }) => id === row.variantId)!.name)
}

test('a search halves the mods until one is left, and turns that one off', async () => {
  await fourMods()
  await mount()
  await visit('problems')
  await wait(300)
  await press('Find a broken mod')
  expect(text('dialog')).toContain('After about 2 starts')
  // Skyrim never went well, so nothing is new since then.
  expect(field('Among').querySelectorAll('option')[1].disabled).toBe(true)
  await press('Begin')
  await wait(300)
  expect(document.querySelector('dialog')).toBeNull()
  expect(panel()).toContain('4 mods left, about 2 more starts')
  expect(await on()).toEqual(['Oak', 'Snow'])
  expect(button('Find a broken mod')!.disabled).toBe(true)

  // It still comes up, so it is Oak or Snow. Then it is gone, so it is Snow.
  await press('Yes')
  await wait(300)
  expect(panel()).toContain('2 mods left, about 1 more start')
  // Lake and Pine are cleared, so they are on again.
  expect(await on()).toEqual(['Oak', 'Lake', 'Pine'])
  await press('Show mods')
  expect(text('.at-paths')).toBe('Oak 1.0Snow 1.0')
  await press('Done')
  await press('No')
  await wait(300)
  expect(panel()).toContain('Most likely it is Snow 1.0')
  await press('Disable it')
  await wait(300)
  expect(document.querySelector('.at-search')).toBeNull()
  expect(text('.at-note')).toContain('enable it again in the mods of Default')
  expect((await load()).profiles).toHaveLength(1)
  expect(await on()).toEqual(['Oak', 'Lake', 'Pine'])
})

test('a search goes on from another profile, and asks once Skyrim has ended', async () => {
  await fourMods()
  await launcher(null, { type: 'demo' })
  await deployment.choose()
  let tell: Parameters<Desk['runs']>[0] = () => {}
  const runs: Desk['runs'] = async (cb) => {
    tell = cb
    return () => {}
  }
  await mount({ desk: { ...desk, runs } })
  await visit('problems')
  await wait(300)
  await press('Find a broken mod')
  await press('Begin')
  await wait(300)
  const [search] = await desk.ask('searches')
  await dispatch({ type: 'select', id: 'default' })
  await mount({ desk: { ...desk, runs } })
  await visit('problems')
  await wait(100)
  expect(panel()).toContain('This search in Default goes on in its copy Search')
  expect(button('Yes')).toBeUndefined()
  await press('Go on')
  await wait(300)
  expect(panel()).toContain('Is the problem still there?')

  await visit('mods')
  const trial = (await load()).profiles.find(({ id }) => id === search.trial)!
  const run = { game: true, subject: 'Skyrim', program: 'library.demo/SkyrimSE.exe' }
  const target = { id: trial.id, revision: trial.revision }
  const event = bridge({ run: { ...run, files: [], code: 0xc0000005 }, target }) as Event
  await act(async () => tell(event))
  await wait(300)
  expect(panel()).toContain('Is the problem still there?')
  expect(document.querySelector('.at-note')).toBeNull()

  await press('End search')
  await wait(300)
  expect(document.querySelector('.at-search')).toBeNull()
  expect(await on()).toEqual(['Oak', 'Snow', 'Lake', 'Pine'])
})

test('a copy that is deployed stays until its profile is deployed again', async () => {
  await fourMods()
  await deployment.choose()
  await mount()
  await visit('problems')
  await wait(300)
  await press('Find a broken mod')
  await press('Begin')
  await wait(300)
  await press('Deploy')
  await wait(500)
  const [{ trial }] = await desk.ask('searches')
  expect((await deployment.status()).deployed?.id).toBe(trial)
  await press('Yes')
  await wait(300)
  await press('Yes')
  await wait(300)
  // Atrium asks about a changed file before it deploys the profile, so the copy stays for now.
  const pine = join(app.dir, 'test-data', 'pine.txt')
  writeFileSync(pine, 'MINE')
  await press('Disable it')
  await wait(300)
  expect(text('.at-note')).toContain('A mod file was changed')
  expect(panel()).toContain('Deploy Default to end the search')
  expect(await on()).toEqual(['Snow', 'Lake', 'Pine'])
  expect((await load()).profiles).toHaveLength(2)

  // It is still there to go on with.
  await press('Keep searching')
  await wait(300)
  expect(panel()).toContain('Most likely it is Oak 1.0')
  await press('End search')
  await wait(300)
  await press('Use the original file')
  await wait(800)
  expect((await deployment.status()).deployed?.id).toBe('default')
  expect(document.querySelector('.at-search')).toBeNull()
  expect((await load()).profiles).toHaveLength(1)
  expect(await on()).toEqual(['Snow', 'Lake', 'Pine'])
})

test('turning off the mod at the end of a search deploys the profile without it', async () => {
  await fourMods()
  await deployment.choose()
  await mount()
  await visit('problems')
  await wait(300)
  await press('Find a broken mod')
  await press('Begin')
  await wait(300)
  await press('Deploy')
  await wait(300)
  await press('Yes')
  await wait(300)
  await press('Yes')
  await wait(300)
  await press('Disable it')
  await wait(800)
  expect((await deployment.status()).deployed?.id).toBe('default')
  expect(document.querySelector('.at-search')).toBeNull()
  expect((await load()).profiles).toHaveLength(1)
  expect(await on()).toEqual(['Snow', 'Lake', 'Pine'])
  expect(text('.at-note')).toContain('Disabled Oak')
  expect(text('.at-deploy')).toBe('Deployed')
})

test('a search can stay with what is new since Skyrim last went well', async () => {
  await launcher(null, { type: 'demo' })
  const old = [await add('Oak', 1), await add('Snow', 2), await add('Lake', 3)]
  await dispatch({
    type: 'save',
    target: { id: 'default', revision: 1 },
    rows: [old[0], old[1], { ...old[2], enabled: false }],
  })
  const { id, revision } = (await load()).profiles[0]
  const run = { game: true, subject: 'Skyrim', program: 'library.demo/SkyrimSE.exe' }
  bridge({ run: { ...run, files: [], code: 0 }, target: { id, revision } })
  // Lake is on now, Snow is another version, and Pine is new.
  const rows = [old[0], await add('Snow', 4, '2.0'), old[2], await add('Pine', 5)]
  await dispatch({ type: 'save', target: { id, revision }, rows })
  await mount()
  await visit('problems')
  await wait(300)
  await press('Find a broken mod')
  await wait(200)
  const among = field('Among') as unknown as HTMLSelectElement
  expect(among.options[1].textContent).toBe('New since the last good run, 3 mods')
  await type(among, 'few')
  await press('Begin')
  await wait(300)
  await press('Show mods')
  expect(text('.at-paths')).toBe('Snow 2.0Lake 1.0Pine 1.0')
})

test('a check of every file names what is damaged and who needs it', async () => {
  await fourMods()
  await mount()
  await visit('problems')
  await wait(300)
  await press('More')
  await press('Check library files')
  await press('Check')
  await wait(300)
  expect(text('dialog')).toContain('Nothing is damaged. Atrium read 8 files')
  await press('Done')

  const blobs = join(app.dir, 'library.library', 'blobs')
  const [blob] = readdirSync(blobs, { recursive: true, withFileTypes: true }).filter((file) =>
    file.isFile(),
  )
  const path = join(blob.parentPath, blob.name)
  chmodSync(path, 0o644)
  writeFileSync(path, 'broken')
  await press('More')
  await press('Check library files')
  await press('Check')
  await wait(300)
  expect(text('dialog')).toContain('1 file of 8 is damaged.')
  expect(text('[aria-label="Files of mods"]')).toMatch(/pine\.txtChanged, \w+ 1\.0$/)
})

test('the files of Skyrim are compared with the list of Steam', async () => {
  let answer: GameFiles | undefined
  const ask = (async (type: 'events', more: Record<string, unknown>) =>
    String(type) === 'checkGameFiles' && answer ? answer : desk.ask(type, more)) as Desk['ask']
  await launcher(null, { type: 'demo' })
  await mount({ desk: { ...desk, ask } })
  await visit('problems')
  await wait(300)
  await press('Check Skyrim’s folder')
  await wait(50)
  // The demo is not from Steam.
  expect(text('dialog [role=alert]')).toContain('Only Steam keeps a list of the original files.')
  await press('Done')

  const missing = Array.from({ length: 30 }, (_, i) => `Data/Lost ${i}.bsa`)
  answer = { missing, changed: ['SkyrimSE.exe'], same: 90 }
  await press('Check Skyrim’s folder')
  await wait(50)
  expect(text('[aria-label="Another size"]')).toContain('SkyrimSE.exe')
  expect(query('[aria-label=Missing]').querySelectorAll('li')).toHaveLength(10)
  await press('Show all 30')
  expect(query('[aria-label=Missing]').querySelectorAll('li')).toHaveLength(30)
  await press('Done')
  answer = { missing: [], changed: [], same: 90 }
  await press('Check Skyrim’s folder')
  await wait(50)
  expect(text('dialog')).toContain('All 90 files are as large as in the list of Steam.')
})
