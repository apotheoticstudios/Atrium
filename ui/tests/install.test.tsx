import { act } from 'react'
import { expect, test } from 'vitest'
import type { NexusDetails } from '../nexus'
import type { Row } from '../types'
import {
  add,
  button,
  dispatch,
  installed,
  key,
  labelled,
  launcher,
  load,
  mount,
  press,
} from './app'
import { profile, query, saved, text, type, until, visit, wait } from './app'
import { details, file, load as download, nexus, NOW } from './site'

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
const save = async (rows: Row[]) =>
  dispatch({ type: 'save', target: { id: 'default', revision: (await profile()).revision }, rows })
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
  expect(page.indexOf('Needs')).toBeLessThan(page.indexOf('Mod 2'))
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

/** The same skin for two bodies, of which one is enough. */
const skins = [
  need(2, { modName: 'Skin CBBE', choice: 0, fits: 'cbbe' }),
  need(3, { modName: 'Skin BHUNP', choice: 0, fits: 'bhunp' }),
]
const radios = () =>
  [...document.querySelectorAll('.at-page [role=radio]')].map(
    (radio) => `${radio.textContent}${radio.ariaChecked === 'true' ? ' on' : ''}`,
  )

test('one of several is enough, and the one for the body in the profile comes along', async () => {
  // Its page says that it is a body, not its name.
  const body = await add('Mine', 1, '1.0', { modId: 31126, fileId: 1 })
  await save([body])
  const own = site({ 1: [...skins, need(4, { check: true }), need(5, { optional: true })] })
  await browse(own)
  expect(radios()).toEqual(['Skin CBBE', 'Skin BHUNP on'])
  expect(text('.at-page .pickone')).toContain('Recommended: you use BHUNP')
  expect(text('.at-page .now')).toBe('Also installs Skin BHUNP.')
  expect(text('.at-page .body')).toContain('Mod 4Check this one')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 3 10', 'download 1 10'])
  // It may be needed, so it is not left out without a word.
  expect(text('.at-corner')).toContain('Mod 1 may need moreCheck whether you need Mod 4.')

  // The person can want the other one.
  const other = site({ 1: skins })
  await browse(other)
  await press('Skin CBBE')
  expect(radios()).toEqual(['Skin CBBE on', 'Skin BHUNP'])
  await press('Install Mod 1')
  expect(downloads(other)).toEqual(['download 2 10', 'download 1 10'])
})

test('without a clear sign, the person picks one of several', async () => {
  const bodies = [
    await add('One', 1, '1.0', { modId: 31126, fileId: 1 }),
    await add('Two', 2, '1.0', { modId: 198, fileId: 1 }),
  ]
  await save(bodies)
  const own = site({ 1: skins })
  await browse(own)
  expect(radios()).toEqual(['Skin CBBE', 'Skin BHUNP'])
  expect(text('.at-page .pickone')).not.toContain('Recommended')
  const install = () => query<HTMLButtonElement>('.at-page .get button')
  expect(install().disabled).toBe(true)
  expect(install().dataset.hint).toBe('First pick one of the mods that it needs')
  // The arrow keys go through them.
  await key(query('.at-page [role=radio]'), 'ArrowDown')
  await key(document.activeElement!, 'ArrowDown')
  expect(radios()).toEqual(['Skin CBBE', 'Skin BHUNP on'])
  expect(document.activeElement!.textContent).toBe('Skin BHUNP')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 3 10', 'download 1 10'])
})

test('one of several that is on already is enough', async () => {
  await save([await add('Skin', 1, '1.0', { modId: 2, fileId: 1 })])
  const own = site({ 1: skins })
  await browse(own)
  expect(radios()).toEqual(['Skin CBBE on', 'Skin BHUNP'])
  expect(document.querySelector('.at-page .now')).toBeNull()
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 1 10'])
})

