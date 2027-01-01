import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, test, vi } from 'vitest'
import type {
  CollectionsApi,
  NexusSet,
  RunAction,
  RunState,
  SetDetails,
  SetQuery,
} from '../collections'
import { Share } from '../features/CollectionDialogs'
import type { Load, Loads } from '../nexus'
import type { SiteAction } from '../sites'
import {
  add,
  app,
  bridge,
  button,
  deployment,
  desk,
  dispatch,
  field,
  installed,
  key,
  labelled,
  link,
  load as workspace,
  mount,
  offerOf,
  press,
  profile,
  query,
  rightClick,
  saved,
  text,
  twoMods,
  type,
  until,
  visit,
  wait,
} from './app'
import { load, nexus } from './site'

type Json = Record<string, unknown> & { name: string }
const mod = (name: string, more: object = {}): Json => ({
  ...{ name, version: '1.0', author: 'Bo', domainName: 'skyrimspecialedition' },
  // The bridge puts the files of these into the collection.
  source: { type: 'bundle', fileExpression: name },
  ...more,
})
/** A mod that has to be downloaded. The bridge installs it from the ZIP with the number of its file. */
const online = (name: string, file: number, more: object = {}) =>
  mod(name, { source: { type: 'nexus', modId: file, fileId: file }, ...more })
const collection = (name: string, mods: Json[]) => ({
  info: {
    ...{ name, author: 'Halden', description: 'Dark nights.' },
    domainName: 'skyrimspecialedition',
  },
  mods,
})
const put = (own: object, page: [string, number] | null = null): Promise<{ id: string }> =>
  bridge({ collection: own, page })

const set = (slug: string, more: Partial<NexusSet> = {}): NexusSet => ({
  ...{ slug, name: 'Nights', summary: 'Dark.', author: 'Halden', category: 'Themed' },
  ...{ downloads: 61_000, endorsements: 5, rating: 75, ratings: 9 },
  ...{ updatedAt: '2026-12-02T10:00:00Z', createdAt: '2026-12-01T10:00:00Z' },
  ...{ thumbnail: 'https://media.nexusmods.com/a.webp', picture: null, adult: false },
  ...{ revision: 1, mods: 3, bytes: 3_000_000_000, versions: ['1.6.1170.0'] },
  ...more,
})
const idOf = ({ modId, fileId, slug, revision }: Record<string, unknown>) =>
  slug ? `collection-${slug}-${revision}` : `${modId}-${fileId}`

/**
 * The desktop with Nexus Mods. The bridge decides what an installation does next, and keeps what
 * the library knows of it. A new one of these is a restart.
 */
