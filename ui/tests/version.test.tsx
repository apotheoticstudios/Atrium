// The bridge answers what only reads. It never changes files of a game, so the tests do as if.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { beforeEach, expect, test, vi } from 'vitest'
import type { DeploymentState } from '../deployment'
import type { Answers, Desk, VersionDownload, VersionState } from '../requests'
import {
  app,
  bridge,
  button,
  deployment,
  desk,
  dispatch,
  key,
  launcher,
  mount,
  press,
  query,
  text,
  twoMods,
  visit,
  wait,
} from './app'

let now: Partial<VersionState>
let load: Partial<VersionDownload>
let sent: [type: string, more?: unknown][]
let answer: (type: string) => unknown
const changes = [
  'changeVersion',
  'changeBack',
  'deleteOldVersion',
  'updateVersion',
  'downloadVersion',
  'openSteam',
]
const own: Desk = {
  ...desk,
  ask: async (type, more) => {
    if (changes.includes(type)) {
      sent.push(more ? [type, more] : [type])
      return answer(type) as Answers[typeof type]
    }
    const real = await desk.ask(type, more)
    if (type === 'versionDownload') return { ...(real as object), ...load } as never
    return (type === 'gameVersion' ? { ...(real as object), ...now } : real) as never
  },
}
const kept = { from: '1.6.1170', bytes: 5 << 20, fits: true, changed: [] }
const versionRow = () =>
  [...document.querySelectorAll('.at-set > .row')].find((row) =>
    row.textContent!.startsWith('Version'),
  )!
const option = (version: string) => query<HTMLButtonElement>(`.opt[value="${version}"]`)
const pane = () => text('.at-ver .pane')

beforeEach(async () => {
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: async (line: string) => sent.push(['copied', line]) },
  })
  now = { version: '1.6.1170', refusal: null, update: { idle: true, done: 0, total: 0 } }
  load = {}
  sent = []
  answer = () => null
  await launcher(null, { type: 'demo' })
})

test('the row says why the version cannot change, and Atrium does not change it then', async () => {
  now = {}
  await mount({ desk: own })
  await visit('settings')
  expect(versionRow().textContent).toContain('The demo folder has no version to change')
  expect(button('Change version')!.disabled).toBe(true)
  for (const [type, more] of [
    ['changeVersion', { version: '1.5.97' }],
    ['changeBack', { anyway: false }],
    ['updateVersion', {}],
  ] as const)
    await expect(desk.ask(type, more)).rejects.toMatchObject({ code: 'VERSION_FIXED' })
})

