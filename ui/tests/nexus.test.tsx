import { act } from 'react'
import { expect, test } from 'vitest'
import type { AppProps } from '../App'
import type { Dispatch } from '../types'
import { add, app, button, column, dispatch, field, key, labelled, library } from './app'
import { load as workspace } from './app'
import { mount, offerOf, press, profile, query, rightClick, saved, text, type } from './app'
import { visit, wait } from './app'
import { details, file, mod, nexus } from './site'

const hits = () => [...document.querySelectorAll('.hit .name')].map((el) => el.textContent)
/** Searches wait for a pause in the typing, and details for one on the arrow keys. */
const settle = () => wait(420)
const search = () => labelled<HTMLInputElement>('Search Nexus Mods, or paste a link to a mod')
/** The bridge names its ZIPs itself, so the library gets this name for them. */
const named =
  (filename: string): Dispatch =>
  async (action) => {
    const data = await dispatch(action)
    const variants = data.variants.map((v) => ({ ...v, archive: { ...v.archive!, filename } }))
    return { ...data, variants }
  }
async function browse(own: ReturnType<typeof nexus>, props: Partial<AppProps> = {}) {
  await mount({ nexus: own.api, ...props })
  await visit('browse')
  await settle()
}

test('a key signs in once, stays out of the page, and signing out deletes it', async () => {
  const keys: string[] = []
  let works = false
  const own = nexus({
    account: async () => null,
    signIn: async (key) => {
      keys.push(key)
      if (!works) throw { code: 'NEXUS_KEY', message: 'Nexus Mods does not accept this key.' }
      return { name: 'Sam', premium: false }
    },
  })
  await mount({ nexus: own.api })
  await visit('settings')
  const input = labelled<HTMLInputElement>('Personal API key')
  expect(input.type).toBe('password')
  expect(button('Sign in')!.disabled).toBe(true)
  await press('Get a key')
  await type(input, 'my-secret')
  await press('Sign in')
  expect(text('.at-set')).toContain('does not accept this key')
  works = true
  await key(input, 'Enter')
  expect(text('.at-set')).toContain('Sam, Free')
  expect(document.querySelector('[aria-label="Personal API key"]')).toBeNull()
  expect(keys).toEqual(['my-secret', 'my-secret'])
  expect(document.body.innerHTML + JSON.stringify({ ...localStorage })).not.toContain('my-secret')
  await press('Sign out')
  expect(labelled<HTMLInputElement>('Personal API key').value).toBe('')
  expect(own.done).toEqual(['open null undefined', 'signOut'])
})

test('without a connection, the account says so and can still sign out', async () => {
  let online = false
  const own = nexus({
    account: async () => {
      if (!online) throw { code: 'OFFLINE', message: 'Can’t reach Nexus Mods.' }
      return { name: 'Sam', premium: true }
    },
  })
  await mount({ nexus: own.api })
  await visit('settings')
  expect(text('.at-set')).toContain('Can’t reach Nexus Mods.')
  expect(button('Sign out')).toBeDefined()
  online = true
  await press('Try again')
  expect(text('.at-set')).toContain('Sam, Premium')
})

test('Browse lists mods, loads more near the end and opens the one that is picked', async () => {
  const own = nexus()
  await browse(own)
  expect(own.asked[0]).toMatchObject({ sort: 'endorsements', up: false, adult: null, offset: 0 })
  expect(own.asked[0].since).toBeGreaterThan(Date.now() / 1000 - 8 * 24 * 60 * 60)
  expect(hits()).toHaveLength(20)
  expect(text('.count')).toBe('30 results')
  expect(text('.at-page h2')).toBe('Mod 1')
  await act(async () => query('.at-hits').dispatchEvent(new Event('scroll')))
  await wait()
  expect(own.asked[1].offset).toBe(20)
  expect(hits()).toHaveLength(30)
  await act(async () => query('.at-hits').dispatchEvent(new Event('scroll')))
  expect(own.asked).toHaveLength(2)

  const [first] = document.querySelectorAll<HTMLElement>('.hit')
  first.focus()
  await key(first, 'ArrowDown')
  expect(document.activeElement!.textContent).toContain('Mod 2')
  expect(text('.at-page h2')).toBe('Mod 2')

  // Another page does not lose the place.
  await visit('mods')
  await visit('browse')
  expect(hits()).toHaveLength(30)
  expect(text('.at-page h2')).toBe('Mod 2')
  expect(own.asked).toHaveLength(2)
})