function desktop(more: Parameters<typeof nexus>[0] = {}, premium: boolean | null = true) {
  const account = async () => (premium === null ? null : { name: 'Sam', premium })
  const own = nexus({ account, ...more })
  const { all } = own
  let runs: unknown = []
  const loads = new Set<(loads: Loads) => void>()
  const hears = new Set<(runs: RunState[]) => void>()
  const arrives = new Set<(id: string) => void>()
  /** What Nexus Mods has, by slug and revision. */
  const site = new Map<string, { own: ReturnType<typeof collection>; details: SetDetails }>()
  const asked: SetQuery[] = []
  const opened: unknown[] = []
  const tell = () => loads.forEach((cb) => cb({ ...all, downloads: [...all.downloads] }))
  const change = (id: string, next: Partial<Load>) => {
    all.downloads = all.downloads.map((l) => (l.id === id ? { ...l, ...next } : l))
    tell()
  }
  async function go(action: RunAction | null = null, finish: number | null = null) {
    const now = all.downloads.flatMap(({ state, error, modId, fileId, collection }) => {
      const type = { waiting: 'going', running: 'going', finished: 'here', imported: '' }[
        state as string
      ]
      if (type === '') return []
      const wanted = collection
        ? { type: 'collection', ...collection }
        : { type: 'file', modId, fileId }
      return { wanted, state: { type: type ?? state, ...error } }
    })
    const drive = { runs, action, finish, loads: now, premium }
    const out = await bridge({ drive })
    runs = out.runs
    const state: RunState[] = out.state
    for (const job of out.jobs) {
      const id = idOf(job.file)
      if (job.type === 'hold') change(id, { state: 'paused' })
      else if (job.type === 'drop') all.downloads = all.downloads.filter((l) => l.id !== id)
      else {
        own.done.push('fetch ' + id)
        const { slug, revision, modId = 0, fileId = 0 } = job.file
        const fresh = load(fileId, { id, modId, name: '', filename: '' })
        if (slug) fresh.collection = { slug, revision }
        all.downloads = [...all.downloads.filter((l) => l.id !== id), fresh]
      }
    }
    if (state.some(({ mode }) => mode !== 'paused'))
      all.downloads = all.downloads.map((l) =>
        l.state === 'finished' ? { ...l, state: 'imported' } : l,
      )
    tell()
    hears.forEach((cb) => cb(state))
    return out
  }
  const run = async (task: () => unknown) => {
    await act(async () => void (await task()))
    await wait(60)
  }
  const page = (slug: string, revision: number | null) => {
    const revisions = [...site.keys()].filter((key) => key.startsWith(slug + ' '))
    return site.get(revision ? `${slug} ${revision}` : revisions.at(-1)!)
  }
  const api: CollectionsApi = {
    search: async (query) => {
      asked.push(query)
      return { total: 1, sets: [set('nights')] }
    },
    facets: async () => ({
      categories: { Themed: 3, Essentials: 1 },
      versions: { '1.6.1170.0': 2, x: 1 },
    }),
    details: async (slug, revision) => {
      const found = page(slug, revision)
      if (!found) throw { code: 'NEXUS_GONE', message: 'It is gone.' }
      return found.details
    },
    open: async (page) => void opened.push(page),
    run: async (action) => (await go(action)).state,
    runs: async (cb) => {
      hears.add(cb)
      return () => void hears.delete(cb)
    },
    finish: async (id) => (await go(null, id)).workspace,
    add: async () => ({ ...(await put(collection('Nights', [mod('Oak')]))), notes: [] }),
    install: (collected, position, fixture) => bridge({ collected, position, fixture }),
    save: async () => [],
  }
  return {
    ...{ api, asked, opened, own },
    nexus: {
      ...own.api,
      loads: async (cb: (loads: Loads) => void) => {
        loads.add(cb)
        return () => void loads.delete(cb)
      },
      collected: async (cb: (id: string) => void) => {
        arrives.add(cb)
        return () => void arrives.delete(cb)
      },
    },
    /** Puts a revision on Nexus Mods. */
    publish(slug: string, revision: number, own: ReturnType<typeof collection>) {
      const mods = own.mods.map(({ name, version, optional, source }) => {
        const { modId = null, fileId = null } = source as { modId?: number; fileId?: number }
        return { name, version: version as string, optional: !!optional, modId, fileId }
      })
      const details = {
        set: set(slug, { name: own.info.name, revision, mods: mods.length }),
        ...{ description: '## About\n\n**Dark** nights.\\\n*Long* * .*', instructions: '', mods },
      }
      site.set(`${slug} ${revision}`, { own, details })
    },
    /** The file of a collection arrived. */
    arrive: (slug: string, revision: number) =>
      run(async () => {
        const { id } = await put(page(slug, revision)!.own, [slug, revision])
        change(idOf({ slug, revision }), { state: 'imported' })
        arrives.forEach((cb) => cb(id))
        await go()
      }),
    /** Something happened to a download. The browser begins it if there is none. */
    change: (file: number, next: Partial<Load>) =>
      run(async () => {
        const id = `${file}-${file}`
        if (!all.downloads.some((l) => l.id === id))
          all.downloads.push(load(file, { id, modId: file }))
        change(id, next)
        await go()
      }),
  }
}
type Desktop = ReturnType<typeof desktop>
async function open(own: Desktop, more: Partial<Parameters<typeof mount>[0]> = {}) {
  await mount({ collections: own.api, nexus: own.nexus, ...more })
  await visit('collections')
  await wait(60)
}
async function browse(own: Desktop, more: Parameters<typeof mount>[0] = {}) {
  await mount({ collections: own.api, nexus: own.nexus, ...more })
  await visit('browse')
  await press('Collections')
  await wait(200)
}
const fetched = ({ own }: Desktop) =>
  own.done.filter((what) => what.startsWith('fetch')).map((what) => what.slice(6))
/** Every card: its name, state and button. */
const cards = () =>
  [...document.querySelectorAll('.card')].map((el) =>
    ['.name', '.st', '.at-use'].map((css) => el.querySelector(css)!.textContent).join(' | '),
  )
const lines = (css: string) =>
  [...document.querySelectorAll(css)].map((el) =>
    [...el.children]
      .map((part) => part.textContent)
      .join(' ')
      .trim(),
  )
/** Every mod of the open collection: its name, what the profile has of it, and its button. */
const mods = () =>
  [...document.querySelectorAll('[aria-label=Mods] .at-mod')].map((el) =>
    [0, 3, 4]
      .map((at) => [...el.children[at].children].map((part) => part.textContent).join(': '))
      .filter(Boolean)
      .join(' | '),
  )
const row = (name: string) => button(name)!.closest('.at-mod')!
/** Opens the page of a collection. */
const look = (at = 0) =>
  act(async () => document.querySelectorAll<HTMLElement>('.card .pick')[at].click())
const isCards = () => !document.querySelector('.at-colpage') && !query('.at-coll .left').hidden
const inProfile = async (name: string) => {
  const { variants } = await workspace()
  return (await profile(name)).rows.map(
    ({ variantId }) => variants.find((v) => v.id === variantId)!.name,
  )
}