test('another version comes from Steam, and goes back again', async () => {
  const files = [['Root/skse64_loader.exe', [1, 2, 3]]]
  const details = { name: 'Loader', version: '1.0', category: '', author: '' }
  const { variantId } = await bridge({ fixture: 7, details, files })
  await dispatch({
    type: 'save',
    target: { id: 'default', revision: 1 },
    rows: [{ variantId, enabled: true }],
  })
  await mount({ desk: own })
  await visit('settings')
  await press('Change version')
  expect(option('1.6.1170').disabled).toBe(true)
  expect(option('1.6.640').getAttribute('aria-checked')).toBe('true')
  expect(pane()).toContain('Mods are made for certain versions of Skyrim.')
  await wait(200)
  expect(pane()).toContain('1 mod of this profile does not fit 1.6.640: Loader')
  await key(option('1.6.640'), 'ArrowDown')
  expect(document.activeElement).toBe(option('1.5.97'))
  await wait(200)
  expect(pane()).toContain('does not fit 1.5.97')

  // Steam writes into its own folder and its log.
  await press('Next')
  await wait(100)
  const manifests = ['7848722008564294070', '8702665189575304780', '2289561010626853674']
  const commands = manifests.map((id, i) => `download_depot 489830 ${489831 + i} ${id}`)
  await press('Copy the lines for the console of Steam')
  expect(sent.at(-1)).toEqual(['copied', commands.join('\n')])
  expect(pane()).toContain('Steam has to be open and signed in')
  expect(button('Download')!.disabled).toBe(true)
  await press('Open Steam')
  expect(sent.at(-1)).toEqual(['openSteam', { page: 'main' }])
  load.steam = true
  await wait(1200)
  expect(pane()).not.toContain('Steam has to be open')
  answer = () => {
    throw { code: 'STEAM_CLOSED', message: 'Steam has to be open first' }
  }
  await press('Download')
  await wait(50)
  expect(pane()).toContain('Steam has to be open first')
  answer = () => null
  await press('Download')
  expect(sent.at(-1)).toEqual(['downloadVersion', { version: '1.5.97' }])
  expect(pane()).toBe('Waiting for Steam')
  // Closing the window does not make it ask twice.
  await press('Close')
  await press('Change version')
  await press('Next')
  await wait(100)
  expect(pane()).toBe('Waiting for Steam')
  vi.setSystemTime(Date.now() + 31_000)
  await wait(1200)
  expect(pane()).toContain('Steam did not begin. You have to be signed in to Steam.')
  await press('Download')
  const part = (state: 'waiting' | 'downloading' | 'done') => ({ command: '', state })
  load = {
    steam: true,
    bytes: 15_345_519_558,
    parts: [part('downloading'), part('downloading'), part('downloading')],
  }
  await wait(1200)
  expect(pane()).toBe('Steam is downloading Skyrim0 of 3 parts done, 14.3 GB in total')
  load = { ...load, bytes: null, parts: [part('downloading'), part('done'), part('downloading')] }
  await wait(1200)
  expect(pane()).toBe('Steam is downloading Skyrim1 of 3 parts done')
  expect(button('Next')!.disabled).toBe(true)
  load = {}
  vi.useRealTimers()
  const at = new Date(Date.now() - new Date().getTimezoneOffset() * 60_000)
  const time = at.toISOString().slice(0, 19).replace('T', ' ')
  const lines = manifests.map((manifest, i) => {
    const depot = `depot_${489831 + i}`
    const folder = join(app.dir, 'Steam/steamapps/content/app_489830', depot)
    mkdirSync(folder, { recursive: true })
    writeFileSync(join(folder, 'file'), 'made up')
    return `[${time}] Depot download complete : "C:\\Steam\\${depot}" (manifest ${manifest})\n`
  })
  mkdirSync(join(app.dir, 'Steam/logs'))
  writeFileSync(join(app.dir, 'Steam/logs/console_log.txt'), lines.join(''))
  await wait(1200)
  expect(pane()).toBe('Skyrim 1.5.97 is downloaded')
  // Nothing is lost by closing it.
  await press('Close')
  await press('Change version')
  expect(option('1.5.97').getAttribute('aria-checked')).toBe('true')
  await press('Next')
  await wait(100)

  now.steam = true
  await press('Next')
  await wait(100)
  expect(pane()).toContain('1.6.1170 becomes 1.5.97')
  expect(pane()).toContain('Steam has to be closed first')
  expect(button('Change version')!.disabled).toBe(true)
  now.steam = false
  await press('Close Steam')
  expect(sent.at(-1)).toEqual(['openSteam', { page: 'exit' }])
  await wait(1200)
  answer = () => {
    throw { code: 'CANCELLED', message: 'Cancelled.' }
  }
  await press('Change version')
  expect(pane()).toContain('Stopped. Nothing was changed.')
  answer = () => {
    now = { ...now, version: '1.5.97', kept }
    return null
  }
  await press('Change version')
  await wait(200)
  expect(sent.at(-1)).toEqual(['changeVersion', { version: '1.5.97' }])
  expect(pane()).toContain('Skyrim is now 1.5.97')
  expect(button('Close')).toBeUndefined()
  await press('Done')
  expect(versionRow().textContent).toContain('1.5.97Changed from 1.6.1170')

  // The way back, first past Steam and then past a file that something else changed.
  answer = (type) => {
    if (type === 'changeBack')
      throw { code: 'STEAM_RUNNING', message: 'Steam has to be closed first' }
    return null
  }
  await press('Change back')
  await wait(200)
  expect(versionRow().textContent).toContain('Steam has to be closed first')
  now.kept = { ...kept, changed: ['Data/Skyrim.esm'] }
  await press('Close Steam')
  expect(versionRow().querySelector('[role=alert]')).toBeNull()
  answer = () => {
    now = { ...now, version: '1.6.1170', kept: null }
    return null
  }
  await visit('mods')
  await visit('settings')
  await press('Change back')
  expect(text('dialog')).toContain('Something else changed 1 file of Skyrim since then')
  await press('Change back')
  await wait(200)
  expect(sent.at(-1)).toEqual(['changeBack', { anyway: true }])
  expect(versionRow().textContent).not.toContain('Changed from')
})

