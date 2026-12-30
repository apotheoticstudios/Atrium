import { act } from 'react'
import { expect, test } from 'vitest'
import type { Load } from '../nexus'
import { hostOf, linkOf, type Site, type SiteAction, type SitesApi } from '../sites'
import type { LibraryApi, Wizard } from '../types'
import {
  app,
  bridge,
  button,
  installed,
  key,
  labelled,
  library,
  load as workspace,
  mount,
  offerOf,
  press,
  query,
  rightClick,
  text,
  type,
  visit,
  wait,
} from './app'
import { details, load, nexus, NOW } from './site'

const PAGE = 'https://files.mods.example/file/7'
const texts = (css: string) => [...document.querySelectorAll(css)].map((el) => el.textContent)
const past = () =>
  [...document.querySelectorAll('.at-dlist .at-mod')].map((row) =>
    [...row.querySelectorAll('.name, .st, .acts')].map((el) => el.textContent).join(' | '),
  )
const fromSite = (n: number, more: Partial<Load> = {}) =>
  load(0, {
    id: 'site-' + n,
    ...{ modId: 0, name: '', version: '', author: '', at: NOW, site: { page: PAGE } },
    filename: `Pines v${n}.0.zip`,
    ...more,
  })
/** What the windows of sites were asked for. */
function windows(used = false) {
  const asked: SiteAction[] = []
  const api: SitesApi = async (action) => {
    asked.push(action)
    if (action.type === 'signOut') used = false
    return { used }
  }
  const opened = () => asked.filter((action) => action.type === 'open')
  return { api, asked, opened }
}
async function start(own: ReturnType<typeof nexus>, more: Partial<LibraryApi> = {}, used = false) {
  const sites = windows(used)
  await mount({ nexus: own.api, library: { ...library, ...more }, sites: sites.api })
  return sites
}
/** The file of a site arrived, and the desktop offers it. */
async function arrive(own: ReturnType<typeof nexus>, n: number) {
  await own.set('site-' + n, { state: 'finished', outside: false, done: 2048, total: 2048 })
  await act(async () => app.drop({ Ok: [{ ...offerOf(n), site: 'site-' + n }] }))
}

test('the address of a site is only its host', () => {
  for (const [typed, host] of [
    ['example.com', 'example.com'],
    [' https://www.Mods.example/files/?a=1#b ', 'mods.example'],
    ['http://files.mods.example', 'files.mods.example'],
    ['www.example', 'www.example'],
    ['müll.example', 'xn--mll-hoa.example'],
  ])
    expect(hostOf(typed), typed).toBe(host)
  for (const wrong of [
    ...['', 'mods', 'two words.example', '127.0.0.1', '[::1]', 'localhost', 'mods.example:8080'],
    ...['file:///etc/hosts', 'javascript:alert(1)', 'ftp://mods.example', 'nxm://a.example/1'],
    ...['me:key@mods.example', '.example', 'mods..example', 'my_mods.example'],
    ...['nas.local', 'a.localhost', 'nas.home.arpa'],
  ])
    expect(hostOf(wrong), wrong).toBeUndefined()
})

test('what a mod requires from another site opens there, if its address is safe', async () => {
  const need = (modName: string, url?: string) => ({
    ...{ modId: '0', gameId: '0', modName, notes: null, url, optional: false },
  })
  const own = nexus({
    details: async (id) =>
      details(id, {
        needs: [
          need('Oak', 'http://www.files.example.org/oak?id=7#get'),
          need('Ash', 'https://me:key@example.org/ash'),
          need('Fir', 'javascript:alert(1)'),
          need('Elm', 'https://192.168.0.1/elm'),
          need('Yew'),
          {
            ...need('Old Pines', 'https://nexusmods.com/skyrim/mods/8'),
            modId: '8',
            gameId: '110',
          },
        ],
      }),
  })
  const sites = await start(own)
  await visit('browse')
  await wait(420)
  expect(texts('.at-page .need').slice(0, 6)).toEqual([
    'Oakfiles.example.orgOpen site',
    ...['Ash', 'Fir', 'Elm', 'Yew'].map((name) => name + 'On another site'),
    'Old Pinesnexusmods.comOpen site',
  ])
  await press('Open site of Oak')
  await press('Open site of Old Pines')
  expect(sites.opened()).toEqual([
    {
      type: 'open',
      host: 'files.example.org',
      page: 'https://www.files.example.org/oak?id=7#get',
    },
    { type: 'open', host: 'nexusmods.com', page: 'https://nexusmods.com/skyrim/mods/8' },
  ])
  // It is not one of the sites that the user added.
  expect(localStorage.getItem('atrium.sites') ?? '[]').toBe('[]')
  expect(linkOf('mods.example/a')).toEqual({ host: 'mods.example', page: 'https://mods.example/a' })
})