test('Collections are browsed with filters, and say what is in them', async () => {
  const own = desktop()
  own.publish(
    'nights',
    1,
    collection('Nights', [online('Oak', 1), online('Moss', 2, { optional: true })]),
  )
  await browse(own)
  expect(own.asked[0]).toEqual({
    ...{ text: '', sort: 'endorsements', up: false, offset: 0 },
    ...{ categories: [], version: '', adult: null },
  })
  expect(text('.at-hits .hit')).toContain('NightsDark.Halden, 3 mods, 2.8 GB61k575%')
  expect(text('.at-page h2')).toBe('Nights')
  // Markdown is only words here.
  expect(text('.at-page .body')).toContain('About')
  expect(text('.at-page .body')).toContain('Dark nights.')
  expect(text('.at-page .body')).not.toMatch(/[*\\]/)
  expect(text('.at-page .stats')).toContain('1.6.1170')
  await act(async () => query('.at-page [role=tab]:last-child').click())
  expect(mods()).toEqual(['Oak', 'Moss | Optional'])
  await press('Optional 1')
  expect(mods()).toEqual(['Moss | Optional'])

  await press('Filters')
  await act(async () => query('.at-filters input').click())
  const version = query('.at-filters select')
  expect(version.textContent).toBe('All versions1.6.1170')
  await type(version, '1.6.1170.0')
  await act(async () => query('[aria-label="Content options"] input').click())
  await type(labelled('Search collections, or paste a link to one'), 'night')
  await wait(400)
  expect(own.asked.at(-1)).toMatchObject({
    ...{ text: 'night', categories: ['Essentials'], version: '1.6.1170.0', adult: false },
  })
  await press('Remove Essentials')
  await wait(400)
  expect(own.asked.at(-1)!.categories).toEqual([])

  // A link opens the very revision that it names.
  own.publish('days', 2, collection('Days', [online('Oak', 1)]))
  own.publish('days', 3, collection('Days', [online('Oak', 1)]))
  const link = 'https://www.nexusmods.com/games/skyrimspecialedition/collections/days/revisions/2'
  await type(labelled('Search collections, or paste a link to one'), link)
  await wait(200)
  expect(text('.at-page h2')).toBe('Days')
  expect(text('.at-page .stats')).toContain('Revision2')
  await act(async () => query('.at-nxbar button').click())
  expect(
    document.querySelector('[aria-label="Search Nexus Mods, or paste a link to a mod"]'),
  ).toBeTruthy()
})

test('of the two ticks for adult collections only one is on, and none shows both kinds', async () => {
  const own = desktop()
  await browse(own)
  await press('Filters')
  const ticks = () => [
    ...document.querySelectorAll<HTMLInputElement>('[aria-label="Content options"] input'),
  ]
  expect(ticks().map((one) => one.parentElement!.textContent)).toEqual([
    'Hide adult content',
    'Show only adult content',
  ])
  const steps = [
    [0, [true, false], false, 'No adult content'],
    [1, [false, true], true, 'Adult content only'],
    [1, [false, false], null, undefined],
  ] as const
  for (const [at, on, adult, chip] of steps) {
    await act(async () => ticks()[at].click())
    await wait(400)
    expect(ticks().map((one) => one.checked)).toEqual(on)
    expect(own.asked.at(-1)!.adult).toBe(adult)
    for (const text of ['No adult content', 'Adult content only'])
      expect(!!button('Remove ' + text)).toBe(text === chip)
  }
})

test('Browsing says what went wrong, and hides adult content if the person does', async () => {
  const own = desktop()
  let code = 'OFFLINE'
  own.api.search = async (query) => {
    own.asked.push(query)
    if (code) throw { code, message: 'Can’t reach Nexus Mods.' }
    return { total: 0, sets: [] }
  }
  localStorage.setItem('atrium.adult', 'false')
  await browse(own)
  expect(text('main')).toContain('Can’t reach Nexus Mods.')
  code = 'NEXUS'
  await press('Try again')
  await wait(400)
  expect(text('.at-hits [role=alert]')).toContain('Can’t reach Nexus Mods.')
  code = ''
  await press('Try again')
  await wait(400)
  expect(text('.at-hits')).toBe('No collections match these filters.')
  expect(own.asked.every(({ adult }) => adult === false)).toBe(true)
})

test('A collection from Browse installs itself into a new profile', async () => {
  const own = desktop()
  own.publish(
    'nights',
    1,
    collection('Nights', [
      online('Oak', 1),
      online('Moss', 2, { optional: true }),
      online('Fern', 3, { optional: true }),
      mod('Snow', { phase: 1 }),
    ]),
  )
  await browse(own)
  await press('Install')
  await wait(60)
  expect(text('dialog h2')).toBe('Install Nights')
  expect(field('Name').value).toBe('Nights')
  await type(field('Name'), 'default')
  expect(text('dialog [role=alert]')).toBe('Another profile has this name.')
  await type(field('Name'), 'Winter')
  // Optional mods are there for those who want them.
  expect(text('dialog [aria-label="Required mods"]')).toBe('Required 2Oak1.0Snow1.0')
  await act(async () => query('dialog [role=checkbox]').click())
  await press('Install')
  await wait(60)
  expect(document.querySelector('dialog')).toBeNull()
  expect(text('.at-note')).toContain('Installing Nights')
  expect(button('Show progress')).toBeTruthy()
  expect(fetched(own)).toEqual(['collection-nights-1'])

  // It goes on while another page is open.
  await visit('mods')
  await own.arrive('nights', 1)
  expect(fetched(own).slice(1)).toEqual(['1-1', '2-2'])
  await own.change(1, { state: 'finished' })
  await visit('collections')
  await wait(60)
  // Snow comes in a later phase, so it waits for Moss.
  expect(cards()).toEqual(['Nights | Installing, 1 of 3 | Pause'])
  await look()
  expect(mods()).toEqual([
    'Moss | Downloading',
    'Snow | Waiting',
    'Fern | Optional',
    'Oak | Installed',
  ])
  await own.change(2, { state: 'finished' })
  await wait(100)
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
  expect(text('.at-note')).toContain('Nights is ready')
  expect(await inProfile('Winter')).toEqual(['Oak', 'Moss', 'Snow'])
  expect((await profile()).rows).toEqual([])

  // One that was left out is one press away.
  expect(mods()).toEqual([
    'Fern | Optional | Install',
    'Oak | Active',
    'Moss | Active',
    'Snow | Active',
  ])
  await press('Install Fern')
  await own.change(3, { state: 'finished' })
  await wait(100)
  expect(await inProfile('Winter')).toHaveLength(4)
  await press('Open profile')
  await wait(100)
  expect((await workspace()).selectedId).toBe((await profile('Winter')).id)
})

