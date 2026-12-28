import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { beforeEach, expect, test } from 'vitest'
import type { DeploymentApi, DeploymentState } from '../deployment'
import type { LauncherApi, LaunchState } from '../launcher'
import type { Progress } from '../types'
import {
  add,
  app,
  button,
  deployment as api,
  dispatch,
  field,
  launcher,
  link,
  mount,
  press,
  profile,
  query,
  saved,
  text,
  twoMods,
  type,
  visit,
  wait,
} from './app'

const at = (name: string) => join(app.dir, 'test-data', name)
const read = (name = 'pine.txt') => readFileSync(at(name), 'utf8')
const write = (name: string, text: string) => writeFileSync(at(name), text)
const deploy = () => text('.at-deploy')
beforeEach(async () => {
  write('pine.txt', 'BASE')
  write('notes.txt', 'UNRELATED')
  await twoMods()
})

test('one press deploys, another profile takes over, and a purge puts everything back', async () => {
  await mount()
  expect(button('Purge mods')!.disabled).toBe(true)
  await press('Deploy')
  // Without a folder, the first press asks for one and then goes on by itself.
  expect(text('.at-note')).toContain('Can’t deploy')
  expect(read()).toBe('BASE')
  await press('Choose folder')
  expect(read()).toBe('2')
  expect(deploy()).toBe('Deployed')
  expect(document.querySelector('.at-note')).toBeNull()

  await visit('profiles')
  await press('Duplicate')
  await press('Create')
  await visit('conflicts')
  await press('Oak')
  expect(deploy()).toBe('Deploy')
  // What is not saved yet is a part of it.
  await press('Deploy')
  expect(read()).toBe('1')
  await mount()
  expect(deploy()).toBe('Deployed')
  await press('Purge mods')
  expect(read()).toBe('BASE')
  expect(read('notes.txt')).toBe('UNRELATED')
  expect(deploy()).toBe('Deploy')
})

test('the button counts what changed since the last deploy', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  await press('Oak')
  await saved()
  expect(button('Deploy')!.dataset.hint).toBe('Deploy 1 change')
  expect(query('main .at-mod [aria-label=Disabled]').dataset.hint).toBe('Disabled')
  await press('Deploy')
  expect(deploy()).toBe('Deployed')
  await visit('profiles')
  expect(text('.at-card .more')).toContain('Up to date')
})

test('an outside change is only replaced when asked, and comes back with the purge', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  write('pine.txt', 'MINE')
  await press('Oak')
  await press('Deploy')
  expect(text('.at-note')).toContain('1 file changed outside Atrium')
  expect(deploy()).toBe('Can’t deploy')
  expect(read()).toBe('MINE')
  await press('Replace them')
  expect(read()).toBe('2')
  await press('Purge mods')
  expect(read()).toBe('MINE')
})

test('a purge can leave an outside change where it is', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  write('pine.txt', 'MINE')
  await press('Purge mods')
  expect(read()).toBe('MINE')
  await press('Keep the changes')
  expect(read()).toBe('MINE')
  expect((await api.status()).deployed).toBeNull()
})

test('a deploy shows how far it is, and stops only while that still works', async () => {
  let notify!: (progress: Progress) => void
  let go!: () => void
  let fail!: (err: unknown) => void
  let cancels = 0
  await api.choose()
  await mount({
    deployment: {
      ...api,
      apply: (id) =>
        new Promise<void>((resolve, reject) => ([go, fail] = [resolve, reject])).then(() =>
          api.apply(id),
        ),
      progress: async (listener) => {
        notify = listener
        return () => {}
      },
      cancel: async () => {
        cancels++
      },
    },
  })
  const report = (stage: string, done: number, total: number, cancellable: boolean) =>
    act(async () => notify({ stage, done, total, cancellable }))
  await press('Deploy')
  await report('Copying files', 1, 2, true)
  expect(deploy()).toBe('Deploying 55%')
  await act(async () => expect(app.guard!(() => {})).toBe(true))
  expect(text('.at-note')).toContain('still working')
  await press('Deploying 55%')
  expect(cancels).toBe(1)
  expect(deploy()).toBe('Cancelling')
  await act(async () => fail({ code: 'CANCELLED', message: 'Cancelled. Nothing was changed.' }))
  await wait()
  expect(deploy()).toBe('Deploy')
  expect(read()).toBe('BASE')

  await press('Deploy')
  await report('Moving files into place', 1, 2, false)
  expect(query<HTMLButtonElement>('.at-deploy').disabled).toBe(true)
  // The number never goes back.
  await report('Checking files', 0, 9, true)
  expect(deploy()).toBe('Deploying 86%')
  await act(async () => go())
  await wait()
  expect(deploy()).toBe('Deployed')
  expect(read()).toBe('2')
})