test('a download of a site shows how fast it is, and has no pause', async () => {
  const own = nexus()
  own.all.downloads = [fromSite(1, { state: 'running', outside: true, done: 0, at: null })]
  own.known.speed = {
    seconds: [2048],
    running: [{ id: 'site-1', done: 1024 * 1024, total: null, speed: 2048 }],
  }
  await start(own)
  await visit('downloads')
  expect(texts('.at-active li')).toEqual(['Pines1 MB2 KB/s'])
  expect(texts('.at-now .fig > *')).toEqual(['2 KB/s', '', ''])
  expect(document.querySelector('[aria-label="Pause Pines"]')).toBeNull()
  expect(query<HTMLButtonElement>('.at-tools .pause').disabled).toBe(true)
  await press('Cancel Pines')
  expect(own.done).toContain('remove site-1')
})

test('a file of a site goes into the open profile and keeps its page', async () => {
  const own = nexus()
  own.all.downloads = [fromSite(1, { state: 'running', outside: true })]
  // The desktop adds the page itself.
  const importZip: LibraryApi['importZip'] = async (fixture, details) =>
    bridge({ fixture, details, page: PAGE })
  const sites = await start(own, { importZip })
  await arrive(own, 1)
  await installed()
  const { profiles, variants } = await workspace()
  expect(variants.map(({ name, version }) => [name, version])).toEqual([['Pines', '1.0']])
  expect(profiles[0].rows).toEqual([{ variantId: variants[0].id, enabled: true }])
  expect(sites.asked).toEqual([])

  await own.set('site-1', { state: 'imported' })
  await visit('library')
  await act(async () => query('.at-mod').click())
  await press('Open page')
  expect(sites.opened()).toEqual([{ type: 'open', host: 'files.mods.example', page: PAGE }])
  await rightClick(query('.at-mod'))
  expect(texts('.at-menu button')[0]).toBe('Open page')
  await visit('downloads')
  expect(past()).toEqual(['Pines | In library | Reinstall'])
})

test('a file that cannot be installed stays, with the reason and two ways on', async () => {
  const own = nexus()
  own.all.downloads = [fromSite(1, { state: 'running', outside: true })]
  const why = { code: 'NO_SKYRIM_FILES', message: 'No Skyrim files were found in this download.' }
  let failed = why
  const refuse = async () => {
    // The desktop notes the reason beside the file.
    await own.set('site-1', { error: failed })
    throw failed
  }
  const sites = await start(own, { installer: refuse })
  await arrive(own, 1)
  await wait(100)
  expect(text('.at-note[role=alert]')).toContain('Can’t install Pines' + why.message)
  expect(sites.asked).toContainEqual({ type: 'front' })
  await press('Close Pines')
  await visit('downloads')
  expect(past()).toEqual(['Pines | Failed | Try again'])
  expect(query('.at-dlist .st').dataset.hint).toBe(why.message)
  await press('Try again Pines')
  expect(own.done).toContain('offer site-1')
  expect(sites.opened()).toEqual([])

  // Only its page can help with a damaged one.
  failed = { code: 'DAMAGED', message: 'The download is damaged. Try again.' }
  await arrive(own, 1)
  await wait(100)
  expect(text('.at-note[role=alert]')).toContain(failed.message)
  await act(async () => query('.at-note[role=alert] .primary').click())
  expect(sites.opened()).toEqual([{ type: 'open', host: 'files.mods.example', page: PAGE }])
  expect(document.querySelector('.at-note[role=alert]')).toBeNull()
  await press('Try again Pines')
  expect(sites.opened()).toHaveLength(2)
  await press('Delete file: Pines')
  await press('Delete')
  expect(own.done).toContain('remove site-1')
  expect(past()).toEqual([])
})

test('a refused or lost download says why in Atrium', async () => {
  const own = nexus()
  own.all.downloads = [fromSite(1, { state: 'running', outside: true })]
  const sites = await start(own)
  await visit('downloads')
  own.all.problem = { code: 'NO_MOD', message: 'This file isn’t a mod Atrium can install.' }
  await own.tell()
  expect(text('.at-note')).toContain(own.all.problem.message)
  expect(sites.asked).toEqual([{ type: 'front' }])
  own.all.problem = null
  const error = { code: 'STOPPED', message: 'The download stopped. Try again.' }
  await own.set('site-1', { state: 'failed', outside: false, error })
  await wait(100)
  expect(text('.at-note')).toContain('Can’t download Pines' + error.message)
  // Nothing is there to install, so its page has to start it.
  await press('Try again Pines')
  expect(sites.opened()).toEqual([{ type: 'open', host: 'files.mods.example', page: PAGE }])
})