test('a choice further down is a question, and the list leads to the one of a mod', async () => {
  const own = site({ 1: [need(6)], 6: skins, 9: skins })
  await browse(own)
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 6 10', 'download 1 10'])
  expect(text('.at-corner')).toContain(
    'Choose what Mod 6 needsMod 6 needs one of these: Skin CBBE and Skin BHUNP.',
  )
  await press('Show mod')
  await wait(250)
  expect(query('.at-page').getAttribute('aria-label')).toBe('Mod 6')
  // What another mod brings along later answers it.
  const later = site({ 1: [need(6), need(7)], 6: skins, 7: [need(3)] })
  await browse(later)
  await press('Install Mod 1')
  expect(downloads(later)).toContain('download 3 10')
  expect(document.querySelector('.at-corner')?.textContent ?? '').not.toContain('needs one of')
  // Nothing starts before that where the button has no room for the question.
  const other = site({ 1: [need(6)], 6: skins })
  await browse(other)
  await press('Install Mod 6')
  await wait(250)
  expect(downloads(other)).toEqual([])
  expect(text('.at-corner')).toContain('One of these is enough')
  expect(query('.at-page').getAttribute('aria-label')).toBe('Mod 6')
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

test('Settings has categories, and opens the one that was used last', async () => {
  const own = nexus({ account: async () => null })
  await mount({ nexus: own.api })
  await visit('settings')
  const tabs = () => [...document.querySelectorAll<HTMLElement>('main [role=tab]')]
  const open = () => query('main [aria-selected=true]').textContent
  const labels = () => [...document.querySelectorAll('.at-set .k')].map((el) => el.textContent)
  expect(tabs().map((tab) => tab.textContent)).toEqual(['Game', 'Library', 'Downloads', 'App'])
  expect(labels()).toEqual(['Skyrim', 'Version', 'Resolution', 'Deploy to'])
  tabs()[0].focus()
  await key(tabs()[0], 'ArrowLeft')
  expect(open()).toBe('App')
  expect(document.activeElement).toBe(tabs()[3])
  expect(labels()).toEqual(['Theme', 'Detailed log', 'Solved problems'])
  await visit('mods')
  await visit('settings')
  expect(open()).toBe('App')
  await visit('settings', 'Library')
  expect(labels()).toEqual(['Library', 'Backups', 'Import'])
})

test('everything can be larger, with the keys of a browser too, and it stays so', async () => {
  const sizes: number[] = []
  let wide = 1280
  /** A page that is twice as large is half as wide. */
  const fit = () => {
    window.innerWidth = Math.floor(wide / sizes.at(-1)!)
    window.dispatchEvent(new Event('resize'))
  }
  const zoom = async (size: number) => {
    await Promise.resolve()
    sizes.push(size)
    fit()
  }
  window.innerWidth = wide
  await mount({ zoom })
  await visit('settings', 'App')
  const size = labelled<HTMLSelectElement>('Size')
  const chosen = () => size.selectedOptions[0].textContent
  expect(chosen()).toBe('100%')
  await type(size, '1.5')
  expect(sizes).toEqual([1, 1.5])
  const ctrl = { ctrlKey: true }
  for (const name of ['+', '=', '+']) await key(document.body, name, ctrl)
  expect(chosen()).toBe('200%')
  await key(document.body, '-', ctrl)
  expect(chosen()).toBe('175%')
  // Without Ctrl they are only signs.
  await key(document.body, '-')
  expect(chosen()).toBe('175%')
  // A new window starts at 100 %.
  window.innerWidth = wide
  await mount({ zoom })
  expect(sizes.at(-1)).toBe(1.75)

  // A small window has no room for it, and gets the largest one that fits.
  wide = 1008
  await act(async () => fit())
  await until(() => sizes.at(-1) === 1.5)
  expect(sizes.at(-1)).toBe(1.5)
  await visit('settings', 'App')
  const small = labelled<HTMLSelectElement>('Size')
  expect(small.value).toBe('1.5')
  expect([...small.options].at(-1)!.value).toBe('1.5')
  await key(document.body, '+', ctrl)
  expect(sizes.at(-1)).toBe(1.5)
  wide = 1280
  await act(async () => fit())
  await until(() => sizes.at(-1) === 1.75)
  expect(sizes.at(-1)).toBe(1.75)

  await key(document.body, '0', ctrl)
  expect(sizes.at(-1)).toBe(1)
  window.innerWidth = 1024
})

test('Settings say how many downloads run at once', async () => {
  const own = nexus()
  await mount({ nexus: own.api })
  await visit('settings', 'Downloads')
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

test('two installations of a free account at the same time keep all of their pages', async () => {
  const own = site({})
  own.api.account = async () => ({ name: 'Sam', premium: false })
  own.known.links = true
  const { details: works } = own.api
  const answers = new Map<number, () => void>()
  own.api.details = async (id) => {
    if (id !== 1) await new Promise<void>((resolve) => answers.set(id, resolve))
    return works(id)
  }
  await browse(own)
  await press('Install Mod 2')
  await press('Install Mod 3')
  // Both were on their way before the first page opened.
  await act(async () => [...answers.values()].forEach((go) => go()))
  await wait()
  expect(text('.at-corner')).toContain('1 of 2: Mod 3')
  await press('Next page')
  expect(text('.at-corner')).toContain('2 of 2: Mod 2')
})

test('one mod that is gone does not keep the others from arriving', async () => {
  const own = site({ 1: [need(2), need(3)] })
  const { details: works } = own.api
  own.api.details = async (id) => {
    if (id === 2) throw { code: 'NOT_FOUND', message: 'This mod is gone.' }
    return works(id)
  }
  await browse(own)
  await press('Install all 2')
  expect(downloads(own)).toEqual(['download 3 10'])
  expect(text('.at-corner')).toContain('Can’t get Mod 2')
})

/** The page with this Skyrim. */
async function browseWith(own: ReturnType<typeof nexus>, runtime: string, skse = true) {
  const game = { folder: 'C:\\Skyrim', runtime: runtime + '.0', skse, valid: true }
  await mount({
    nexus: own.api,
    launcher: async (target, action) =>
      ({ ...(await launcher(target, action))!, game }) as Awaited<ReturnType<typeof launcher>>,
  })
  await visit('browse')
  await wait(420)
}

test('SKSE in the game folder is not missing', async () => {
  await browseWith(site({ 1: [need(30379, { modName: 'SKSE' })] }), '1.6.1170')
  expect(document.querySelector('.at-page .now')).toBeNull()
  expect(text('.at-page .need')).toBe('SKSEIn the game folder')
})

test('Install takes the newest file for the version of Skyrim, also of what is required', async () => {
  const files = [
    file(10, { name: 'Oak', version: '3.0', description: 'For Skyrim 1.7.104', date: 9 }),
    ...[11, 12].map((id) =>
      file(id, {
        ...{ name: 'Oak', version: '2.' + id, date: id - 10, primary: 0 },
        ...{ category: 'OLD_VERSION', description: 'For Skyrim 1.6.1170' },
      }),
    ),
  ]
  const own = nexus({
    details: async (id) => details(id, { needs: id === 1 ? [need(2)] : [], files }),
  })
  await browseWith(own, '1.6.1170')
  expect(text('.at-page')).toContain('Installs 2.12, the newest for Skyrim 1.6.1170.')
  expect(text('.at-page')).not.toContain('1.6.1170.0')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 2 12', 'download 1 12'])

  // Nothing is installed that the author names for another Skyrim only.
  const other = nexus({ details: own.api.details })
  await browseWith(other, '1.5.97')
  expect(text('.at-page')).toContain('for other versions than your Skyrim 1.5.97')
  await press('Install Mod 1')
  expect(downloads(other)).toEqual([])
  expect(text('.at-corner')).toContain(
    'The authors only name other versions than your Skyrim 1.5.97.',
  )
  await press('Show files')
  expect(text('.at-page')).toContain('For another Skyrim')
})

test('a mod of the library that the profile does not use is turned on, not downloaded', async () => {
  await add('Oak', 1, '2.0', { modId: 1, fileId: 10 })
  await add('Snow', 2, '2.0', { modId: 2, fileId: 10 })
  const own = site({ 1: [need(2)] })
  await browse(own)
  expect(text('.at-page .get')).toBe('Enable')
  await press('Enable Mod 1')
  await press('Enable Mod 2')
  await saved()
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true, true])
  expect(text('.at-page .get')).toBe('In library')
  expect(button('Enable Mod 2')).toBeUndefined()
  expect(downloads(own)).toEqual([])
})

test('a page with a newer number than its file offers no update, and loads nothing twice', async () => {
  const { variantId } = await add('Oak', 1, '1.9', { modId: 1, fileId: 10 })
  const own = site({})
  await browse(own)
  // Without a check, only the numbers can say it.
  expect(text('.hit .tag')).toBe('Update')
  await press('Update Mod 1')
  expect(downloads(own)).toEqual([])
  expect(text('.at-corner')).toContain('Already in the library')

  const source = { variantId, modId: 1, fileId: 10, checked: NOW }
  own.known.sources = [{ ...source, outcome: { type: 'current' } }]
  await browse(own)
  expect(text('.hit .tag')).toBe('In library')
  // The page changed after that check.
  own.known.sources = [{ ...source, checked: 1, outcome: { type: 'current' } }]
  await browse(own)
  expect(text('.hit .tag')).toBe('Update')
})

test('several mods without a clear file are chosen one after another', async () => {
  const files = [file(10, { primary: 0 }), file(11, { primary: 0, name: 'Other' })]
  const own = site({ 1: [need(2), need(3), need(4)] }, { files })
  const { details: works } = own.api
  own.api.details = async (id) => {
    if (id === 4) throw { code: 'NOT_FOUND', message: 'This mod is gone.' }
    return works(id)
  }
  await browse(own)
  await press('Install Mod 1')
  expect(text('.at-corner')).toContain('Choose a file of Mod 2 and Mod 3')
  expect(text('.at-corner')).toContain('Can’t get Mod 4 from Nexus Mods.')
  await press('Show files')
  const shown = () => query('.at-page').getAttribute('aria-label')
  expect(shown()).toBe('Mod 2')
  expect(text('.at-corner')).not.toContain('Choose a file')
  await press('Install Other')
  await wait()
  expect(shown()).toBe('Mod 3')
  await press('Install Other')
  expect(shown()).toBe('Mod 3')
  expect(downloads(own)).toEqual(['download 1 10', 'download 2 11', 'download 3 11'])
})

/** A mod with a file for the newest Skyrim and an older one for 1.6.1170. */
const twoFiles = [
  file(10, { name: 'Oak', version: '3.0', description: 'For Skyrim 1.7.104', date: 9 }),
  file(12, {
    ...{ name: 'Oak', version: '2.0', description: 'For Skyrim 1.6.1170', date: 2 },
    ...{ category: 'OLD_VERSION', primary: 0 },
  }),
]

test('an older file that is right for this Skyrim is no update afterwards', async () => {
  const own = nexus({
    details: async (id) => details(id, { files: id === 1 ? twoFiles : [file(10)] }),
  })
  own.known.zip = 4
  await browseWith(own, '1.6.1170')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 1 12'])
  await own.finish('1-12', { filename: 'Mod-1-2-0-1600000000.zip' })
  await installed()
  expect(text('.hit .tag')).toBe('In library')
})

test('what others only list for another Skyrim is left out', async () => {
  const own = nexus({
    details: async (id) =>
      details(id, {
        needs: id === 1 ? [need(2), need(106441, { modName: 'BEES' })] : [],
        files: [file(10, id === 2 ? { description: 'For Skyrim 1.5.97 only' } : {})],
      }),
  })
  await browseWith(own, '1.6.1170')
  expect(text('.at-page')).toContain('BEESPart of your Skyrim')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 1 10'])
  expect(text('.at-corner')).toContain('Left out Mod 2')
  await press('Show files')
  expect(query('.at-page').getAttribute('aria-label')).toBe('Mod 2')

  // Older ones need both.
  const other = nexus({ details: own.api.details })
  await browseWith(other, '1.5.97')
  await press('Install Mod 1')
  expect(downloads(other)).toEqual(['download 2 10', 'download 106441 10', 'download 1 10'])
})

test('a required mod that is here for another Skyrim is replaced by the right version', async () => {
  const own = nexus({
    details: async (id) =>
      details(id, { needs: id === 1 ? [need(2)] : [], files: id === 2 ? twoFiles : [file(10)] }),
  })
  const wrong = await add('Oak', 1, '3.0', { modId: 2, fileId: 10 })
  await save([wrong])
  await browseWith(own, '1.6.1170')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 2 12', 'download 1 10'])

  // The library can have the right version already.
  const right = await add('Oak', 2, '2.0', { modId: 2, fileId: 12 })
  const other = nexus({ details: own.api.details })
  await browseWith(other, '1.6.1170')
  await press('Install Mod 1')
  await saved()
  expect(downloads(other)).toEqual(['download 1 10'])
  expect((await profile()).rows).toEqual([right])
})

test('Enable turns on the version that is for this Skyrim', async () => {
  const right = await add('Oak', 1, '2.0', { modId: 1, fileId: 12 })
  await add('Oak', 2, '3.0', { modId: 1, fileId: 10 })
  const own = nexus({ details: async (id) => details(id, { files: twoFiles }) })
  await browseWith(own, '1.6.1170')
  await press('Enable Mod 1')
  await saved()
  expect((await profile()).rows).toEqual([right])

  // Without an answer from Nexus Mods, it is turned on all the same.
  await save([])
  own.api.details = async () => Promise.reject({ code: 'OFFLINE', message: 'No connection.' })
  await browseWith(own, '1.6.1170')
  await press('Enable Mod 1')
  await saved()
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true])
  expect(downloads(own)).toEqual([])
})

