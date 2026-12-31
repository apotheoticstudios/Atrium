import { act } from 'react'
import { expect, test } from 'vitest'
import { updatesOf } from '../features/nexus'
import type { NexusAction, Source } from '../nexus'
import { ahead, queued } from '../queue'
import {
  add,
  button,
  column,
  dispatch,
  installed,
  key,
  labelled,
  library,
  link,
  mount,
} from './app'
import {
  load as workspace,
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
import { load, nexus, NOW } from './site'

const texts = (css: string) => [...document.querySelectorAll(css)].map((el) => el.textContent)
/** What is on its way, and what is over. */
const rows = () => texts('.at-active li')
const past = () =>
  [...document.querySelectorAll('.at-dlist .at-mod')].map((row) =>
    [...row.querySelectorAll('.name, .st, .acts')].map((el) => el.textContent).join(' | '),
  )
const line = (name: string) =>
  [...document.querySelectorAll<HTMLButtonElement>('.at-librail .ln')].find((el) =>
    el.textContent!.startsWith(name),
  )!
const open = async (name: string) => {
  await act(async () => line(name).click())
  await wait()
}
/** What the page asked for, apart from the mods that the user follows. */
const sent = (own: ReturnType<typeof nexus>) => own.done.filter((what) => what !== 'tracked')
let prepare = async (_: number) => {}
/** The page Downloads. */
async function downloads(own: ReturnType<typeof nexus>) {
  prepare = async () => {}
  await mount({
    nexus: own.api,
    library: { ...library, prepare: (token) => prepare(token) },
  })
  await visit('downloads')
}
const paste = async (text: string) => {
  const event = new Event('paste', { bubbles: true, cancelable: true })
  Object.assign(event, { clipboardData: { getData: () => text } })
  await act(async () => labelled(LINK).dispatchEvent(event))
  await wait()
}
/** An answer about each version of the library. */
const source = (variantId: string, more: Partial<Source> = {}): Source => ({
  variantId,
  modId: 1,
  fileId: 8,
  checked: 1_790_000_000,
  outcome: { type: 'newer', fileId: 10, name: 'Main file', version: '2.0', uploaded: 1 },
  ...more,
})

const MB = 1024 * 1024
const OFFLINE = { code: 'OFFLINE', message: 'Can’t reach Nexus Mods.' }
const LINK = 'Paste a download link from Nexus Mods'

test('Downloads shows what is on its way, and each can stop, go on or go away', async () => {
  const own = nexus()
  own.all.downloads = [
    load(1, { name: 'Oak', state: 'running', done: MB, total: 4 * MB }),
    load(2, { name: 'Snow', state: 'paused', done: 1024, total: 4096 }),
    load(3, { name: '', version: '' }),
  ]
  const seconds = [...Array<number>(299).fill(0), 1.5 * MB]
  own.known.speed = {
    seconds,
    running: [{ id: '1-1', done: 2 * MB, total: 4 * MB, speed: MB }],
  }
  await downloads(own)
  expect(rows()).toEqual(['Oak2 of 4 MB1 MB/s2 s left', 'Snow1 of 4 KBPaused', 'Mod 1Waiting'])
  expect(query('.at-active [role=progressbar]').getAttribute('aria-valuenow')).toBe('50')
  expect(texts('.at-now .fig > *')).toEqual(['1 MB/s', '1 waiting', '2 of 4 MB'])
  // It asks once a second.
  own.known.speed.running[0].done = 4 * MB
  own.known.speed = { ...own.known.speed }
  await wait(1050)
  expect(rows()[0]).toBe('Oak4 of 4 MBChecking')
  // Atrium tries for minutes, and the row says so.
  await own.set('1-1', { error: OFFLINE })
  expect(rows()[0]).toBe('Oak4 of 4 MBRetrying')
  expect(query(`.at-active [data-hint="${OFFLINE.message}"]`)).toBeTruthy()
  await own.set('1-1', { error: undefined })

  await press('Pause Oak')
  await press('Resume Snow')
  expect(rows()[1]).toBe('Snow1 of 4 KBWaiting')
  await press('Pause all')
  expect(rows().map((row) => row!.endsWith('Paused'))).toEqual([true, true, true])
  own.known.speed = { seconds, running: [] }
  await wait(1050)
  expect(texts('.at-now .fig > *')).toEqual(['Paused', '', ''])
  await press('Resume all')

  // The focus stays near a row that goes away.
  await press('Cancel Oak')
  expect(document.activeElement!.getAttribute('aria-label')).toBe('Cancel Snow')
  await press('Cancel Mod 1')
  await press('Cancel Snow')
  expect(text('.at-now .rate')).toBe('No downloads')
  expect(past()).toHaveLength(3)
  expect(past()).toContain('Oak | Cancelled | Download')
  expect(own.done).toEqual([
    'pause 1-1',
    'resume 1-2',
    'pauseAll true',
    'pauseAll false',
    'remove 1-1',
    'remove 1-3',
    'remove 1-2',
  ])
  await press('Download Oak')
  expect(own.done.at(-1)).toBe('download 1 1')
  expect(rows()).toHaveLength(1)
})

test('the graph says how fast it was at any second', async () => {
  const own = nexus()
  own.all.downloads = [load(1, { state: 'running', done: MB, total: 4 * MB })]
  const seconds = Array.from({ length: 300 }, (_, i) => (i > 200 ? 25 * MB : 0))
  own.known.speed = { seconds, running: [] }
  await downloads(own)
  expect(texts('.at-now .y')).toEqual(['40 MB/s', '20'])
  const graph = query('[role=slider]')
  expect(graph.getAttribute('aria-valuetext')).toBe('25 MB/s, Now')
  await key(graph, 'ArrowLeft')
  expect(text('.at-plot .tip')).toBe('25 MB/s5 s ago')
  for (let i = 0; i < 24; i++) await key(graph, 'ArrowLeft')
  expect(graph.getAttribute('aria-valuetext')).toBe('0 B/s, 2 min 5 s ago')
  // It stays with its second while time goes on.
  own.known.speed = { seconds: [...seconds], running: [] }
  await wait(1050)
  expect(text('.at-plot .tip')).toBe('0 B/s2 min 6 s ago')
  await key(graph, 'Escape')
  expect(document.querySelector('.at-plot .tip')).toBeNull()
  await key(graph, 'ArrowRight')
  expect(graph.getAttribute('aria-valuenow')).toBe('299')
})

test('past downloads say what they are now, and each has its one button', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })
  const own = nexus()
  own.known.zip = 4
  own.known.sources = [source(oak.variantId)]
  const before = (minutes: number) => NOW - minutes * 60
  own.all.downloads = [
    load(1, { name: 'Lake', state: 'cancelled', at: before(5) }),
    load(8, { name: 'Oak', version: '1.0', state: 'imported', at: before(9) }),
    load(10, { name: 'Oak', state: 'finished', total: 2048, at: before(1) }),
    load(11, { name: 'Snow', state: 'failed', error: OFFLINE, at: before(2) }),
    load(12, {
      ...{ modId: 2, id: '2-12', name: 'Moss', state: 'finished', at: before(3) },
      filename: 'Moss-2-1-0-1600000012.zip',
    }),
    load(13, { modId: 3, id: '3-13', name: 'Fern', state: 'imported', at: before(4) }),
    load(0, {
      ...{ id: 'collection-ab-3', name: 'Winter', state: 'imported', at: before(6) },
      collection: { slug: 'ab', revision: 3 },
    }),
  ]
  await downloads(own)
  expect(past()).toEqual([
    'Oak | Newer than 1.0 | Update',
    'Snow | Failed | Try again',
    'Moss | New | Install',
    'Fern | Not in library | Download',
    'Lake | Cancelled | Download',
    'Winter | Added | Download',
    'Oak | In library | Reinstall',
  ])
  expect(query('.at-dlist .bad').getAttribute('aria-description')).toBe(OFFLINE.message)

  await press('Try again Snow')
  await press('Download Fern')
  await press('Download Winter')
  expect(sent(own).slice(0, 2)).toEqual(['resume 1-11', 'download 3 13'])
  expect(sent(own)[2]).toContain('/collections/ab/revisions/3')
  await press('Install Moss')
  await installed()
  expect(past()).toContain('Moss | In library | Reinstall')

  // The library has this one, so its row leads there.
  const row = query('.at-dlist .at-mod[data-load="1-8"]')
  await rightClick(row)
  expect(button('Show file')!.disabled).toBe(true)
  await press('Show in library')
  expect(link('library').getAttribute('aria-current')).toBe('page')
  expect(text('main .at-mod[aria-selected=true] .name')).toBe('Oak')
})