test('an installer of a file from a site brings Atrium to the front', async () => {
  const own = nexus()
  own.all.downloads = [fromSite(1, { state: 'running', outside: true })]
  const wizard: Wizard = {
    ...{ name: 'Pines', image: null, unmet: null, ready: true, files: 1, bytes: 1, missing: [] },
    pages: [{ step: 0, name: 'Size', groups: [] }],
  }
  const sites = await start(own, { installer: async () => wizard })
  await arrive(own, 1)
  await wait(100)
  expect(sites.asked).toEqual([{ type: 'front' }])
})

const row = (label: string) =>
  [...document.querySelectorAll<HTMLElement>('.at-set .row')].find(
    (el) => el.querySelector('.k')?.textContent === label,
  )!
const kept = (): Site[] => JSON.parse(localStorage.getItem('atrium.sites') ?? '[]')
const enter = (el: HTMLElement) =>
  act(
    async () =>
      void el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })),
  )

test('Settings adds, renames and removes sites, and suggests none', async () => {
  const sites = await start(nexus())
  await visit('settings', 'Downloads')
  // The last line says no more than its name.
  expect(row('Browse platforms')).toBe([...document.querySelectorAll('.at-set .row')].at(-1))
  expect(row('Browse platforms').textContent).toBe('Browse platformsAdd')
  await press('Add a site')
  const field = () => labelled<HTMLInputElement>('Web address')
  expect(document.activeElement).toBe(field())
  expect(field().placeholder).toBe('')
  await type(field(), 'mods')
  await press('Save')
  expect(text('.at-set .msg')).toBe('This isn’t a web address.')
  await type(field(), 'www.example.com')
  expect(document.querySelector('.at-set .msg')).toBeNull()
  await press('Save')
  expect(kept()).toEqual([{ host: 'example.com', name: 'example.com' }])
  expect(document.querySelector('[aria-label="Web address"]')).toBeNull()
  await press('Add a site')
  await type(field(), 'https://example.com/files/')
  await press('Save')
  expect(text('.at-set .msg')).toBe('You already added this site.')
  await type(field(), 'example.org')
  await press('Save')

  await press('Rename example.org')
  const name = () => labelled<HTMLInputElement>('Name of example.org')
  expect(name().value).toBe('example.org')
  await type(name(), ' ')
  await press('Save')
  expect(text('.at-set .msg')).toBe('Type a name.')
  await type(name(), 'Mine')
  await key(name(), 'Escape')
  expect(kept().map((site) => site.name)).toEqual(['example.com', 'example.org'])
  await press('Rename example.org')
  await type(name(), ' Mine ')
  await press('Save')
  expect(kept().map((site) => site.name)).toEqual(['example.com', 'Mine'])
  expect(texts('.at-set .site .w')).toEqual(['example.com', 'Mineexample.org'])
  await press('Remove example.com')
  expect(kept()).toEqual([{ host: 'example.org', name: 'Mine' }])
  await press('Sign out of all sites')
  expect(sites.asked.at(-1)).toEqual({ type: 'signOut' })
  // Without a site and a sign-in, there is nothing left to sign out of.
  await press('Remove Mine')
  expect(row('Browse platforms').textContent).toBe('Browse platformsAdd')
  expect(sites.opened()).toEqual([])
})

test('a sign-in that is left can go without any site', async () => {
  await start(nexus(), {}, true)
  await visit('settings', 'Downloads')
  await press('Sign out of all sites')
  expect(text('.at-set .msg')).toBe('You are signed out of all sites.')
  expect(button('Sign out of all sites')).toBeUndefined()
})

test('Downloads opens the sites once there is one, and Browse stays on Nexus Mods', async () => {
  await start(nexus())
  await visit('downloads')
  expect(button('Open site')).toBeUndefined()
  localStorage.setItem(
    'atrium.sites',
    JSON.stringify([{ host: 'example.org', name: 'Mine' }] satisfies Site[]),
  )
  const sites = await start(nexus())
  await visit('browse')
  expect(texts('.at-nxbar [aria-haspopup]')).toEqual([])
  await visit('downloads')
  await press('Open site')
  expect(texts('.at-menu button')).toEqual(['Mine'])
  await act(async () => query('.at-menu button').click())
  expect(sites.opened()).toEqual([{ type: 'open', host: 'example.org' }])
  expect(document.querySelector('.at-menu')).toBeNull()
})