test('views, search, filters and links ask Nexus Mods again', async () => {
  const own = nexus()
  await browse(own)
  await press('New')
  await settle()
  expect(own.asked.at(-1)).toMatchObject({ sort: 'createdAt', since: null })
  const before = own.asked.length
  await type(search(), 'o')
  await type(search(), 'oak')
  await settle()
  expect(own.asked).toHaveLength(before + 1)
  expect(own.asked.at(-1)!.text).toBe('oak')

  await press('Filters')
  await act(async () => query('.ticks input').click())
  // Tags only show up once something is typed, and chosen ones stay.
  expect(button('Magic')).toBeUndefined()
  await type(labelled('Find a tag'), 'mag')
  await press('Magic')
  await type(labelled('Find a tag'), '')
  await press('Magic, must have')
  await settle()
  expect(own.asked.at(-1)).toMatchObject({ categories: ['Armour'], withoutTags: ['Magic'] })
  await press('Remove Armour')
  await settle()
  expect(own.asked.at(-1)).toMatchObject({ categories: [], withoutTags: ['Magic'] })
  await key(query('.at-filters'), 'Escape')
  expect(document.querySelector('.at-filters')).toBeNull()

  await type(search(), 'https://www.nexusmods.com/games/skyrimspecialedition/mods/777?tab=files')
  await settle()
  await wait(250)
  expect(search().value).toBe('')
  expect(text('.at-page h2')).toBe('Mod 777')
})

test('without a connection there is one way on, and it comes back', async () => {
  let online = false
  const works = nexus()
  const own = nexus({
    mods: async (query) => {
      if (!online) throw { code: 'OFFLINE', message: 'Can’t reach Nexus Mods.' }
      return works.api.mods(query)
    },
  })
  await browse(own)
  expect(text('.at-off')).toContain('Can’t reach Nexus Mods.')
  await press('Try again')
  await settle()
  expect(hits()).toHaveLength(0)
  online = true
  await act(async () => window.dispatchEvent(new Event('online')))
  await settle()
  expect(hits()).toHaveLength(20)
})

test('a description is only ever text', async () => {
  const evil = '&lt;img src=x onerror=alert(1)&gt;<script>alert(1)</script>[b]Oak[/b]'
  const own = nexus({
    details: async (id) =>
      details(id, {
        description: evil,
        needs: [
          { modId: '5', gameId: '1704', modName: 'Pines', notes: null },
          { modId: '0', gameId: '0', modName: 'SKSE', notes: null },
        ],
      }),
  })
  await browse(own)
  expect(document.querySelectorAll('.at-page img')).toHaveLength(1)
  expect(document.querySelector('.at-page script')).toBeNull()
  expect(text('.at-page .body')).toContain('<img src=x onerror=alert(1)>')
  expect(text('.at-page .body')).toContain('SKSEOn another site')
  await press('Open Pines')
  await wait(250)
  expect(text('.at-page h2')).toBe('Mod 5')
})

test('Install downloads with Premium and opens the import, and the mod is then in the library', async () => {
  const own = nexus()
  await browse(own, { dispatch: named('Pines-1-2-0-1600000000.zip') })
  await press('Install')
  expect(text('.at-page .now')).toBe('Mod 1, waiting')
  await own.set('1-10', { state: 'running' })
  await own.report('1-10', 1024, 2048)
  expect(text('.at-page .now')).toBe('Mod 1, 1 KB of 2 KB')
  expect(query('.at-page [role=progressbar]').getAttribute('aria-valuenow')).toBe('50')
  await press('Files')
  expect(button('Cancel Pines')).toBeDefined()
  await own.finish('1-10')
  expect(text('dialog h2')).toBe('Import mod')
  expect(field('Name').value).toBe('Mod 1')
  expect(field('Version').value).toBe('2.0')
  await press('Import')
  await wait(100)
  expect((await workspace()).variants).toHaveLength(1)
  expect(document.querySelector('dialog')).toBeNull()
  expect(text('.at-page .get')).toBe('In library')
  expect(text('.hit .tag')).toBe('In library')
  expect(own.done).toEqual(['tracked', 'download 1 10'])
})