test('Reinstall takes the archive of the library', async () => {
  const { variantId } = await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })
  const own = nexus()
  own.all.downloads = [load(8, { name: 'Oak', state: 'imported', at: NOW })]
  const asked: string[] = []
  await mount({
    nexus: own.api,
    library: { ...library, reinstall: async (id) => (asked.push(id), offerOf(1)) },
  })
  await visit('downloads')
  await press('Reinstall Oak')
  expect(asked).toEqual([variantId])
  await installed()
  expect(text('.at-corner')).toContain('Nothing was missing')
  expect(own.done.filter((what) => what.startsWith('download'))).toEqual([])
})

test('a free account downloads on the website', async () => {
  const own = nexus({ account: async () => ({ name: 'Sam', premium: false }) })
  own.all.downloads = [
    load(1, { name: 'Lake', state: 'cancelled', at: NOW }),
    load(2, { name: 'Snow', state: 'failed', error: OFFLINE, at: NOW - 60 }),
  ]
  await downloads(own)
  await press('Download Lake')
  await press('Try again Snow')
  expect(sent(own)).toEqual(['open 1 1', 'open 1 2'])
})

test('all complete files are installed in a row, and Clear list never deletes a new one', async () => {
  const own = nexus()
  own.all.downloads = [
    load(1, { filename: 'Oak-1-1-0-1600000001.zip', state: 'finished', at: NOW }),
    load(2, { filename: 'Snow-1-1-0-1600000002.zip', state: 'finished', at: NOW - 1 }),
    load(3, { name: 'Lake', state: 'failed', error: OFFLINE, at: NOW - 2 }),
    load(4, { name: 'Fern', state: 'cancelled', at: NOW - 3 }),
  ]
  await downloads(own)
  // The second one is still on its way when somebody stops it.
  let end = () => {}
  const wanted = new Promise<void>((done) => (end = done))
  prepare = (token) => (token === 2 ? wanted : Promise.resolve())
  await press('Install all 2')
  while (!text('.at-adding').includes('Installing Snow')) await wait()
  await press('Cancel Snow')
  end()
  await installed()
  const { variants } = await workspace()
  // The number of the file comes from the download, not from its name.
  expect(variants.map((v) => v.archive!.nexus)).toEqual([{ modId: 1, fileId: 1 }])

  await own.tell()
  expect(past()[0]).toBe('Pines | In library | Reinstall')
  expect(button('Install all 1')).toBeUndefined()
  await press('Clear list')
  expect(past()).toEqual(['Pines | New | Install'])
  expect(sent(own)).toEqual(['importAll', 'remove 1-1', 'clear'])
  expect(document.activeElement).toBe(labelled(LINK))
  expect(button('Clear list')!.disabled).toBe(true)

  // Only this button deletes a file that the library does not have, and it asks.
  await press('Delete file: Pines')
  expect(text('dialog')).toContain('Delete Pines 2.0?')
  await press('Cancel')
  expect(past()).toHaveLength(1)
  await press('Delete file: Pines')
  await press('Delete')
  expect(text('.at-dls')).toContain('No downloads yet.')
  await press('Browse')
  expect(link('browse').getAttribute('aria-current')).toBe('page')
})