test('An installation stops at any moment, and goes on after a restart', async () => {
  const nights = collection('Nights', [online('Oak', 1), online('Moss', 2), online('Fern', 3)])
  let own = desktop()
  own.publish('nights', 1, nights)
  await browse(own)
  await press('Install')
  await wait(60)
  await press('Install')
  await visit('collections')
  await press('Pause Nights')
  expect(own.own.all.downloads.map(({ state }) => state)).toEqual(['paused'])
  expect(cards()).toEqual(['Nights | Paused | Resume'])
  // Nexus Mods says what is in it before its file is here.
  await look()
  expect(mods()).toEqual(['Oak | Waiting', 'Moss | Waiting', 'Fern | Waiting'])
  await press('Back')
  await press('Resume Nights')
  await own.arrive('nights', 1)
  await own.change(1, { state: 'finished' })
  expect(cards()).toEqual(['Nights | Installing, 1 of 3 | Pause'])

  // Nothing but the library and the files are left after a restart.
  own = desktop()
  own.publish('nights', 1, nights)
  await mount({ collections: own.api, nexus: own.nexus })
  await wait(60)
  // The sidebar says it, whatever page is open.
  expect(link('collections').getAttribute('aria-label')).toBe('Collections, 1 not finished')
  await visit('collections')
  await wait(60)
  expect(cards()).toEqual(['Nights | Paused, 1 of 3 | Resume'])
  expect(fetched(own)).toEqual([])
  await press('Resume Nights')
  expect(fetched(own)).toEqual(['2-2', '3-3'])
  await own.change(2, { state: 'finished' })
  await own.change(3, { state: 'finished' })
  await wait(100)
  expect(link('collections').getAttribute('aria-label')).toBeNull()
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
  expect(await inProfile('Nights')).toEqual(['Oak', 'Moss', 'Fern'])

  // The mods can stay when the collection goes.
  await look()
  await press('Remove')
  expect(text('dialog h2')).toBe('Remove Nights from Nights?')
  expect(text('dialog p')).toBe('3 mods leave Nights. The library keeps them all.')
  await press('Keep its mods in the profile')
  expect(text('dialog p')).toBe('Its mods stay in Nights. The library keeps them all.')
  await press('Remove')
  await wait(60)
  expect(text('main')).toContain('No collections yet.')
  expect(await inProfile('Nights')).toHaveLength(3)
})

test('A mod that fails says why, and one press tries it again', async () => {
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [online('Oak', 1), online('Moss', 2)]))
  await browse(own)
  await press('Install')
  await wait(60)
  await press('Install')
  await visit('collections')
  await own.arrive('nights', 1)
  const error = { code: 'DAMAGED', message: 'The file is damaged.' }
  await own.change(2, { state: 'failed', error })
  await look()
  expect(mods()[0]).toBe('Moss | Failed: The file is damaged. | Try again')
  // The others go on, and are in the profile already.
  await own.change(1, { state: 'finished' })
  await wait(100)
  expect(cards()).toEqual(['Nights | 1 mod needs you | Try again'])
  expect(text('.at-note')).toContain('Nights: 1 mod needs you')
  expect(await inProfile('Nights')).toEqual(['Oak'])
  await press('Try again Moss')
  expect(own.own.all.downloads.find(({ fileId }) => fileId === 2)!.state).toBe('waiting')
  await own.change(2, { state: 'finished', error: null })
  await wait(100)
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
  expect(await inProfile('Nights')).toEqual(['Oak', 'Moss'])
})

test('A mod that arrives while a collection goes into a profile is not lost', async () => {
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [online('Oak', 1)]))
  let go = () => {}
  const gate = new Promise<void>((done) => (go = done))
  const { finish } = own.api
  own.api.finish = async (id) => gate.then(() => finish(id))
  await browse(own)
  await press('Install Nights')
  await wait(60)
  await act(async () => {
    const to = query<HTMLSelectElement>('dialog select')
    to.value = 'default'
    to.dispatchEvent(new Event('change', { bubbles: true }))
  })
  await press('Install')
  await own.arrive('nights', 1)
  await own.change(1, { state: 'finished' })
  await act(async () => app.drop({ Ok: [offerOf(3)] }))
  await wait(300)
  expect(await inProfile('Default')).toEqual([])
  await act(async () => go())
  await installed()
  expect((await inProfile('Default')).sort()).toEqual(['Oak', 'Pines'])
})

test('What stops everything is said once, with the way on', async () => {
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [online('Oak', 1), online('Moss', 2)]))
  await browse(own)
  await press('Install')
  await wait(60)
  await press('Install')
  await visit('mods')
  await own.arrive('nights', 1)
  await own.change(1, { state: 'failed', error: { code: 'OFFLINE', message: 'No connection.' } })
  expect(text('.at-note')).toContain('Can’t go on with NightsNo connection.')
  await press('Show')
  expect(cards()).toEqual(['Nights | Stopped, 0 of 2 | Resume'])
  expect(text('.at-colpage h2')).toBe('Nights')
  expect(text('.far [role=alert]')).toBe('No connection.')

  // Cancel leaves nothing behind but the mods that are installed.
  await press('Stop installing')
  expect(text('dialog h2')).toBe('Stop installing Nights?')
  await press('Stop installing')
  await wait(60)
  expect(text('main')).toContain('No collections yet.')
  expect(own.own.all.downloads.filter(({ state }) => state !== 'imported')).toEqual([])
})