test('an import from Nexus Mods is filled in, and what is known cannot be changed', async () => {
  await mount({ nexus: nexus().api })
  await visit('library')
  const drop = async (filename: string) => {
    await act(async () => app.drop({ Ok: [offerOf(1, filename)] }))
    await wait()
  }
  const all = () => ['Name', 'Version', 'Author', 'Category'].map((name) => field(name).value)
  const locked = () => ['Version', 'Author'].map((name) => field(name).disabled)
  await drop('Pines-1-2-0-1600000000.zip')
  expect(all()).toEqual(['Mod 1', '2.0', 'Sam', 'Armour'])
  expect(locked()).toEqual([true, true])
  await press('Cancel')

  // Nobody knows more about this one, so it can be typed in.
  await drop('Pines.zip')
  expect(all()).toEqual(['Pines', '1.0', '', ''])
  expect(locked()).toEqual([false, false])
  await type(field('Version'), '3.1')
  await type(field('Author'), 'Kim')
  await type(field('Category'), 'Weapons')
  await press('Import')
  await wait(100)
  const [mod] = (await workspace()).variants
  expect([mod.version, mod.author, mod.category]).toEqual(['3.1', 'Kim', 'Weapons'])
})

test('a file from the website is found on its page, whatever kind of name it has', async () => {
  const asked: number[] = []
  // Newer files have no name there, so the desktop makes one of the older kind.
  const files = [
    file(20, { name: 'Patch', version: '6.12', filename: 'Patch-12604-6-12-1796564400.zip' }),
    file(21, { name: 'SkyUI', version: '6.12', filename: 'SkyUI-12604-6-12-1796564735.zip' }),
  ]
  const own = nexus({
    details: async (id) => {
      asked.push(id)
      return details(id, { mod: mod(id, { name: 'SkyUI' }), files })
    },
  })
  await mount({ nexus: own.api })
  await visit('library')
  for (const [n, filename] of [
    'SkyUI 12604 6.12 2026-12-06T13-45Z Ae46WdHwC.zip',
    'SkyUI 12604 6.12 2026-12-06T13-45Z Ae46WdHwC (1).zip',
    'SkyUI-12604-6-12-1796564735.zip',
  ].entries()) {
    await act(async () => app.drop({ Ok: [offerOf(n + 1, filename)] }))
    await wait()
    const all = ['Name', 'Version', 'Author', 'Category'].map((name) => field(name).value)
    expect(all).toEqual(['SkyUI', '6.12', 'Sam', 'Armour'])
    expect(field('Version').disabled).toBe(true)
    if (n) await press('Cancel')
    else await press('Import')
    await wait(100)
  }
  // It remembers the page.
  expect(asked).toEqual([12604])
  const { variants } = await workspace()
  expect(variants.map((v) => v.archive!.nexus)).toEqual([{ modId: 12604, fileId: 21 }])

  // Two files from the same minute could be either one, so only the page is certain.
  files[0] = file(20, { ...files[0], filename: 'Patch-12604-6-12-1796564701.zip' })
  await act(async () =>
    app.drop({ Ok: [offerOf(4, 'Other 12604 7.0 2026-12-06T13-45Z Ae46WdHwC.zip')] }),
  )
  await wait()
  expect(field('Version').value).toBe('7.0')
  expect(field('Author').value).toBe('Sam')
})

test('an import works without a connection, and keeps a category from before the list', async () => {
  const about = { name: 'Pines', version: '1.0', author: 'Kim', category: 'My trees' }
  await library.importZip(1, about, null)
  const lost = async () => Promise.reject({ code: 'OFFLINE', message: 'No connection.' })
  await mount({ nexus: nexus({ details: lost }).api })
  await visit('library')
  await act(async () => app.drop({ Ok: [offerOf(2, 'Pines-1-2-0-1600000000.zip')] }))
  await wait()
  expect(field('Category').value).toBe('My trees')
  expect(field('Author').value).toBe('Kim')
  await press('Import')
  await wait(100)
  const { variants } = await workspace()
  expect(variants.map((v) => v.category)).toEqual(['My trees', 'My trees'])
})

test('a download can be cancelled, and tried again after it failed', async () => {
  const own = nexus()
  await browse(own)
  await press('Install')
  await press('Cancel')
  expect(document.querySelector('.now')).toBeNull()
  await press('Install')
  const error = { code: 'OFFLINE', message: 'The download stopped.' }
  await own.set('1-10', { state: 'failed', error })
  expect(text('.now')).toContain('The download stopped.')
  await wait(60)
  // It is in front already.
  expect(document.querySelector('.at-note')).toBeNull()
  await press('Try again')
  expect(text('.now')).toBe('Mod 1, waiting')
  expect(own.done.slice(1)).toEqual([
    'download 1 10',
    'remove 1-10',
    'download 1 10',
    'resume 1-10',
  ])

  // A refusal of the desktop shows up in the same place.
  const refuses = nexus()
  const { act: works } = refuses.api
  refuses.api.act = async (action) => {
    if (action.type !== 'download') return works(action)
    throw { code: 'STILL_STOPPING', message: 'Not yet.' }
  }
  await browse(refuses)
  await press('Install')
  expect(text('.now')).toBe('Not yet.')
})