test('200 waiting downloads stay in order, and nothing guesses how long they take', async () => {
  const own = nexus()
  const name = 'A very long name of a mod that nobody could ever read to its end '.repeat(4)
  own.all.downloads = [
    ...[1, 2].map((id) => load(id, { state: 'running', done: MB, total: 4 * MB })),
    ...Array.from({ length: 200 }, (_, i) => load(i + 3, { name: name + i })),
  ]
  own.known.speed = {
    seconds: Array<number>(300).fill(0),
    running: [1, 2].map((id) => ({ id: '1-' + id, done: MB, total: 4 * MB, speed: MB })),
  }
  await downloads(own)
  expect(rows()).toHaveLength(202)
  expect(texts('.at-now .fig > *')).toEqual(['2 MB/s', '200 waiting', '2 of 8 MB'])
  expect(query('.at-active li:last-child .n').dataset.hint).toBe(name + '199 2.0')
})

test('a link starts a download, and says why if it cannot', async () => {
  const own = nexus()
  const { act: works } = own.api
  own.api.act = async (action: NexusAction) => {
    if (action.type === 'openLink' && !action.link.startsWith('nxm:'))
      throw { code: 'UNKNOWN_LINK', message: 'Atrium does not know this kind of link.' }
    return works(action)
  }
  await downloads(own)
  await paste('nxm://skyrimspecialedition/mods/1/files/10?key=a&expires=1')
  expect(own.done).toEqual(['openLink nxm://skyrimspecialedition/mods/1/files/10?key=a&expires=1'])
  const input = labelled<HTMLInputElement>(LINK)
  expect(input.value).toBe('')
  await type(input, 'https://example.com')
  await key(input, 'Enter')
  expect(text('.at-dls [role=alert]')).toBe('Atrium does not know this kind of link.')
  expect(input.getAttribute('aria-invalid')).toBe('true')
  // It can be put right.
  expect(input.value).toBe('https://example.com')
  await type(input, 'https://example.co')
  expect(input.getAttribute('aria-invalid')).toBe('false')
})