test('an interrupted deploy is undone at the next start, or says what is in the way', async () => {
  const idle: DeploymentState = {
    ...{ folder: '/test', missing: false, deployed: null },
    ...{ managed: 0, released: [], recovery: null },
  }
  const recovery = { id: 'op', paths: ['a.txt'], review: false }
  let now: DeploymentState = { ...idle, recovery }
  let fails = true
  const fake: DeploymentApi = {
    ...api,
    status: async () => now,
    recover: async () => {
      if (!fails) return (now = idle)
      now = { ...idle, recovery: { ...recovery, review: true } }
      throw { code: 'NEEDS_REVIEW', message: 'a.txt is in use.' }
    },
  }
  await mount({ deployment: fake })
  expect(text('.at-note')).toContain('The last deploy is not undone yet')
  expect(text('.at-note')).toContain('a.txt is in use.')
  expect(deploy()).toBe('Can’t deploy')
  fails = false
  await press('Try again')
  expect(text('.at-note')).toContain('Atrium put the folder back to how it was before.')
  expect(deploy()).toBe('Deploy')
})

test('a missing folder can be put back or given up', async () => {
  const folder = join(app.dir, 'test-data')
  await api.choose()
  await mount()
  await press('Deploy')
  renameSync(folder, folder + '-aside')
  await press('Purge mods')
  expect(text('.at-note')).toContain('The deploy folder is gone')
  renameSync(folder + '-aside', folder)
  await press('Try again')
  expect(deploy()).toBe('Deployed')

  renameSync(folder, folder + '-aside')
  await press('Purge mods')
  await press('Stop using it')
  expect((await api.status()).folder).toBeNull()
  // The folder that went away keeps the deployed copy.
  expect(readFileSync(join(folder + '-aside', 'pine.txt'), 'utf8')).toBe('2')
})

test('Settings sets up the demo, and its folder is only changed after a purge', async () => {
  // Windows has no demo button, because it can find the real game.
  const mac: LauncherApi = async (target, action) => {
    const state = await launcher(target, action)
    return state && { ...state, platform: 'macOS' }
  }
  await mount({ launcher: mac })
  const demo = join(app.dir, 'library.demo', 'Data', 'pine.txt')
  await visit('settings')
  await press('Use demo')
  expect(text('.at-set')).toContain('Demo folder')
  await mount({ launcher: mac })
  await press('Deploy')
  expect(readFileSync(demo, 'utf8')).toBe('2')
  await visit('settings')
  await press('Change the deploy folder')
  expect(text('.at-set [role=alert]')).toContain('Purge them first.')
  await press('Purge')
  expect(existsSync(demo)).toBe(false)
  expect(document.querySelector('.at-set [role=alert]')).toBeNull()
  await press('Change the deploy folder')
  expect((await api.status()).folder).toBe(join(app.dir, 'test-data'))
  await press('Light')
  expect(document.documentElement.dataset.theme).toBe('light')
})

