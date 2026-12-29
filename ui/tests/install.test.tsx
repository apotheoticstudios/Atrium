import { act } from 'react'
import { expect, test } from 'vitest'
import type { NexusDetails } from '../nexus'
import { add, button, dispatch, installed, labelled, load, mount, press } from './app'
import { profile, query, text, type, visit, wait } from './app'
import { details, file, load as download, nexus } from './site'

const need = (id: number, more: Partial<NexusDetails['needs'][number]> = {}) => ({
  modId: String(id),
  gameId: '1704',
  modName: 'Mod ' + id,
  notes: null,
  optional: false,
  ...more,
})
/** Nexus Mods, where each of these mods needs the others. */
function site(needs: Record<number, NexusDetails['needs']>, more: Partial<NexusDetails> = {}) {
  return nexus({
    details: async (id) =>
      details(id, {
        needs: needs[id] ?? [],
        files: [file(10, { filename: `Mod-${id}-2-0-1600000000.zip` })],
        ...(id === 1 ? {} : more),
      }),
  })
}
const downloads = (own: ReturnType<typeof nexus>) =>
  own.done.filter((what) => what.startsWith('download '))
async function browse(own: ReturnType<typeof nexus>) {
  await mount({ nexus: own.api })
  await visit('browse')
  await wait(420)
}

test('Install also gets what the mod requires, and what that requires, but nothing optional', async () => {
  const own = site({
    1: [need(2), need(3, { optional: true, notes: 'For the patch' }), need(0, { gameId: '0' })],
    // They can need each other.
    2: [need(4), need(1), need(30379, { modName: 'SKSE' })],
  })
  await browse(own)
  expect(text('.at-page .now')).toBe('Also installs Mod 2.')
  const page = text('.at-page .body')
  expect(page.indexOf('Required')).toBeLessThan(page.indexOf('Mod 2'))
  expect(page.indexOf('Mod 2')).toBeLessThan(page.indexOf('Optional'))
  expect(page.indexOf('Optional')).toBeLessThan(page.indexOf('Mod 3For the patch'))
  await press('Install Mod 1')
  // Whatever is needed comes first.
  expect(downloads(own)).toEqual([
    'download 4 10',
    'download 30379 10',
    'download 2 10',
    'download 1 10',
  ])
  expect(button('Downloading Mod 1')!.disabled).toBe(true)
  // One press is enough for an optional one too.
  await press('Install Mod 3')
  expect(downloads(own).at(-1)).toBe('download 3 10')
})

test('what the library has already is turned on instead', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 2, fileId: 8 })
  const snow = await add('Snow', 2, '1.0', { modId: 3, fileId: 8 })
  const rows = [{ ...oak, enabled: false }]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  const own = site({ 1: [need(2), need(3)] })
  own.known.zip = 4
  await browse(own)
  expect(document.querySelector('.at-page .now')).toBeNull()
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 1 10'])
  await own.finish('1-10', { filename: 'Mod-1-2-0-1600000000.zip' })
  await installed()
  const { variants } = await load()
  const names = (await profile()).rows.map((row) => {
    const { name } = variants.find((v) => v.id === row.variantId)!
    return row.enabled ? name : name + ' (off)'
  })
  expect(names).toEqual(['Oak', 'Snow', 'Mod 1'])
  expect((await profile()).rows[1].variantId).toBe(snow.variantId)
})

test('many mods at once ask first, and one without a clear file asks for that', async () => {
  const many = Array.from({ length: 11 }, (_, i) => need(i + 2))
  const own = site({ 1: many })
  await browse(own)
  await press('Install Mod 1')
  expect(text('.at-corner')).toContain('This needs 11 more mods')
  expect(downloads(own)).toEqual([])
  await press('Only what I chose')
  expect(downloads(own)).toEqual(['download 1 10'])

  const files = [file(10, { primary: 0 }), file(11, { primary: 0, name: 'Other' })]
  const other = site({ 1: [need(2)] }, { files })
  await browse(other)
  await press('Install Mod 1')
  expect(downloads(other)).toEqual(['download 1 10'])
  expect(text('.at-corner')).toContain('Choose a file of Mod 2')
  await press('Show files')
  await wait(250)
  expect(query('.at-page').getAttribute('aria-label')).toBe('Mod 2')
  expect(query('.at-page [role=tab][aria-selected=true]').textContent).toContain('Files')
})

test('a free account goes through the pages of all that is needed', async () => {
  const own = site({ 1: [need(2)] })
  own.api.account = async () => ({ name: 'Sam', premium: false })
  own.known.links = true
  await browse(own)
  await press('Install Mod 1')
  const opened = () => own.done.filter((what) => what.startsWith('openPage'))
  expect(opened()).toEqual(['openPage 2 10'])
  expect(text('.at-corner')).toContain('1 of 2: Mod 2')
  // Another one goes first, and the pages from before stay.
  await press('Install Mod 3')
  expect(text('.at-corner')).toContain('1 of 3: Mod 3')
  await press('Next page')
  expect(opened()).toEqual(['openPage 2 10', 'openPage 3 10', 'openPage 2 10'])
  own.done.length = 0
  own.all.downloads = [download(10, { id: '2-10', modId: 2, name: 'Mod 2' })]
  await own.tell()
  expect(opened()).toEqual(['openPage 1 10'])
  own.all.downloads = [...own.all.downloads, download(10)]
  await own.tell()
  expect(button('Stop')).toBeUndefined()
})

test('Settings say how many downloads run at once', async () => {
  const own = nexus()
  await mount({ nexus: own.api })
  await visit('settings')
  const most = labelled<HTMLSelectElement>('Downloads at once')
  expect(most.value).toBe('5')
  await type(most, '2')
  await wait()
  expect(own.done).toContain('atOnce 2')
  expect(labelled<HTMLSelectElement>('Downloads at once').value).toBe('2')
})

test('a mod whose requirements cannot be found is installed anyway', async () => {
  const own = site({ 1: [need(2)] })
  const { details: works } = own.api
  own.api.details = async (id) => {
    if (id === 2) throw { code: 'NOT_FOUND', message: 'This mod is gone.' }
    return works(id)
  }
  await browse(own)
  await act(async () => button('Install Mod 1')!.click())
  await wait()
  expect(downloads(own)).toEqual(['download 1 10'])
  expect(text('.at-corner')).toContain('Can’t get Mod 2')
})
