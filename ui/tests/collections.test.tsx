import { act } from 'react'
import { expect, test, vi } from 'vitest'
import type { CollectionsApi } from '../collections'
import type { NexusAction } from '../nexus'
import {
  add,
  app,
  bridge,
  button,
  desk,
  dispatch,
  field,
  installed,
  key,
  load as workspace,
  mount,
  offerOf,
  press,
  profile,
  query,
  rightClick,
  saved,
  text,
  type,
  visit,
  wait,
} from './app'
import { load, nexus } from './site'

const mod = (name: string, more: object = {}) => ({
  ...{ name, version: '1.0', author: 'Bo', domainName: 'skyrimspecialedition' },
  // The bridge puts the files of these into the collection.
  source: { type: 'bundle', fileExpression: name },
  ...more,
})
const NEXUS = { source: { type: 'nexus', modId: 5, fileId: 7, fileSize: 100 } }
const collection = (name: string, mods: object[]) => ({
  info: {
    ...{ name, author: 'Halden', description: 'Dark nights.' },
    domainName: 'skyrimspecialedition',
  },
  mods,
})
const put = (own: object, page: [string, number] | null = null): Promise<{ id: string }> =>
  bridge({ collection: own, page })
/** What the desktop does for collections, on the library of the bridge. */
const api = (more: Partial<CollectionsApi> = {}): CollectionsApi => ({
  add: async () => ({ ...(await put(collection('Nights', [mod('Oak')]))), notes: [] }),
  install: (collected, position, fixture) => bridge({ collected, position, fixture }),
  save: async () => [],
  ...more,
})
async function open(more: Partial<Parameters<typeof mount>[0]> = {}) {
  await mount({ collections: api(), ...more })
  await visit('collections')
  await wait()
}
const cards = () => [...document.querySelectorAll('.card')].map((el) => el.textContent)
const inside = () =>
  [...document.querySelectorAll('.at-libinfo section')].map((el) => [
    el.querySelector('h3 > span')!.textContent,
    ...[...el.querySelectorAll('.p')].map((row) =>
      [...row.children].map((part) => part.textContent).join(' '),
    ),
  ])
const row = (name: string) =>
  [...document.querySelectorAll('.at-libinfo .m')].find((el) => el.textContent!.startsWith(name))!

test('A collection is installed, used in a new profile, and can be put right again', async () => {
  await put(
    collection('Nights', [
      mod('Oak'),
      mod('Snow', { phase: 1 }),
      mod('Moss', NEXUS),
      mod('Fern', { source: { type: 'browse', url: 'https://example.com' }, instructions: 'Ask.' }),
      mod('Pine', { optional: true }),
    ]),
    ['nights', 12],
  )
  await open()
  expect(cards()).toEqual(['NightsHalden0 of 5 mods'])
  expect(text('.at-libinfo .muted')).toBe('Halden, revision 12')
  // Without a connection to Nexus Mods, its files can still be chosen.
  expect(inside()).toEqual([
    ['Missing 2', 'Moss 1.0 Choose', 'Fern 1.0 Choose'],
    ['Not installed 2', 'Oak 1.0 Install', 'Snow 1.0 Install'],
    ['Optional 1', 'Pine 1.0 Install'],
  ])
  expect(row('Fern').textContent).toContain('Ask.')
  await press('Install all')
  await wait(200)
  expect(inside().slice(1)).toEqual([
    ['Optional 1', 'Pine 1.0 Install'],
    ['Mods 2', 'Oak 1.0', 'Snow 1.0'],
  ])

  await press('Use in a profile')
  expect(text('.at-form > span:last-of-type')).toBe('2 mods, 2 not installed')
  await press('New profile')
  expect(field('Profile').value).toBe('Nights')
  await type(field('Profile'), 'default')
  expect(text('dialog [role=alert]')).toBe('Another profile has this name.')
  await type(field('Profile'), 'Winter')
  await press('Use')
  await wait(100)
  // The backend says what is not there yet.
  expect(text('.at-says')).toMatch(/Moss.*Fern/)
  await press('Done')
  expect(text('.at-shelf h2')).toBe('Winter')
  expect(cards()).toEqual(['NightsHalden2 mods'])
  expect(text('.at-libinfo .muted')).toBe('Halden, revision 12, on Winter')
  const winter = await profile('Winter')
  expect(winter.rows.map((row) => row.enabled)).toEqual([true, true])

  // What the person changes makes it their own. One press brings it back.
  const [oak, snow] = winter.rows
  await dispatch({
    type: 'save',
    target: { id: winter.id, revision: winter.revision },
    rows: [{ ...oak, enabled: false }],
  })
  await open()
  expect(cards()).toEqual(['NightsCustomHalden1 mod'])
  expect(query('.tag').dataset.hint).toBe('1 not in the profile and 1 disabled')
  expect(inside()[1]).toEqual(['Changed 2', 'Oak Disabled Enable', 'Snow Not in the profile Add'])
  await press('Undo all')
  await saved()
  expect((await profile('Winter')).rows).toEqual([oak, snow])
  expect(cards()).toEqual(['NightsHalden2 mods'])
})