test('what happens to downloads out of sight is said on any page', async () => {
  const own = nexus()
  await mount({ nexus: own.api })
  await visit('logs')
  // The website started this one.
  own.all.downloads = [load(10)]
  await own.tell()
  await wait(60)
  expect(text('.at-note')).toContain('DownloadingPines')
  await press('Close')
  const error = { code: 'PREMIUM_NEEDED', message: 'Only Premium accounts can do that.' }
  await own.set('1-10', { state: 'failed', error })
  await wait(60)
  expect(text('.at-note')).toContain('Can’t download PinesOnly Premium accounts can do that.')
  await press('Show downloads')
  expect(past()).toEqual(['Pines | Failed | Try again'])
  await press('Try again Pines')
  expect(own.done.at(-1)).toBe('open 1 10')
  await press('Close')

  // The same link can fail twice, but other news does not repeat that.
  own.all.problem = { code: 'LINK_EXPIRED', message: 'This download link has expired.' }
  await own.tell()
  expect(text('.at-note')).toContain('This download link has expired.')
  await press('Close')
  await own.set('1-10', { state: 'waiting' })
  expect(document.querySelector('.at-note')).toBeNull()
  await own.tell()
  expect(text('.at-note')).toContain('This download link has expired.')
})

test('the library opens before anything asks about downloads', async () => {
  const { api } = nexus()
  const asked: string[] = []
  await mount({
    dispatch: async (action) => {
      const next = await dispatch(action)
      asked.push(action.type)
      return next
    },
    nexus: { ...api, act: async (action) => (asked.push(action.type), api.act(action)) },
  })
  expect(asked.slice(0, 2)).toEqual(['load', 'status'])
})

test('Downloads can fail to open, and tries again', async () => {
  const own = nexus()
  const { act: works } = own.api
  let broken = true
  own.api.act = async (action) => {
    if (broken)
      throw { code: 'INVALID_LIBRARY', message: 'The library must use local directories.' }
    return works(action)
  }
  await downloads(own)
  expect(text('.at-dls .empty')).toContain('must use local directories')
  broken = false
  await press('Try again')
  expect(text('.at-dls')).toContain('No downloads yet.')
})