test('mods leave the folder of Skyrim first', async () => {
  await twoMods()
  await launcher({ id: 'default', revision: 2 }, { type: 'bindDemo' })
  // Only a real folder of Skyrim counts as one, so the demo has to pretend.
  const real = async (state: Promise<DeploymentState>) => ({ ...(await state), game: true })
  await mount({
    desk: own,
    deployment: {
      ...deployment,
      status: () => real(deployment.status()),
      apply: (id) => real(deployment.apply(id)),
    },
  })
  await press('Deploy')
  await visit('settings')
  await press('Change version')
  expect(document.querySelector('.at-ver')).toBeNull()
  expect(versionRow().textContent).toContain('Mods are still in this folder. Purge them first.')
  await press('Purge')
  await wait(200)
  expect(pane()).toContain('Atrium found no mod in this profile that does not fit 1.6.640')
})

test('the newest version comes from an update in Steam', async () => {
  now.kept = { ...kept, from: '1.5.97' }
  await mount({ desk: own })
  await visit('settings')
  await press('Change version')
  expect(option('1.5.97').disabled).toBe(true)
  await act(async () => option('newest').click())
  expect(pane()).toContain('Atrium can only check the mods after the update')
  await press('Next')
  expect(document.querySelectorAll('.at-ver .steps li')).toHaveLength(2)
  await press('Update in Steam')
  expect(sent.at(-1)).toEqual(['updateVersion'])
  // Atrium cannot tell whether Steam even began.
  await wait(1200)
  expect(pane()).toBe('Steam is working')
  now = { ...now, steam: true, update: { idle: false, done: 1, total: 4 } }
  await press('Check again')
  await wait(100)
  expect(pane()).toBe('Steam is updating Skyrim')
  expect(query('.at-verbar').getAttribute('aria-valuenow')).toBe('25')
  now.update = { idle: true, done: 0, total: 0 }
  await press('Check again')
  await wait(200)
  expect(pane()).toContain('Steam is done, and Skyrim is still 1.6.1170')
  await press('Done')

  // Without a pause that Atrium saw, only another version is a sign.
  now.steam = false
  await press('Change version')
  await press('Next')
  await press('Update in Steam')
  now = { ...now, version: '1.7.104', kept: { ...kept, fits: false } }
  await press('Check again')
  await wait(300)
  expect(pane()).toContain('Skyrim is now 1.7.104')
  expect(pane()).toContain('Atrium found no mod in this profile that does not fit 1.7.104')
  await press('Done')
  expect(button('Change back')).toBeUndefined()
  await press('Change version')
  expect(versionRow().textContent).toContain('Delete them first.')
  await press('Delete')
  answer = () => {
    now.kept = null
    return null
  }
  await press('Delete')
  await wait(200)
  expect(sent.at(-1)).toEqual(['deleteOldVersion'])
  expect(button('Delete old files')).toBeUndefined()
})

test('a change that stopped in between only offers the way back', async () => {
  now = { ...now, version: null, stopped: '1.5.97' }
  await mount({ desk: own })
  await visit('settings')
  expect(button('Change version')).toBeUndefined()
  expect(versionRow().textContent).toContain('The change to 1.5.97 stopped in between.')
  answer = () => {
    now = { ...now, version: '1.6.1170', stopped: null }
    return null
  }
  await press('Put back')
  await wait(200)
  expect(sent).toEqual([['changeBack', { anyway: false }]])
  expect(versionRow().querySelector('[role=alert]')).toBeNull()
})