test('A failure stays at its mod, the others go on, and installing can be stopped', async () => {
  const names = ['Oak', 'Snow', 'Moss', 'Fern']
  const { id } = await put(
    collection(
      'Nights',
      names.map((name) => mod(name)),
    ),
  )
  let go = () => {}
  let hold = false
  const asked: number[] = []
  const own = {
    ...desk,
    ask: (async (type: string, more: { position: number }) => {
      if (type !== 'installCollected') return bridge({ request: { type, ...more } })
      asked.push(more.position)
      if (more.position === 0) throw { code: 'INSTALLER', message: 'Choose something first.' }
      if (hold)
        await new Promise<void>((_, reject) => {
          go = () => reject({ code: 'CANCELLED', message: 'Stopped.' })
        })
      return bridge({ request: { type, ...more } })
    }) as typeof desk.ask,
    cancel: async () => go(),
  }
  await open({ desk: own })
  await press('Install all')
  await wait(300)
  expect(asked).toEqual([0, 1, 2, 3])
  expect(row('Oak').querySelector('[role=alert]')!.textContent).toBe('Choose something first.')
  expect(document.body.textContent).toContain('Can’t install Oak')
  expect(inside().map(([title]) => title)).toEqual(['Not installed 1', 'Mods 3'])
  expect(id).toBeTruthy()

  // Closing Atrium and other installs have to wait while one is running.
  await put(collection('Days', [mod('Birch'), mod('Elm')]))
  hold = true
  await open({ desk: own })
  await act(async () => query('.card').click())
  await wait()
  asked.length = 0
  await press('Install Elm')
  await wait(50)
  expect(text('.at-libinfo .now')).toContain('Elm')
  expect(button('Add collection')!.disabled).toBe(true)
  await act(async () => void app.guard!(() => {}))
  expect(document.body.textContent).toContain('Wait until it is done, or cancel it.')
  await act(async () => app.drop({ Ok: [offerOf(3)] }))
  expect(document.body.textContent).toContain('Wait until the collection is installed.')
  expect(text('.at-libinfo .now')).toContain('Elm')
  await press('Cancel')
  await wait(100)
  expect(asked).toEqual([1])
  expect(document.querySelector('.now')).toBeNull()
  expect(inside()[0]).toEqual(['Not installed 2', 'Birch 1.0 Install', 'Elm 1.0 Install'])
})

test('A file or a mod of the library can stand for a mod of a collection', async () => {
  const other = { source: { type: 'manual' } }
  await put(collection('Nights', [mod('Oak', other), mod('Snow', other)]))
  const { variantId } = await add('White Snow', 2)
  await open()
  await press('Choose Oak')
  await wait(100)
  expect(inside()).toEqual([
    ['Missing 1', 'Snow 1.0 Choose'],
    ['Mods 1', 'Oak 1.0'],
  ])
  await rightClick(row('Snow'))
  await press('Use a mod from the library')
  await type(field('Mod'), variantId)
  await press('Use this mod')
  await wait(100)
  expect(inside()[0][0]).toBe('Mods 2')
})