test('A free account opens one page after the other', async () => {
  const own = desktop({}, false)
  own.publish(
    'nights',
    1,
    collection('Nights', [online('Oak', 1), online('Moss', 2), online('Fern', 3)]),
  )
  // Without links from the website, nothing would arrive.
  own.own.known.links = false
  await browse(own)
  await press('Install')
  await wait(60)
  expect(text('dialog')).toContain('The website cannot send files to Atrium yet.')
  await press('Turn on')
  expect(own.own.known.links).toBe(true)
  expect(text('dialog')).toContain('Your account is free')
  await press('Install')
  await wait(60)
  // Its first step is on this page.
  expect(cards()).toEqual(['Nights | Installing | Pause'])
  const pages = () => own.own.done.filter((what) => what.startsWith('openPage'))
  await own.arrive('nights', 1)
  expect(pages()).toEqual(['openPage 1 1'])
  expect(text('.far [role=status]:not(.at-work)')).toBe(
    '3 pages left. Press the download button on each one.',
  )
  await own.change(1, { state: 'running' })
  expect(pages()).toEqual(['openPage 1 1', 'openPage 2 2'])
  expect(text('.far')).toContain('2 pages left.')
  expect(fetched(own)).toEqual(['collection-nights-1'])
  // The page can come back, and pausing stops the walk.
  const corner = '[aria-label="Downloads from the website"]'
  expect(text(corner)).toContain('2 of 3: Moss')
  await press('Open page')
  expect(pages().at(-1)).toBe('openPage 2 2')
  await press('Pause')
  expect(document.querySelector(corner)).toBeNull()
  await own.change(2, { state: 'finished' })
  expect(pages()).toHaveLength(3)
  await press('Resume')
  expect(pages().at(-1)).toBe('openPage 3 3')
  await own.change(1, { state: 'finished' })
  await own.change(3, { state: 'finished' })
  await wait(100)
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
})

test('The window for a free account goes from page to page of a collection', async () => {
  const own = desktop({}, false)
  own.publish('nights', 1, collection('Nights', [online('Oak', 1), online('Moss', 2)]))
  // It needs no links from the website.
  own.own.known.links = false
  const asked: SiteAction[] = []
  await browse(own, { sites: async (action) => (asked.push(action), { used: false }) })
  await press('Install')
  await wait(60)
  expect(text('dialog')).toContain('Your account is free')
  await press('Install')
  await wait(60)
  await own.arrive('nights', 1)
  const oak = { type: 'file', modId: 1, fileId: 1 }
  const moss = { type: 'file', modId: 2, fileId: 2 }
  expect(asked).toEqual([oak])
  await own.change(1, { state: 'running', outside: true })
  expect(asked).toEqual([oak])
  await own.change(1, { state: 'finished', outside: false })
  expect(asked).toEqual([oak, moss])
  await own.change(2, { state: 'finished' })
  await wait(100)
  expect(asked).toEqual([oak, moss, { type: 'done' }])
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
})

test('Without an account, the way to sign in is right there', async () => {
  const own = desktop({}, null)
  own.publish('nights', 1, collection('Nights', [online('Oak', 1)]))
  await browse(own)
  await press('Install')
  await wait(60)
  expect(button('Install')!.disabled).toBe(true)
  await press('Open Settings')
  expect(document.querySelector('dialog')).toBeNull()
  expect(link('settings').getAttribute('aria-current')).toBe('page')
})

test('An update shows what changes, and goes into the profiles that have it', async () => {
  const own = desktop()
  own.publish(
    'nights',
    1,
    collection('Nights', [
      online('Oak', 1),
      online('Snow', 2),
      online('Moss', 4, { optional: true }),
      online('Ivy', 6, { optional: true }),
    ]),
  )
  await browse(own)
  await press('Install')
  await wait(60)
  await act(async () => query('dialog [role=checkbox]').click())
  await press('Install')
  await own.arrive('nights', 1)
  for (const file of [1, 2, 4]) await own.change(file, { state: 'finished' })
  await wait(100)
  expect(await inProfile('Nights')).toEqual(['Oak', 'Snow', 'Moss'])

  const later = desktop()
  later.publish(
    'nights',
    3,
    collection('Nights', [
      online('Oak', 1),
      online('Fern', 5),
      online('Moss', 4, { optional: true }),
      online('Ivy', 6, { optional: true }),
    ]),
  )
  await open(later)
  expect(cards()).toEqual(['Nights | Update available | Update'])
  await press('Update Nights')
  await wait(60)
  expect(text('dialog h2')).toBe('Update Nights')
  expect(lines('.at-differ li')).toEqual(['Added 1 Fern', 'Removed 1 Snow'])
  // It remembers which optional mods the person wants.
  const ticks = [...document.querySelectorAll('dialog [role=checkbox]')]
  expect(ticks.map((el) => el.ariaChecked ?? el.getAttribute('aria-checked'))).toEqual([
    'true',
    'false',
  ])
  await press('Update')
  await later.arrive('nights', 3)
  expect(cards()).toEqual(['Nights | Updating, 2 of 3 | Pause'])
  await later.change(5, { state: 'finished' })
  await wait(100)
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
  expect((await inProfile('Nights')).sort()).toEqual(['Fern', 'Moss', 'Oak'])
  expect(await desk.ask('collections')).toHaveLength(1)
  await look()
  await press('1 note')
  expect(text('.at-says')).toContain('Snow')
})