test('a check says when it knows of nothing from Nexus Mods', async () => {
  await add('Oak', 1)
  await mount({ nexus: nexus().api })
  await visit('library')
  await press('Check for updates')
  expect(text('.at-note')).toContain('Nothing to check')
})

test('a check marks what is newer in Library and Mods, and Update downloads it', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })
  const snow = await add('Snow', 2, '1.0', { modId: 2, fileId: 9 })
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows: [oak, snow] })
  const own = nexus()
  own.known.zip = 4
  await mount({ nexus: own.api })
  await visit('library')
  await open('Updates')
  expect(text('.at-none')).toBe('Atrium has not checked for updates yet.')
  own.known.sources = [
    source(oak.variantId),
    source(snow.variantId, { modId: 2, fileId: 9, outcome: { type: 'current' } }),
  ]
  await press('Check for updates')
  expect(sent(own)).toEqual(['checkUpdates '])
  expect(line('Updates').textContent).toBe('Updates1')
  expect(column('.name')).toEqual(['Oak'])
  expect(text('main .at-mod[data-id] .next')).toBe('→ 2.0')
  expect(button('Check for updates')!.dataset.hint).toMatch(/^Check for updates\. Last time: /)
  await visit('mods')
  expect([...document.querySelectorAll('main .at-mod[data-mod] .next')]).toHaveLength(1)

  await visit('library')
  await rightClick(query('main .at-mod[data-id]'))
  await press('Update')
  expect(own.done.at(-1)).toBe('download 1 10')
  await own.finish('1-10', { filename: 'Main file 1 2.0 2026-08-03T09-41Z aB3.zip' })
  // It goes to the mod that it updates, whatever its file is called.
  await installed()
  expect(line('Updates').textContent).toBe('Updates')
  const { variants } = await workspace()
  expect(variants.filter((v) => v.name === 'Oak')).toHaveLength(2)
  const newest = variants.find((v) => v.version === '2.0')!
  expect((await profile()).rows[0].variantId).toBe(newest.id)
})

test('a check shows how far it is, can stop, and keeps what it found before an error', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })
  const own = nexus()
  const { act: works } = own.api
  let end = (_: unknown) => {}
  own.api.act = async (action) => {
    const answer = await works(action)
    if (action.type === 'checkUpdates') await new Promise((_, reject) => (end = reject))
    return answer
  }
  await mount({ nexus: own.api })
  await visit('library')
  await press('Check for updates')
  expect(line('Updates').textContent).toBe('UpdatesChecking')
  await own.report(null, 3, 40)
  expect(line('Updates').textContent).toBe('Updates3 of 40')
  await press('Stop')
  expect(own.done.at(-1)).toBe('stop')
  expect(button('Stop')!.disabled).toBe(true)
  own.known.sources = [source(oak.variantId)]
  await act(async () => end({ code: 'LIMIT_REACHED', message: 'Try again in 9 min.' }))
  await wait()
  expect(text('.at-note')).toContain('Can’t check for updatesTry again in 9 min.')
  expect(line('Updates').textContent).toBe('Updates1')
})

test('Update all takes a free account through the pages, one after another', async () => {
  const [oak, snow] = [await add('Oak', 1), await add('Snow', 2)]
  const own = nexus({ account: async () => ({ name: 'Sam', premium: false }) })
  own.known.sources = [source(oak.variantId), source(snow.variantId, { modId: 2 })]
  own.all.downloads = [load(10, { state: 'imported', at: 1 })]
  await mount({ nexus: own.api })
  await visit('library')
  const row = query('main .at-mod[data-id]')
  await act(async () => row.click())
  await key(row, 'a', { ctrlKey: true })
  await rightClick(row)
  await press('Update')
  expect(sent(own)).toEqual(['open 1 10'])
  expect(text('.at-corner')).toContain('1 of 2: Oak')
  // The next page opens once the first download is here. A small one can be installed before this
  // window hears of it, but not one from an earlier time.
  await own.tell()
  expect(text('.at-corner')).toContain('1 of 2: Oak')
  own.all.downloads = [load(10, { state: 'imported', at: 2 })]
  await own.tell()
  expect(sent(own)).toEqual(['open 1 10', 'open 2 10'])
  expect(text('.at-corner')).toContain('2 of 2: Snow')
  expect(button('Next page')).toBeUndefined()
  await press('Stop')
  expect(document.querySelector('.at-note')).toBeNull()

  // One that is on its way needs no page.
  own.all.downloads = [load(10)]
  await own.tell()
  await open('Updates')
  await press('Update all 2')
  expect(sent(own).slice(2)).toEqual(['open 2 10'])

  // Nothing works without an account.
  await mount({ nexus: nexus({ account: async () => null }).api })
  await visit('library')
  expect(button('Check for updates')!.disabled).toBe(true)
  await visit('downloads')
  expect(labelled<HTMLInputElement>(LINK).disabled).toBe(true)
})