test('A newer revision shows what it changes before it goes into the profile', async () => {
  const first = await put(collection('Nights', [mod('Oak'), mod('Snow')]), ['nights', 1])
  for (const position of [0, 1]) await desk.ask('installCollected', { id: first.id, position })
  const { revision } = await profile()
  await desk.ask('useCollection', {
    id: first.id,
    place: { type: 'profile', target: { id: 'default', revision } },
  })
  const own = nexus()
  const asked: NexusAction[] = []
  const online = {
    ...own.api,
    act: async (action: NexusAction) => {
      asked.push(action)
      const state = await own.api.act(action.type === 'collection' ? { type: 'status' } : action)
      return action.type === 'collection'
        ? { ...state, answer: { slug: 'nights', revision: 3, name: 'Nights' } }
        : state
    },
  }
  await open({ nexus: online })
  expect(text('.news')).toBe('Revision 3 is on Nexus Mods' + 'Get')
  await act(async () => query('.news button').click())
  expect(asked.at(-1)).toEqual({
    type: 'openLink',
    link: 'nxm://skyrimspecialedition/collections/nights/revisions/3',
  })
  // It is asked for once, not at every visit.
  await visit('mods')
  await visit('collections')
  expect(asked.filter(({ type }) => type === 'collection')).toHaveLength(1)

  const next = await put(collection('Nights', [mod('Oak'), mod('Moss')]), ['nights', 3])
  await desk.ask('installCollected', { id: next.id, position: 1 })
  await open({ nexus: online })
  // The new one is there, but the one of the profile is still the one to update.
  await act(async () => query('.card').click())
  await wait()
  expect(text('.news')).toBe('Revision 3 is in the library' + 'Update')
  await act(async () => query('.news button').click())
  await wait(50)
  const lines = [...document.querySelectorAll('.at-differ li')].map((el) => el.textContent)
  expect(lines).toEqual(['Added 1Moss', 'Removed 1Snow'])
  await press('Update')
  await wait(100)
  const { variants } = await workspace()
  const names = (await profile()).rows.map(
    ({ variantId }) => variants.find((v) => v.id === variantId)!.name,
  )
  expect(names).toEqual(['Oak', 'Moss'])
  expect(text('.at-says')).toContain('Snow')
  await press('Done')

  // Removing it leaves the mods alone.
  await press('Remove')
  expect(text('dialog')).toContain('Its mods stay in the library and in your profiles.')
  await act(async () =>
    [...document.querySelectorAll<HTMLElement>('dialog button')].at(-1)!.click(),
  )
  await wait(100)
  expect(cards()).toEqual(['NightsHalden2 of 2 mods'])
  expect((await profile()).rows).toHaveLength(2)
})

test('Premium gets all files at once, a free account opens one page after the other', async () => {
  const file = (modId: number) => ({ source: { type: 'nexus', modId, fileId: 7, fileSize: 9 } })
  await put(collection('Nights', [mod('Oak', file(1)), mod('Snow', file(2)), mod('Fern', file(3))]))
  const premium = nexus()
  await open({ nexus: premium.api })
  await press('Get all')
  const gets = (own: typeof premium) => own.done.filter((what) => /^(download|openPage)/.test(what))
  expect(gets(premium)).toEqual(['download 1 7', 'download 2 7', 'download 3 7'])

  const free = nexus({ account: async () => ({ name: 'Sam', premium: false }) })
  // Without links from the website, nothing would arrive.
  free.known.links = false
  await open({ nexus: free.api })
  expect(button('Get all')).toBeUndefined()
  free.known.links = true
  await open({ nexus: free.api })
  await press('Get all')
  expect(gets(free)).toEqual(['openPage 1 7'])
  const arrive = async (modId: number) => {
    free.all.downloads.push(load(7, { id: modId + '-7', modId, state: 'running' }))
    await free.tell()
  }
  await arrive(1)
  expect(gets(free)).toEqual(['openPage 1 7', 'openPage 2 7'])
  await press('Stop')
  await arrive(2)
  expect(gets(free)).toHaveLength(2)
})

test('Collections come from an address or a file, and ordinary mods stay mods', async () => {
  const own = nexus()
  await open({ nexus: own.api })
  expect(text('main')).toContain('No collections yet.')
  await press('Add collection')
  await type(field('Address'), 'https://www.nexusmods.com/skyrimspecialedition/mods/5')
  await press('Download')
  expect(text('dialog [role=alert]')).toContain('not the address of a collection')
  await key(query('dialog'), 'Escape')
  await press('Cancel')

  await press('Add collection')
  await press('Choose file')
  await wait(100)
  expect(document.querySelector('dialog')).toBeNull()
  expect(cards()).toEqual(['NightsHalden0 of 1 mod'])

  const add = async () => {
    throw { code: 'NOT_COLLECTION', message: 'This archive is not a collection.' }
  }
  await open({ collections: api({ add }) })
  await press('Add collection')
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
  const save = vi.fn(async (_: unknown, about: { name: string }) =>
    about.name === 'Shut' ? null : [{ message: 'Only share it if you may.', names: ['Oak'] }],
  )
  await open({ collections: api({ save }) })
  await press('Export')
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

test('A list that cannot be read says why and can be tried again', async () => {
  let broken = true
  const ask = (async (type: string, more: object) => {
    if (type === 'collections' && broken) throw { code: 'BAD', message: 'The disk is asleep.' }
    return bridge({ request: { type, ...more } })
  }) as typeof desk.ask
  await open({ desk: { ...desk, ask } })
  expect(text('main')).toContain('The disk is asleep.')
  broken = false
  await press('Try again')
  expect(text('main')).toContain('No collections yet.')
})