test('Files of other websites, and own mods, take the place of a mod', async () => {
  const other = { source: { type: 'browse', url: 'https://example.com/oak' }, instructions: 'Ask.' }
  const own = desktop()
  own.api.add = async () => ({
    ...(await put(collection('Nights', [mod('Oak', other), mod('Snow', other), mod('Fern')]))),
    notes: [],
  })
  const { variantId } = await add('White Snow', 2)
  await open(own)
  await press('Add from a link or file')
  await press('Choose file')
  await wait(100)
  // An existing profile is one choice away.
  expect(text('dialog h2')).toBe('Install Nights')
  await type(field('Profile'), 'default')
  await press('Install')
  await wait(150)
  // Its page is open, with what to do at the top.
  expect(cards()).toEqual(['Nights | 2 mods need you | Open site'])
  expect(await inProfile('default')).toEqual(['Fern'])
  expect(mods()).toEqual([
    'Oak | Missing: Ask. | Open site',
    'Snow | Missing: Ask. | Open site',
    'Fern | Active',
  ])
  expect(text('.at-colpage .who')).toContain('3 mods, 2 from other websites, 1 inside the coll')
  await press('Open site Oak')
  expect(own.opened).toEqual([{ type: 'mod', id: expect.any(String), position: 0 }])
  await press('Choose file Oak')
  await wait(150)
  await press('Missing 1')
  expect(mods()).toEqual(['Snow | Missing: Ask. | Open site'])

  await rightClick(row('Snow'))
  await press('Use a mod from the library')
  await type(field('Mod'), variantId)
  await press('Use this mod')
  await wait(150)
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
  expect(await inProfile('default')).toHaveLength(3)

  // What the person changes stays. One press takes it back.
  const { id, revision, rows } = await profile()
  await dispatch({
    type: 'save',
    target: { id, revision },
    rows: rows.slice(1).map((row) => ({ ...row, enabled: false })),
  })
  await open(own)
  expect(cards()).toEqual(['Nights | Ready | Open profile'])
  await look()
  expect(mods()).toHaveLength(3)
  await press('Changed 3')
  expect(mods().sort()).toEqual([
    'Fern | Disabled | Enable',
    'Oak | Removed | Add',
    'Snow | Disabled | Enable',
  ])
  await press('Enable Snow')
  await saved()
  expect((await profile()).rows.filter((row) => row.enabled)).toHaveLength(1)
  await press('Undo all')
  await saved()
  expect((await profile()).rows.filter((row) => row.enabled)).toHaveLength(3)
  expect(mods()).toEqual(['Oak | Active', 'Snow | Active', 'Fern | Active'])

  // The menu of a card can do the same.
  const now = await profile()
  await dispatch({ type: 'save', target: { id, revision: now.revision }, rows: [] })
  await open(own)
  await rightClick(query('.card .pick'))
  await wait()
  await press('Undo my changes in Default')
  await saved()
  expect((await profile()).rows.filter((row) => row.enabled)).toHaveLength(3)
})

test('The page of a collection leads back to its card', async () => {
  for (const name of ['Nights', 'Days', 'Dawn']) await put(collection(name, [mod('Oak')]))
  await open(desktop())
  const shelf = query('.at-shelf')
  shelf.scrollTop = 120
  await act(async () => shelf.dispatchEvent(new Event('scroll')))
  const back: (() => Promise<void>)[] = [
    () => press('Back'),
    () => key(document.body, 'Escape'),
    () => key(document.activeElement!, 'ArrowLeft', { altKey: true }),
    // The sidebar does it too.
    () => visit('collections'),
  ]
  for (const go of back) {
    shelf.scrollTop = 120
    await look(1)
    expect(text('.at-colpage h2')).toBe('Days')
    expect(isCards()).toBe(false)
    expect(document.activeElement).toBe(button('Back'))
    // Some browsers forget this while the cards are hidden.
    shelf.scrollTop = 0
    await go()
    expect(isCards()).toBe(true)
    expect(shelf.scrollTop).toBe(120)
    expect(document.activeElement!.closest('.card')!.textContent).toContain('Days')
  }

  // A menu, a dialog and a search take Escape for themselves.
  await look(1)
  await rightClick(row('Oak'))
  await key(document.activeElement!, 'Escape')
  expect(document.querySelector('.at-menu')).toBeNull()
  await press('Remove')
  await key(query('dialog'), 'Escape')
  await press('Cancel')
  const search = labelled('Search this collection')
  await type(search, 'fern')
  expect(text('.at-colmods .none')).toBe('No mods match.')
  await key(search, 'Escape')
  expect(isCards()).toBe(false)
  await type(search, '')
  await key(search, 'Escape')
  expect(isCards()).toBe(true)

  // Another page and back shows it again.
  await look(1)
  await visit('mods')
  await visit('collections')
  expect(text('.at-colpage h2')).toBe('Days')
})