test('a mod without a page gets one by its file or by a link', async () => {
  const { variantId } = await add('Oak', 1)
  const own = nexus()
  const { act: works } = own.api
  own.api.act = async (action) => {
    const answer = await works(action)
    if (action.type === 'identify')
      throw { code: 'SEVERAL_PAGES', message: 'Several pages have this file.' }
    return answer
  }
  await mount({ nexus: own.api })
  await visit('library')
  await act(async () => query('main .at-mod[data-id]').click())
  await press('Find')
  expect(sent(own)).toEqual(['identify ' + variantId])
  expect(text('.page [role=alert]')).toBe('Several pages have this file.')
  own.known.sources = [source(variantId, { fileId: null, outcome: null })]
  await type(
    labelled('Link to its page on Nexus Mods'),
    'nexusmods.com/skyrimspecialedition/mods/1',
  )
  await press('Save')
  await wait(250)
  expect(sent(own)[1]).toBe(`setSource ${variantId} nexusmods.com/skyrimspecialedition/mods/1`)
  // The page is known now, so its files show up.
  expect(document.querySelector('.page')).toBeNull()
  expect(button('Install version 2.0 of Pines')).toBeDefined()
  await press('Page')
  expect(document.querySelector('.page')).not.toBeNull()
})

test('Endorse and Track act for the user, and only when pressed', async () => {
  await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })
  const own = nexus()
  own.known.answer = [1]
  await mount({ nexus: own.api })
  await visit('library')
  await act(async () => query('main .at-mod[data-id]').click())
  await wait()
  expect(own.done).toEqual(['tracked'])
  await press('Tracked')
  await press('Endorse')
  expect(own.done.slice(1)).toEqual(['track 1 false', 'endorse 1 1.0 true'])
  expect(button('Track')!.getAttribute('aria-pressed')).toBe('false')
  await press('Endorsed')
  expect(own.done.at(-1)).toBe('endorse 1 1.0 false')
  expect(button('Endorse')).toBeDefined()
})

test('an update counts for the newest version, and not once the library has it', async () => {
  const old = (await add('Oak', 1, '1.0', { modId: 1, fileId: 8 })).variantId
  const sources = [source(old)]
  expect(updatesOf((await workspace()).variants, sources).size).toBe(1)
  await add('Oak', 2, '0.9 fixed', { modId: 1, fileId: 10 })
  const { variants } = await workspace()
  const newestFirst = [...variants].sort((a) => (a.id === old ? -1 : 1))
  expect(updatesOf(newestFirst, sources).size).toBe(0)
  expect(updatesOf(newestFirst, undefined).size).toBe(0)
})

test('a short call does not wait for the library, but the next library call waits for it', async () => {
  const done: string[] = []
  const slow = (name: string, ms: number) => async () => {
    await new Promise((resolve) => setTimeout(resolve, ms))
    done.push(name)
  }
  const all = [queued(slow('check', 40)), ahead(slow('pause', 60)), queued(slow('save', 1))]
  await Promise.all(all)
  expect(done).toEqual(['check', 'pause', 'save'])
  await expect(ahead(async () => Promise.reject(Error('No')))).rejects.toThrow('No')
  await queued(slow('after', 1))
  expect(done.at(-1)).toBe('after')
})