test('without Premium, Install leads to the page with the files', async () => {
  for (const account of [null, { name: 'Sam', premium: false }]) {
    const own = nexus({ account: async () => account })
    await browse(own)
    await press('Install')
    expect(own.done.at(-1)).toBe('open 1 10')
    expect(text('.now')).toContain('Download the file on the page that opened')
    expect(button('Open links in Atrium')).toBeUndefined()
    await press('Import')
    expect(text('dialog h2')).toBe('Import mod')
  }
})

test('on Windows, a free account can let the website start downloads in Atrium', async () => {
  const own = nexus({ account: async () => ({ name: 'Sam', premium: false }) })
  own.known.links = false
  await browse(own)
  await press('Install')
  expect(own.done.at(-1)).toBe('open 1 10')
  await press('Open links in Atrium')
  expect(own.done.at(-1)).toBe('handleLinks true')
  expect(text('.now')).toContain('The file then arrives here')
  await press('Install')
  expect(own.done.at(-1)).toBe('openPage 1 10')
  await visit('settings')
  expect(query('[aria-label="Nexus links"] [aria-checked=true]').textContent).toBe('Atrium')
  await act(async () => query('[aria-label="Nexus links"] [value=off]').click())
  expect(own.done.at(-1)).toBe('handleLinks false')
})

test('a file that cannot be imported says so before the download', async () => {
  const filename = 'Pines-1-2-0-1600000000.pdf'
  const own = nexus({ details: async (id) => details(id, { files: [file(10, { filename })] }) })
  await browse(own)
  expect(button('Install')!.disabled).toBe(true)
  expect(text('.now')).toBe('Atrium cannot import pdf files.')
})

test('a file of a kind that Nexus Mods does not list can be installed', async () => {
  const filename = 'Pines-1-2-0-1600000000'
  const own = nexus({ details: async (id) => details(id, { files: [file(10, { filename })] }) })
  const real = 'Pines 1 2.0 2020-09-13T12-26Z Ae46WdHwC.zip'
  await browse(own, { dispatch: named(real) })
  await press('Install')
  await own.finish('1-10', { filename: real })
  expect(field('Version').value).toBe('2.0')
  await press('Import')
  await wait(100)
  expect(text('.at-page .get')).toBe('In library')

  // The download can turn out to be something else.
  const message = 'Choose ZIP, 7z, RAR or self-extracting EXE archives.'
  await act(async () => app.drop({ Err: { message } }))
  await wait()
  expect(document.body.textContent).toContain(message)
})

test('an older version in the library is marked, and saved links are still there', async () => {
  const opened: string[] = []
  await library.importZip(1, { name: 'Pines', version: '1.0', author: '', category: '' }, null)
  await dispatch({ type: 'bookmark', title: 'Oak page', url: 'https://example.com/oak' })
  const own = nexus()
  await browse(own, {
    dispatch: named('Pines-1-1-0-1500000000.zip'),
    library: { ...library, open: async (id) => void opened.push(id) },
  })
  expect(text('.hit .tag')).toBe('Update')
  expect(text('.at-page .get')).toBe('Update')
  await press('Saved links')
  await press('Oak page')
  expect(opened).toHaveLength(1)
  await press('Remove Oak page')
  expect((await workspace()).bookmarks).toEqual([])
  expect(button('Saved links')).toBeUndefined()
})