test('saves go in and out of one profile and stay out of the others', async () => {
  mkdirSync(join(app.dir, 'incoming'))
  mkdirSync(join(app.dir, 'export'))
  writeFileSync(join(app.dir, 'incoming', 'slot.ess'), 'save bytes')
  writeFileSync(join(app.dir, 'incoming', 'notes.txt'), 'private')
  await dispatch({ type: 'create', name: 'Other' })
  await mount()
  await visit('profiles')
  // This one is not open.
  await press('Edit Default')
  expect(button('Export Saves')!.disabled).toBe(true)
  await press('Import Saves')
  expect(text('dialog .at-facts li')).toContain('1 file')
  await press('Export Saves')
  const files = readdirSync(join(app.dir, 'export'), { recursive: true, withFileTypes: true })
  expect(files.filter((f) => f.isFile()).map((f) => f.name)).toEqual(['slot.ess'])
  await press('Cancel')
  expect(text('.at-card .more')).toContain('SavesNone')
  await press('Edit Other')
  expect(button('Export Saves')!.disabled).toBe(true)
  await type(field('Name'), 'Second')
  await press('Save')
  expect((await profile('Second')).rows).toEqual([])
})

const ready: LaunchState = {
  ...{ platform: 'Windows', checks: [], blockers: 0, report: null, data: null },
  game: { folder: 'C:\\Skyrim', runtime: '1.6.1170', source: 'steam', skse: true, valid: true },
  tools: [
    { id: 'x', name: 'SSEEdit', path: 'C:\\SSEEdit.exe', status: 'ready' },
    { id: 'n', name: 'Nemesis', path: 'C:\\Nemesis.exe', status: 'missing' },
  ],
}

test('Launch checks first, and starts Skyrim only when nothing is in the way', async () => {
  const sent: string[] = []
  let now: LaunchState = {
    ...ready,
    blockers: 2,
    checks: [
      { label: 'Game folder', detail: 'Readable', level: 'ok' },
      { label: 'Lost.esp', detail: 'Needs Gone.esm.', level: 'blocked' },
      { label: 'Other.esp', detail: 'Needs Gone.esm.', level: 'blocked' },
    ],
  }
  const fake: LauncherApi = async (_, action) => {
    sent.push(action.type)
    return now
  }
  await mount({ launcher: fake })
  await press('Launch')
  expect(text('.at-note')).toContain('Can’t launch, 2 problems')
  expect(text('.at-note')).toContain('Lost.esp: Needs Gone.esm.')
  expect(sent).not.toContain('runGame')
  await press('Show in Plugins')
  expect(link('plugins').getAttribute('aria-current')).toBe('page')
  now = ready
  await press('Launch')
  expect(sent.slice(-2)).toEqual(['check', 'runGame'])
  expect(document.querySelector('.at-note')).toBeNull()
})

test('tools run, stay in the order of the person and can be pinned next to Launch', async () => {
  let now = ready
  const sent: unknown[] = []
  const fake: LauncherApi = async (_, action) => {
    if (action.type !== 'status') sent.push(action)
    if (action.type === 'removeTool')
      now = { ...now, tools: now.tools.filter((tool) => tool.id !== action.id) }
    // The person said no in the question of Windows.
    return action.type === 'runTool' && action.id === 'n' ? null : now
  }
  await mount({ launcher: fake })
  await visit('tools')
  expect(button('Run Nemesis')).toBeUndefined()
  expect(text('main')).toContain('Editing plugins')
  await press('Pin SSEEdit')
  await press('Run SSEEdit')
  expect(sent).toEqual([{ type: 'runTool', id: 'x' }])
  expect(text('[data-id=x] .last')).toMatch(/\d\d:\d\d/)
  await mount({ launcher: fake })
  // It is still pinned after a restart.
  expect(query('.at-pins [aria-label="Run SSEEdit"]')).toBeDefined()
  await visit('tools')
  await press('Remove SSEEdit')
  expect(document.querySelector('.at-pins [aria-label="Run SSEEdit"]')).toBeNull()
  expect(text('.at-pinned')).toBe('Pinned 1/4')
})

test('a version that another mod replaces in the library keeps the deploy honest', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  await add('Oak', 3, '2.0')
  await mount()
  await visit('library')
  await press('Version in Default: 1.0')
  await press('2.0')
  await saved()
  expect(button('Deploy')!.dataset.hint).toBe('Deploy 1 change')
})