test('A collection takes its mods out of a profile, but none that another one has', async () => {
  const own = desktop()
  const names = { Nights: ['Oak', 'Moss', 'Fern'], Days: ['Oak', 'Snow'] }
  const found = Object.entries(names).map(([name, all]) =>
    collection(
      name,
      all.map((n) => mod(n)),
    ),
  )
  own.api.add = async () => ({ ...(await put(found.shift()!)), notes: [] })
  await open(own)
  for (const to of ['Winter', 'default']) {
    await press(button('Browse collections') ? 'Add from a link or file' : 'Back')
    if (!document.querySelector('dialog')) await press('Add from a link or file')
    await press('Choose file')
    await wait(100)
    if (to === 'Winter') await type(field('Name'), to)
    else await type(field('Profile'), to)
    await press('Install')
    await wait(150)
  }
  expect(await inProfile('Winter')).toHaveLength(3)
  expect(await inProfile('default')).toHaveLength(2)
  await press('Back')

  // Nights goes into the open profile as well.
  await rightClick(labelled('Open profile Nights').parentElement!.querySelector('.pick')!)
  await wait()
  await press('Install in another profile')
  await wait(60)
  await type(field('Profile'), 'default')
  await press('Install')
  await wait(150)
  expect((await inProfile('default')).sort()).toEqual(['Fern', 'Moss', 'Oak', 'Snow'])
  expect(text('.at-colpage .who')).toContain('Halden, in Default, also in 1 other profile')

  await press('Remove')
  await wait(60)
  expect(text('dialog p')).toBe(
    '2 mods leave Default. One stays, because another collection has it. The library keeps them all.',
  )
  await press('Remove')
  await wait(60)
  await saved()
  expect((await inProfile('default')).sort()).toEqual(['Oak', 'Snow'])
  expect(await inProfile('Winter')).toHaveLength(3)
  expect((await workspace()).variants).toHaveLength(4)
  // Winter still has it.
  expect(text('.at-colpage .who')).toContain('Halden, in Winter')
  await press('Remove')
  await wait(60)
  await press('Remove')
  await wait(60)
  expect(await inProfile('Winter')).toEqual([])
  expect(cards()).toEqual(['Days | Ready | Open profile'])

  // The page of one that is gone does not open by itself when it comes back.
  await put(
    collection(
      'Nights',
      names.Nights.map((n) => mod(n)),
    ),
  )
  await visit('mods')
  await visit('collections')
  await wait(60)
  expect(cards()).toHaveLength(2)
  expect(isCards()).toBe(true)
})

test('A notice opens no other profile during a switch, which keeps its screen', async () => {
  await deployment.choose()
  await twoMods()
  const { rows } = await profile()
  const { selectedId } = await dispatch({ type: 'create', name: 'Survival' })
  await dispatch({ type: 'save', target: { id: selectedId!, revision: 1 }, rows })
  await dispatch({ type: 'select', id: 'default' })
  let done = () => {}
  const going = new Promise<void>((go) => (done = go))
  const apply = async (id: string) => {
    await going
    return deployment.apply(id)
  }
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [online('Oak', 1)]))
  await browse(own, { deployment: { ...deployment, apply } })
  await press('Install')
  await wait(60)
  await press('Install')
  await own.arrive('nights', 1)
  await visit('profiles')
  await press('Switch to Survival')
  await own.change(1, { state: 'finished' })
  await until(() => text('.at-note').includes('Nights is ready'))
  await until(() => document.querySelector('.at-turn'))
  expect(text('.at-turn')).toContain('Survival')
  await press('Open profile')
  await wait(600)
  expect(text('.at-note')).toContain('Can’t open the profileWait until the deploy is done')
  expect(text('.at-turn')).toContain('Survival')
  await act(async () => done())
  await until(() => !document.querySelector('.at-turn'))
  expect(document.querySelector('.at-turn')).toBeNull()
  expect(text('.at-who')).toContain('Survival')
})

test('A mod that the person left out of a collection does not leave with it', async () => {
  const nights = (revision: number) =>
    collection('Nights', [
      online('Oak', 1),
      online('Moss', 2, { optional: true }),
      ...(revision > 1 ? [online('Fern', 3)] : []),
    ])
  const own = desktop()
  own.publish('nights', 1, nights(1))
  await browse(own)
  await press('Install')
  await wait(60)
  await act(async () => query('dialog [role=checkbox]').click())
  await press('Install')
  await own.arrive('nights', 1)
  for (const file of [1, 2]) await own.change(file, { state: 'finished' })
  await wait(100)
  const [, moss] = (await profile('Nights')).rows

  // The library still has it when the person does without it in the next revision.
  const later = desktop()
  later.publish('nights', 2, nights(2))
  await open(later)
  await press('Update Nights')
  await wait(60)
  await act(async () => query('dialog [role=checkbox]').click())
  await press('Update')
  await later.arrive('nights', 2)
  await later.change(3, { state: 'finished' })
  await wait(100)
  const { id, revision, rows } = await profile('Nights')
  const others = rows.filter(({ variantId }) => variantId !== moss.variantId)
  await dispatch({ type: 'save', target: { id, revision }, rows: [...others, moss] })
  await open(later)
  await look()
  await press('Remove')
  await wait(60)
  expect(text('dialog p')).toContain('2 mods leave Nights.')
  await press('Remove')
  await wait(60)
  await saved()
  expect(await inProfile('Nights')).toEqual(['Moss'])
})

test('The page of a collection waits for its mods, and says why there are none', async () => {
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [online('Oak', 1)]))
  await browse(own)
  await press('Install')
  await wait(60)
  await press('Install')
  let answer = { go: (_: SetDetails) => {}, fail: (_: unknown) => {} }
  own.api.details = () =>
    new Promise((go, fail) => {
      answer = { go, fail }
    })
  await open(own)
  await look()
  expect(document.querySelector('.at-colmods .none')?.textContent ?? '').toBe('')
  await act(async () => answer.fail({ code: 'OFFLINE', message: 'Nexus Mods does not answer.' }))
  expect(text('.at-colmods .none')).toBe('Nexus Mods does not answer.')
  expect(text('.at-colmods')).not.toContain('In this profile')
})