test('a file that needs a preloader brings it along', async () => {
  const files = [
    file(10, { name: 'Fixes', primary: 0, description: 'Requires the Preloader found below.' }),
    file(11, { name: 'Fixes - Preloader', primary: 0, filename: 'Loader-1-1-0-1700000000.zip' }),
  ]
  const own = nexus({
    details: async (id) =>
      details(id, { needs: id === 2 ? [need(1)] : [], files: id === 1 ? files : [file(12)] }),
  })
  await browseWith(own, '1.6.1170')
  expect(text('.at-page .now')).toBe('Also installs Fixes - Preloader.')
  await press('Install Mod 1')
  expect(downloads(own)).toEqual(['download 1 10', 'download 1 11'])

  // Whoever has one of them gets the other.
  const fixes = await add('Fixes', 1, '1.0', { modId: 1, fileId: 10 })
  const other = nexus({ details: own.api.details })
  await browseWith(other, '1.6.1170')
  await press('Install Mod 2')
  expect(downloads(other)).toEqual(['download 1 11', 'download 2 12'])

  // Both are turned on for a mod that needs them.
  const loader = await add('Preloader', 2, '1.0', { modId: 1, fileId: 11 })
  await save([])
  const last = nexus({ details: own.api.details })
  await browseWith(last, '1.6.1170')
  await press('Install Mod 2')
  await saved()
  expect(downloads(last)).toEqual(['download 2 12'])
  expect((await profile()).rows).toEqual([fixes, loader])
})

test('a file and its preloader arrive as two mods', async () => {
  const files = [
    file(10, { name: 'Fixes - Main File', description: 'Requires the Preloader found below.' }),
    file(11, { name: 'Fixes - Preloader', primary: 0, groupId: 2 }),
  ]
  const own = nexus({ details: async (id) => details(id, { files }) })
  await browseWith(own, '1.6.1170')
  await press('Install Mod 1')
  await own.finish('1-10', { filename: 'Fixes - Main File-1-7-0-1700000000.zip' })
  await own.finish('1-11', { filename: 'Fixes - Preloader-1-7-1600000000.zip' })
  await installed()
  await saved()
  const { variants } = await load()
  expect(variants.map(({ name }) => name).sort()).toEqual(['Fixes - Preloader', 'Mod 1'])
  expect(new Set(variants.map(({ modId }) => modId)).size).toBe(2)
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true, true])
  expect(text('.at-page .get')).toBe('In library')
})