test('Versions in Mods changes this profile only, and a new one takes the same place', async () => {
  const from = (fileId: number) => ({ modId: 1, fileId })
  const old = await add('Oak', 1, '1.0', from(8))
  const newer = await add('Oak', 2, '1.1', from(9))
  const snow = await add('Snow', 3)
  const rows = [{ ...old, enabled: false }, snow]
  const rules = [{ before: snow.variantId, after: old.variantId }]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  const { variants } = await workspace()
  const mods = rules.map((r) => ({
    before: variants.find((v) => v.id === r.before)!.modId,
    after: variants.find((v) => v.id === r.after)!.modId,
  }))
  const policy = { rules: mods, overrides: {} }
  await dispatch({ type: 'save', target: { id: 'default', revision: 2 }, rows, policy })
  await dispatch({ type: 'create', name: 'Other', source: { id: 'default', revision: 3 } })
  await dispatch({ type: 'select', id: 'default' })
  const files = [
    file(10, { name: 'Oak' }),
    file(9, { version: '1.1', category: 'OLD_VERSION' }),
    file(8, { version: '1.0', category: 'OLD_VERSION' }),
    file(7, { version: '0.9', category: 'OLD_VERSION' }),
    file(6, { version: '9.0', groupId: 2, name: 'Oak patch' }),
  ]
  const own = nexus({ details: async (id) => details(id, { files }) })
  own.known.zip = 4
  await mount({ nexus: own.api })
  await visit('mods')
  await rightClick(query('main .at-mod[data-mod]'))
  await press('Versions')
  await wait(250)
  const listed = () =>
    [...document.querySelectorAll('.at-versions .v .t-strong')].map((el) => el.textContent)
  // The patch is another mod, whatever its number.
  expect(listed()).toEqual(['1.1', '1.0', '2.0'])
  await press('1 older')
  expect(listed()).toEqual(['1.1', '1.0', '2.0', '0.9'])
  expect(button('Delete version 1.1')).toBeUndefined()
  await press('Use version 1.1')
  await saved()
  const now = async (id = 'default') => await profile(id)
  expect((await now()).rows).toEqual([{ ...newer, enabled: false }, snow])
  expect((await now()).policy).toEqual(policy)

  await press('Install version 2.0')
  await own.finish('1-10', { filename: 'Oak-1-2-0-1600000000.zip' })
  expect(field('Name').value).toBe('Oak')
  expect(field('Version').value).toBe('2.0')
  expect(field('Add to').value).toBe('default')
  await press('Import')
  await saved()
  // It stays on this page, in the dialog that asked for it.
  expect(text('.at-versions h2')).toBe('Oak')
  expect(listed().slice(0, 3)).toEqual(['2.0', '1.1', '1.0'])
  expect(text('.at-versions')).toContain('Nothing newer')
  const latest = (await workspace()).variants.find((v) => v.version === '2.0')!
  expect(latest.archive!.nexus).toEqual(from(10))
  expect((await now()).rows).toEqual([{ variantId: latest.id, enabled: false }, snow])
  expect((await now()).policy).toEqual(policy)
  expect((await now('Other')).rows).toEqual(rows)
  await press('Done')
})

test('a new version from Library is not for a profile without the mod', async () => {
  await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })
  const files = [file(10), file(8, { version: '1.0', category: 'OLD_VERSION' })]
  const own = nexus({ details: async (id) => details(id, { files }) })
  own.known.zip = 4
  await mount({ nexus: own.api })
  await visit('library')
  await act(async () => query('main .at-mod[data-id]').click())
  await wait(250)
  await press('Install version 2.0')
  await own.finish('1-10')
  expect(field('Name').value).toBe('Oak')
  expect(field('Add to').value).toBe('')
  await press('Import')
  await saved()
  expect((await profile()).rows).toEqual([])
  expect(text('.at-libinfo')).toContain('Nothing newer')
  // Now that there are two, either can be used or deleted.
  await press('Use version 1.0')
  await saved()
  expect((await profile()).rows).toHaveLength(1)
  expect(button('Delete version 1.0')!.disabled).toBe(true)
  await press('Delete version 2.0')
  await press('Delete')
  expect((await workspace()).variants.map((v) => v.version)).toEqual(['1.0'])
})

test('Library shows the picture of a mod once it is there, and Settings hide adult content', async () => {
  await add('Oak', 1, '1.0', { modId: 1, fileId: 10 })
  const own = nexus({
    details: async (id) => details(id, { mod: mod(id, { adultContent: true }) }),
  })
  await browse(own)
  expect(own.asked.at(-1)!.adult).toBeNull()
  expect(text('.at-page h2')).toBe('Mod 1')
  await visit('library')
  await act(async () => query('main .at-mod[data-id]').click())
  await wait(250)
  const picture = () => document.querySelector('.at-libinfo .pic')
  expect(picture()!.className).toBe('pic')
  await act(async () => query('.at-libinfo img').dispatchEvent(new Event('load')))
  expect(picture()!.className).toBe('pic on')

  await visit('settings')
  await act(async () => query('[aria-label="Adult mods"] [value=hide]').click())
  await visit('library')
  await act(async () => query('main .at-mod[data-id]').click())
  await wait(250)
  expect(picture()).toBeNull()
  await visit('browse')
  await settle()
  expect(own.asked.at(-1)!.adult).toBe(false)
  await press('Filters')
  expect(text('.at-filters')).not.toContain('Adult content')
  // A link to such a mod says why it does not open.
  expect(text('.at-page')).toContain('you have chosen to hide that')
  await press('Open Settings')
  await mount({ nexus: own.api })
  await visit('settings')
  const chosen = query('[aria-label="Adult mods"] [aria-checked=true]')
  expect(chosen.textContent).toBe('Hide')
})