/** Nexus Mods with a free account, and one failed download for each of these files. */
function free(...files: number[]) {
  const own = nexus({ account: async () => ({ name: 'Sam', premium: false }) })
  const error = { code: 'LINK_EXPIRED', message: 'The link is too old.' }
  own.all.downloads = files.map((n) =>
    load(n, { name: 'Mod ' + n, state: 'failed', error, at: NOW - n }),
  )
  return own
}
const pages = ({ asked }: ReturnType<typeof windows>) =>
  asked.flatMap((action): (number | string)[] =>
    action.type === 'file' ? [action.fileId] : action.type === 'done' ? ['done'] : [],
  )

test('a free account downloads in a window, which stays until the last file is there', async () => {
  const own = free(1, 2)
  const sites = await start(own)
  await visit('downloads')
  await press('Try again Mod 2')
  await press('Try again Mod 1')
  expect(pages(sites)).toEqual([2, 1])
  expect(text('.at-corner')).toContain('1 of 2: Mod 1')
  expect(text('.at-corner')).toContain('in the window that opened')
  // The browser part of the window downloads this one, so it has to stay.
  await own.set('1-1', { state: 'running', outside: true, error: null })
  await wait()
  expect(pages(sites)).toEqual([2, 1])
  await own.set('1-1', { state: 'finished', outside: false })
  await wait()
  expect(pages(sites)).toEqual([2, 1, 2])
  // Atrium downloads this one itself, after a link.
  await own.set('1-2', { state: 'running', error: null })
  await wait()
  expect(pages(sites)).toEqual([2, 1, 2, 'done'])
  expect(button('Use my browser')).toBeUndefined()
  // The normal browser had no part in it.
  expect(own.done.filter((what) => what.startsWith('open'))).toEqual([])
})

test('a file that nobody asked for does not lead on, and the window can be opened again', async () => {
  const own = free(1)
  const sites = await start(own)
  await visit('downloads')
  await press('Try again Mod 1')
  own.all.downloads = [...own.all.downloads, load(9, { name: 'Other', state: 'running' })]
  await own.tell()
  await wait()
  // Somebody closed the window in the middle.
  const error = { code: 'STOPPED', message: 'The download stopped. Try again.' }
  await own.set('1-1', { state: 'failed', error })
  await wait()
  expect(pages(sites)).toEqual([1])
  expect(text('.at-corner')).toContain('Mod 1')
  await press('Open page')
  expect(pages(sites)).toEqual([1, 1])
  await press('Stop')
  expect(pages(sites)).toEqual([1, 1, 'done'])
})

test('a free account can use its own browser instead', async () => {
  const own = free(1, 2)
  own.known.links = true
  const sites = await start(own)
  await visit('downloads')
  await press('Try again Mod 2')
  await press('Try again Mod 1')
  await press('Use my browser')
  expect(pages(sites)).toEqual([2, 1, 'done'])
  expect(own.done).toContain('openPage 1 1')
  expect(button('Use my browser')).toBeUndefined()
  // It stays that way for the pages that are left.
  await own.set('1-1', { state: 'running', error: null })
  await wait()
  expect(own.done).toContain('openPage 1 2')
  expect(pages(sites)).toEqual([2, 1, 'done'])
})

test('Premium never needs the window', async () => {
  const own = nexus()
  own.all.downloads = [load(1, { name: 'Lake', state: 'cancelled', at: NOW })]
  const sites = await start(own)
  await visit('downloads')
  await press('Download Lake')
  expect(own.done).toContain('download 1 1')
  expect(pages(sites)).toEqual([])
})

test('a file that somebody drops is not the one of a site with the same name', async () => {
  const own = nexus()
  const [offer] = [offerOf(1)]
  own.all.downloads = [
    fromSite(1, {
      ...{ state: 'finished', filename: offer.filename },
      error: { code: 'NO_SKYRIM_FILES', message: 'No.' },
    }),
  ]
  const sources: unknown[] = []
  const importZip: LibraryApi['importZip'] = async (fixture, details, _, source) => {
    sources.push(source)
    return bridge({ fixture, details })
  }
  await start(own, { importZip })
  await act(async () => app.drop({ Ok: [offer] }))
  await installed()
  expect(sources).toEqual([undefined])
})
