import { act } from 'react'
import { expect, test } from 'vitest'
import { updatesOf } from '../features/nexus'
import type { NexusAction, Source } from '../nexus'
import { ahead, queued } from '../queue'
import { add, button, column, dispatch, field, key, labelled, link, mount, press } from './app'
import {
  load as workspace,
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

const rows = () => [...document.querySelectorAll('.at-loads li .what')].map((el) => el.textContent)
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
/** Library with these downloads in it. */
async function downloads(own: ReturnType<typeof nexus>) {
  await mount({ nexus: own.api })
  await visit('library')
  await open('Downloads')
}
const paste = async (text: string) => {
  const event = new Event('paste', { bubbles: true, cancelable: true })
  Object.assign(event, { clipboardData: { getData: () => text } })
  await act(async () => labelled('Paste a download link from Nexus Mods').dispatchEvent(event))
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

test('Downloads shows every state, and each can go on or go away', async () => {
  const own = nexus()
  const error = { code: 'OFFLINE', message: 'Can’t reach Nexus Mods.' }
  own.all.downloads = [
    load(1, { name: 'Oak', state: 'paused', done: 1024, total: 4096 }),
    load(2, { name: 'Snow', state: 'failed', error }),
    load(3, { name: 'Moss', state: 'finished', done: 2048, total: 2048 }),
    load(4, { name: '', version: '' }),
  ]
  await downloads(own)
  expect(line('Downloads').textContent).toBe('Downloads1')
  expect(line('Downloads').getAttribute('aria-description')).toBe('1 file to import')
  expect(rows()).toEqual([
    'Oak 2.0Paused at 1 KB of 4 KB',
    'Snow 2.0Can’t reach Nexus Mods.',
    'Moss 2.02 KB',
    'Mod 1 Waiting',
  ])
  await press('Resume Oak')
  await own.report('1-1', 2048, 4096)
  expect(rows()[0]).toBe('Oak 2.02 KB of 4 KB')
  expect(query('.at-loads [role=progressbar]').getAttribute('aria-valuenow')).toBe('50')
  await own.report('1-1', 4096, 4096)
  expect(rows()[0]).toBe('Oak 2.0Checking the file')
  await press('Pause Oak')
  await press('Try again Snow')
  expect(rows()[1]).toBe('Snow 2.0Waiting')

  // The focus stays near a row that goes away.
  await press('Cancel Oak')
  expect(document.activeElement!.getAttribute('aria-label')).toBe('Pause Snow')
  await press('Cancel Snow')
  await press('Cancel Mod 1')
  await press('Delete Moss')
  expect(text('.at-loads')).toContain('No downloads.')
  expect(document.activeElement).toBe(labelled('Paste a download link from Nexus Mods'))
  expect(button('Clear')).toBeUndefined()
  expect(button('Watch folder')!.disabled).toBe(true)
  expect(own.done).toEqual([
    'resume 1-1',
    'pause 1-1',
    'resume 1-2',
    'remove 1-1',
    'remove 1-2',
    'remove 1-4',
    'remove 1-3',
  ])
})

test('all complete files are imported in a row, or cleared after a question', async () => {
  const own = nexus()
  own.all.downloads = [
    load(1, { filename: 'Oak-1-1-0-1600000001.zip', state: 'finished' }),
    load(2, { filename: 'Snow-1-1-0-1600000002.zip', state: 'finished' }),
  ]
  await downloads(own)
  await press('Import all')
  expect(text('dialog h2')).toBe('Import mod')
  expect(text('dialog')).toContain('1 of 2')
  await press('Import')
  await wait(100)
  expect(text('dialog')).toContain('2 of 2')
  await press('Cancel')
  const { variants } = await workspace()
  // The number of the file comes from the download, not from its name.
  expect(variants.map((v) => v.archive!.nexus)).toEqual([{ modId: 1, fileId: 1 }])

  await own.tell()
  expect(rows()[0]).toContain('already in the library')
  await press('Clear')
  expect(text('dialog')).toContain('2 files are not imported yet')
  await press('Cancel')
  expect(rows()).toHaveLength(2)
  await press('Clear')
  await press('Clear')
  expect(rows()).toHaveLength(0)
  expect(sent(own)).toEqual(['importAll', 'clear'])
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
  const input = labelled<HTMLInputElement>('Paste a download link from Nexus Mods')
  expect(input.value).toBe('')
  await type(input, 'https://example.com')
  await act(async () => input.form!.requestSubmit())
  await wait()
  expect(text('.at-loads [role=alert]')).toBe('Atrium does not know this kind of link.')
  // It can be put right.
  expect(input.value).toBe('https://example.com')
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
  expect(rows()).toHaveLength(1)
  await press('Open page Pines')
  expect(own.done.at(-1)).toBe('openPage 1 10')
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
  expect(text('.at-loads [role=alert]')).toContain('must use local directories')
  broken = false
  await press('Try again')
  expect(text('.at-loads')).toContain('No downloads.')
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
  expect(field('Name').value).toBe('Oak')
  expect(field('Version').value).toBe('2.0')
  expect(field('Add to').value).toBe('default')
  await press('Import')
  await saved()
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

test('several updates at once need Premium, and nothing works without an account', async () => {
  const [oak, snow] = [await add('Oak', 1), await add('Snow', 2)]
  const own = nexus({ account: async () => ({ name: 'Sam', premium: false }) })
  own.known.sources = [source(oak.variantId), source(snow.variantId, { modId: 2 })]
  await mount({ nexus: own.api })
  await visit('library')
  const row = query('main .at-mod[data-id]')
  await act(async () => row.click())
  await key(row, 'a', { ctrlKey: true })
  await rightClick(row)
  expect(button('Update')!.disabled).toBe(true)
  expect(button('Update')!.dataset.hint).toBe('Only Premium accounts can download several at once')

  await mount({ nexus: nexus({ account: async () => null }).api })
  await visit('library')
  expect(button('Check for updates')!.disabled).toBe(true)
  await open('Downloads')
  expect(labelled<HTMLInputElement>('Paste a download link from Nexus Mods').disabled).toBe(true)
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
  expect(button('Install version 2.0')).toBeDefined()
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