test('Only the lines in view of a large collection are drawn', async () => {
  const many = Array.from({ length: 2000 }, (_, i) => online(`Mod ${i}`, i + 1))
  await put(collection('Nights', many))
  await open(desktop())
  await look()
  await wait(200)
  expect(text('.at-colpage .who')).toContain('2,000 mods')
  const box = labelled('Mods')
  expect(box.ariaRowCount ?? box.getAttribute('aria-rowcount')).toBe('2001')
  expect(mods().length).toBeLessThan(60)
  expect(mods()[0]).toBe('Mod 0 | Not installed')
  box.scrollTop = 32 * 1500
  await act(async () => box.dispatchEvent(new Event('scroll')))
  expect(mods().length).toBeLessThan(60)
  expect(button('Mod 1500')).toBeTruthy()
  expect(button('Mod 0')).toBeUndefined()
  await type(labelled('Search this collection'), 'mod 1999')
  expect(mods()).toEqual(['Mod 1999 | Not installed'])
})

test('A collection that the website sent asks before it installs', async () => {
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [mod('Oak')]))
  await mount({ collections: own.api, nexus: own.nexus })
  await own.arrive('nights', 1)
  expect(text('.at-note')).toContain('Nights is here')
  await press('Install')
  await wait(60)
  await press('Install')
  await wait(150)
  expect(await inProfile('Nights')).toEqual(['Oak'])
})

test('Collections come from an address or a file, and ordinary mods stay mods', async () => {
  const own = desktop()
  own.publish('nights', 1, collection('Nights', [online('Oak', 1)]))
  await open(own)
  expect(text('main')).toContain('No collections yet.')
  await press('Add from a link or file')
  await type(field('Link'), 'https://www.nexusmods.com/skyrimspecialedition/mods/5')
  await press('Next')
  expect(text('dialog [role=alert]')).toContain('not the address of a collection')
  await type(field('Link'), 'https://www.nexusmods.com/skyrimspecialedition/collections/nights')
  await press('Next')
  await wait(60)
  expect(text('dialog h2')).toBe('Install Nights')
  await key(query('dialog'), 'Escape')
  await press('Cancel')

  own.api.add = async () => {
    throw { code: 'NOT_COLLECTION', message: 'This archive is not a collection.' }
  }
  await press('Add from a link or file')
  await press('Choose file')
  await wait(50)
  expect(text('dialog [role=alert]')).toBe('This archive is not a collection.')
  await press('Import as a mod')
  await installed()
  expect((await workspace()).variants).toHaveLength(1)
  await act(async () => app.drop({ Ok: [offerOf(3)] }))
  await installed()
  expect((await workspace()).variants).toHaveLength(2)
})

test('Exporting asks which files to include, and says what others will miss', async () => {
  const rows = [await add('Oak', 1), await add('Snow', 2, '1.0', { modId: 5, fileId: 7 })]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  const own = desktop()
  const save = vi.fn(async (_: unknown, about: { name: string }) =>
    about.name === 'Shut' ? null : [{ message: 'Only share it if you may.', names: ['Oak'] }],
  )
  own.api.save = save
  await open(own)
  await press('More')
  await press('Export Default as a collection')
  // Snow is on Nexus Mods, so everybody can get it there.
  expect(text('.at-share .list')).toBe('Files to includeOak1.0')
  await act(async () => query('.at-share [role=checkbox]').click())
  await type(field('Name'), 'No')
  expect(button('Save file')!.disabled).toBe(true)
  // A closed dialog of the system changes nothing.
  await type(field('Name'), 'Shut')
  await press('Save file')
  expect(text('dialog h2')).toBe('Export Default')
  await type(field('Name'), 'Mine')
  await type(field('Author'), 'Bo')
  await press('Save file')
  expect(save).toHaveBeenLastCalledWith(
    { id: 'default', revision: 2 },
    {
      ...{ name: 'Mine', author: 'Bo', description: '', installInstructions: '' },
      bundled: [rows[0].variantId],
    },
  )
  expect(text('.at-says')).toContain('Only share it if you may.Oak')
})

test('Exporting warns about files that a tool made from other mods', async () => {
  const rows = [await add('Oak', 1)]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  const [oak] = (await workspace()).variants
  const show = async (variant: typeof oak) => {
    const host = document.body.appendChild(document.createElement('div'))
    const root = createRoot(host)
    const variants = new Map([[rows[0].variantId, variant]])
    const own = { api: desktop().api, profile: await profile('default'), variants }
    const save = async () => ({ id: 'default', revision: 2 })
    await act(async () => root.render(<Share {...own} save={save} close={() => {}} />))
    const said = text('.at-share')
    await act(async () => root.unmount())
    host.remove()
    return said
  }
  expect(await show(oak)).not.toContain('may share')
  const made = { ...oak, id: 'made-1', name: 'Outfits Output' }
  expect(await show(made)).toContain('Outfits Output can have files from your other mods.')
})

test('A list that cannot be read says why and can be tried again', async () => {
  let broken = true
  const ask = (async (type: string, more: object) => {
    if (type === 'collections' && broken) throw { code: 'BAD', message: 'The disk is asleep.' }
    return bridge({ request: { type, ...more } })
  }) as typeof desk.ask
  await open(desktop(), { desk: { ...desk, ask } })
  expect(text('main')).toContain('The disk is asleep.')
  broken = false
  await press('Try again')
  expect(text('main')).toContain('No collections yet.')
})
