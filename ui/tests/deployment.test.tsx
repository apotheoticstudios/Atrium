import { execFileSync } from 'node:child_process'
import {
  existsSync,
  mkdirSync,
  readdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { App } from '../App'
import type { DeploymentApi, DeploymentState, Issue } from '../deployment'
import type { LauncherApi } from '../launcher'
import type { Dispatch, Progress, Row } from '../types'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
HTMLDialogElement.prototype.showModal = function () {
  this.open = true
}
HTMLDialogElement.prototype.close = function () {
  this.open = false
}
let dir: string
let root: Root | undefined
let other: string
let rows: Row[]
// Real storage and real files. Each call reopens the database, as a restart would.
function bridge(request: unknown) {
  const binary = process.platform === 'win32' ? 'bridge.exe' : 'bridge'
  const out = execFileSync(resolve('target/debug/examples', binary), [dir, 'library'], {
    encoding: 'utf8',
    input: JSON.stringify(request),
  })
  const result = JSON.parse(out)
  if (result.Err) throw result.Err
  return result.Ok
}
const dispatch: Dispatch = async (action) => bridge(action)
const send = async (deployment: unknown) => bridge({ deployment })
const api: DeploymentApi = {
  status: () => send({ type: 'status' }),
  choose: () => send({ type: 'choose' }),
  preview: (target) => send({ type: 'preview', target }),
  apply: (id) => send({ type: 'apply', id }),
  resolve: (id, path, action) => send({ type: 'resolve', id, path, action }),
  recover: (id) => send({ type: 'recover', id }),
  forget: () => send({ type: 'forget' }),
  progress: async () => () => {},
  cancel: async () => {},
}
const read = (name: string) => readFileSync(join(dir, 'test-data', name), 'utf8')
const write = (name: string, text: string) => writeFileSync(join(dir, 'test-data', name), text)
const text = (css: string) => document.querySelector(css)?.textContent ?? ''
const button = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (b) => b.getAttribute('aria-label') === label || b.textContent?.trim() === label,
  )
async function press(label: string) {
  const found = button(label)
  if (!found || found.disabled) throw Error('Missing or disabled button ' + label)
  await act(async () => found.click())
}
async function apply() {
  await press('Apply 1 change…')
  await press('Apply 1 change')
}
async function mount(deployment = api, launcher?: LauncherApi) {
  await act(async () => root?.unmount())
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  await act(async () =>
    root!.render(<App dispatch={dispatch} deployment={deployment} launcher={launcher} />),
  )
}
beforeEach(async () => {
  // Windows may give a shortened path here, such as C:\Users\RUNNER~1. Atrium shows the full one.
  dir = realpathSync.native(mkdtempSync(join(tmpdir(), 'atrium-deploy-')))
  mkdirSync(join(dir, 'test-data'))
  write('pine.txt', 'BASE')
  write('notes.txt', 'UNRELATED')
  // Both mods supply pine.txt: Oak writes "1" and Snow writes "2". The last one wins.
  rows = ['Oak', 'Snow'].map((name, i) => {
    const details = { name, version: '1.0', category: '', author: '' }
    return { variantId: bridge({ fixture: i + 1, details }).variantId, enabled: true }
  })
  bridge({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  other = bridge({ type: 'create', name: 'Reversed' }).selectedId
  bridge({ type: 'save', target: { id: other, revision: 1 }, rows: [...rows].reverse() })
  bridge({ type: 'select', id: 'default' })
  await mount()
  await press('Deployment')
})
afterEach(async () => {
  await act(async () => root?.unmount())
  root = undefined
  rmSync(dir, { recursive: true, force: true })
})

test('deploys, switches across restarts and purges, and writes only once confirmed', async () => {
  expect(button('Preview deploy')!.disabled).toBe(true)
  await press('Choose folder')
  await press('Preview deploy')
  expect(document.activeElement?.textContent).toBe('Preview: Deploy Default')
  expect(text('[aria-labelledby=dp-review]')).toContain('Snow 1.0')
  await press('Apply 1 change…')
  await press('Cancel')
  expect(read('pine.txt')).toBe('BASE')
  await apply()
  expect(read('pine.txt')).toBe('2')
  expect(document.activeElement?.textContent).toBe('Default is deployed.')
  for (const [id, winner] of [
    [other, '1'],
    ['default', '2'],
  ]) {
    bridge({ type: 'select', id })
    await mount()
    await press('Deployment')
    await press('Preview switch')
    await apply()
    expect(read('pine.txt')).toBe(winner)
  }
  await press('Preview update')
  expect(text('[aria-labelledby=dp-review]')).toContain('already matches this profile')
  expect(button('Apply…')).toBeUndefined()
  await press('Profiles')
  await press('Delete Reversed')
  await press('Delete profile')
  await press('Deployment')
  await press('Preview purge')
  await apply()
  expect(read('pine.txt')).toBe('BASE')
  expect(read('notes.txt')).toBe('UNRELATED')
})

test('an outside edit blocks a purge until it is kept, and is the original once managed again', async () => {
  await press('Choose folder')
  await press('Preview deploy')
  await apply()
  write('pine.txt', 'MINE')
  await press('Preview purge')
  expect(text('[aria-labelledby=dp-blockers]')).toContain('pine.txt')
  expect(button('Apply 1 change…')!.disabled).toBe(true)
  await press('Keep my edit: pine.txt')
  await press('Cancel')
  expect((await api.status()).released).toEqual([])
  await press('Keep my edit: pine.txt')
  await press('Keep change')
  await press('Apply…')
  await press('Apply')
  expect(read('pine.txt')).toBe('MINE')
  expect(text('.dp-done')).toContain('apart from the edits you kept')
  await press('Preview deploy')
  expect(button('Apply 1 change…')!.disabled).toBe(true)
  await press('Manage again: pine.txt')
  await press('Manage path')
  await apply()
  expect(read('pine.txt')).toBe('2')
  await press('Preview purge')
  await apply()
  expect(read('pine.txt')).toBe('MINE')
})

test('shows how far a task is, and cancels it only while that still works', async () => {
  let notify!: (progress: Progress) => void
  let go!: () => void
  let fail!: (err: unknown) => void
  let cancels = 0
  const held = () => new Promise<void>((resolve, reject) => ([go, fail] = [resolve, reject]))
  await mount({
    ...api,
    preview: (target) => held().then(() => api.preview(target)),
    apply: (id) => held().then(() => api.apply(id)),
    progress: async (listener) => {
      notify = listener
      return () => {}
    },
    cancel: async () => {
      cancels++
    },
  })
  const report = (stage: string, done: number, total: number, cancellable: boolean) =>
    act(async () => notify({ stage, done, total, cancellable }))
  const bar = () => document.querySelector<HTMLProgressElement>('.dp-task progress')
  await press('Deployment')
  await press('Choose folder')
  await press('Preview deploy')
  expect(text('.dp-task')).toBe('Checking files…')
  await report('Checking files', 1200, 4000, true)
  expect(text('.dp-task')).toContain('1,200 of 4,000 files')
  expect(bar()!.position).toBe(0.3)
  await press('Cancel')
  expect(cancels).toBe(1)
  expect(button('Cancelling…')!.disabled).toBe(true)
  await act(async () => fail({ code: 'CANCELLED', message: 'Cancelled. Nothing was changed.' }))
  expect(document.activeElement?.className).toBe('dp-done')
  expect(document.activeElement?.textContent).toBe('Cancelled. Nothing was changed.')
  expect(document.querySelector('main [role=alert]')).toBeNull()
  await report('Checking files', 1300, 4000, true)
  expect(document.querySelector('.dp-task')).toBeNull()

  await press('Preview deploy')
  expect(bar()).toBeNull()
  await act(async () => go())
  await apply()
  await report('Copying files', 0, 1, true)
  await press('Cancel')
  // This click came too late, so the deployment goes on and says so.
  await report('Moving files into place', 0, 1, false)
  expect(text('.dp-task')).toBe('Moving files into place. Keep Atrium open…0 of 1 file')
  await report('Cleaning up', 0, 0, false)
  expect(text('.dp-task')).toBe('Cleaning up. Keep Atrium open…')
  expect(bar()!.position).toBe(-1)
  await act(async () => go())
  expect(text('.dp-done')).toBe('Default is deployed.')
  expect(read('pine.txt')).toBe('2')
})

test('settles every outside edit at once, but only after a confirmation', async () => {
  const issue = (path: string, action: Issue['action']): Issue => ({
    code: 'EXTERNAL_CHANGE',
    path,
    message: 'A managed file changed outside Atrium.',
    expected: null,
    actual: 'b'.repeat(64),
    action,
  })
  const settled: unknown[] = []
  let blockers = [issue('a.esp', 'keep'), issue('b.esp', 'keep'), issue('c.esp', 'reclaim')]
  let cancelled = false
  await api.choose()
  await mount({
    ...api,
    preview: async (target) => {
      if (cancelled) throw { code: 'CANCELLED', message: 'Cancelled. Nothing was changed.' }
      return { ...(await api.preview(target)), blockers }
    },
    resolve: async (_, path, action) => {
      settled.push([path, action])
      return api.status()
    },
  })
  await press('Deployment')
  await press('Preview deploy')
  // One of a kind has its own button already.
  expect(document.querySelectorAll('.cx-blockers .actions button')).toHaveLength(1)
  await press('Keep all 2 edits…')
  expect(text('dialog')).toContain('Stop managing these 2 paths?')
  await press('Cancel')
  expect(settled).toEqual([])
  await press('Keep all 2 edits…')
  blockers = [issue('c.esp', 'reclaim'), issue('d.esp', 'reclaim')]
  await press('Keep all')
  expect(settled).toEqual([[null, 'keep']])
  await press('Manage again: d.esp')
  await press('Manage path')
  await press('Manage all 2 again…')
  expect(text('dialog')).toContain('Manage these 2 paths again?')
  // The choice stays when only the preview after it is cancelled.
  cancelled = true
  await press('Manage all')
  expect(settled.slice(1)).toEqual([
    ['d.esp', 'reclaim'],
    [null, 'reclaim'],
  ])
  expect(text('.dp-done')).toBe('Your choice is saved. Preview again to continue.')
})

test('a stale preview writes nothing, takes focus and leads to a fresh one', async () => {
  await press('Choose folder')
  await press('Preview deploy')
  write('pine.txt', 'NEW')
  await apply()
  expect(read('pine.txt')).toBe('NEW')
  expect(document.activeElement?.getAttribute('role')).toBe('alert')
  expect(document.activeElement?.textContent).toContain('Nothing was applied.')
  await press('Preview again')
  // Another window reverses the order of the selected profile.
  bridge({ type: 'save', target: { id: 'default', revision: 2 }, rows: [...rows].reverse() })
  await apply()
  expect(read('pine.txt')).toBe('NEW')
  expect(text('main [role=alert]')).toContain('changed elsewhere')
  await press('Reload')
  await press('Preview deploy')
  await apply()
  expect(read('pine.txt')).toBe('1')
})

test('a failed rollback never claims nothing changed, and recovery stays required until it works', async () => {
  const idle: DeploymentState = {
    folder: '/test',
    missing: false,
    deployed: null,
    managed: 0,
    released: [],
    recovery: null,
  }
  let now = idle
  let fails = true
  await mount({
    ...api,
    status: async () => now,
    preview: async () => ({
      id: 'p',
      kind: 'deploy',
      folder: '/test',
      current: null,
      next: { id: 'default', name: 'Default', revision: 2 },
      changes: [{ path: 'a.txt', operation: 'add', before: null, after: 'aa', source: 'Oak' }],
      blockers: [],
    }),
    apply: async () => {
      now = { ...idle, recovery: { id: 'op', paths: ['a.txt', 'b.txt'], review: false } }
      throw { code: 'RECOVERY_REQUIRED', message: 'Interrupted.' }
    },
    recover: async () => {
      if (!fails) return (now = idle)
      now = { ...idle, recovery: { id: 'op', paths: ['a.txt'], review: true } }
      throw { code: 'NEEDS_REVIEW', message: 'Unexpected contents.' }
    },
  })
  await press('Deployment')
  await press('Preview deploy')
  await apply()
  expect(text('main [role=alert]')).toBe('Interrupted.')
  expect(text('.cx-blockers')).toContain('The deployment was changing 2 files:')
  expect(button('Preview deploy')!.disabled).toBe(true)
  await press('Recover…')
  await press('Recover')
  expect(text('main [role=alert]')).toBe('Recovery is not finished. Unexpected contents.')
  expect(text('.cx-blockers')).toContain('Recovery could not restore 1 file:')
  fails = false
  await press('Recover…')
  await press('Recover')
  expect(text('.dp-done')).toContain('Recovery finished')
  expect(button('Preview deploy')!.disabled).toBe(false)
})

test('a missing test folder can be put back or given up for another one', async () => {
  const folder = join(dir, 'test-data')
  await press('Choose folder')
  await press('Preview deploy')
  await apply()
  renameSync(folder, folder + '-aside')
  await press('Preview purge')
  expect(document.activeElement?.getAttribute('role')).toBe('alert')
  expect(text('.cx-blockers')).toContain('The test folder is missing')
  expect(text('header .deployment-link')).toBe('Test folder missing')
  expect(button('Preview purge')!.disabled).toBe(true)
  expect(button('Preview update')!.disabled).toBe(true)
  renameSync(folder + '-aside', folder)
  await press('Reload status')
  expect(document.querySelector('.cx-blockers')).toBeNull()
  expect(button('Preview purge')!.disabled).toBe(false)

  renameSync(folder, folder + '-aside')
  await press('Preview purge')
  await press('Stop using this folder…')
  expect(text('dialog')).toContain(folder)
  await press('Cancel')
  expect((await api.status()).managed).toBe(1)
  await press('Stop using this folder…')
  await press('Stop using folder')
  expect(document.activeElement?.className).toBe('dp-done')
  expect(document.querySelector('header .deployment-link')).toBeNull()
  // The folder that went away keeps the deployed copy, and a new one works.
  expect(readFileSync(join(folder + '-aside', 'pine.txt'), 'utf8')).toBe('2')
  await press('Choose folder')
  await press('Preview deploy')
  await apply()
  expect(read('pine.txt')).toBe('2')
})

test('pages large previews, searches by source or path and shows the full hashes', async () => {
  await api.choose()
  const many = Array.from({ length: 5000 }, (_, i) => ({
    path: 'meshes/' + i + '.nif',
    operation: i % 5 ? ('add' as const) : ('unchanged' as const),
    before: null,
    after: 'a'.repeat(64),
    source: i === 6 ? 'Snow' : 'Oak',
  }))
  await mount({
    ...api,
    preview: async (target) => ({ ...(await api.preview(target)), changes: many }),
  })
  await press('Deployment')
  await press('Preview deploy')
  expect(document.querySelectorAll('.dp tbody tr')).toHaveLength(100)
  await press('Next files')
  expect(text('.dp-pages')).toContain('101–200')
  await press('Unchanged 1,000')
  expect(text('.dp-pages')).toContain('1–100')
  await press('All changes 4,000')
  const search = document.querySelector<HTMLInputElement>('.dp input[type=search]')!
  async function find(value: string) {
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(search, value)
      search.dispatchEvent(new Event('input', { bubbles: true }))
    })
  }
  await find('SNOW')
  expect(document.querySelectorAll('.dp tbody tr')).toHaveLength(1)
  expect(text('.dp tbody')).toContain('meshes/6.nif')
  expect(text('.dp tbody')).not.toContain('a'.repeat(64))
  await act(async () => document.querySelector<HTMLInputElement>('.dp-full input')!.click())
  expect(text('.dp tbody')).toContain('a'.repeat(64))
  await find('MESHES\\7.nif')
  expect(text('.dp tbody')).toContain('meshes/7.nif')
})

test('blocks actions when a failed call leaves deployment state unknown until refreshed', async () => {
  await api.choose()
  let broken = false
  await mount({
    ...api,
    status: async () => {
      if (broken) throw Error('unavailable')
      return api.status()
    },
    preview: async () => {
      broken = true
      throw Error('unavailable')
    },
  })
  await press('Deployment')
  await press('Preview deploy')
  expect(button('Preview deploy')!.disabled).toBe(true)
  expect(button('Change folder')!.disabled).toBe(true)
  await press('Reload status')
  expect(button('Preview deploy')!.disabled).toBe(true)
  broken = false
  await press('Reload status')
  expect(button('Preview deploy')!.disabled).toBe(false)
})

test('prepares an offline game, checks the saved profile, explicitly deploys, then purges', async () => {
  const launcher: LauncherApi = async (target, launcher) => bridge({ target, launcher })
  const demo = join(dir, 'library.demo', 'Data', 'pine.txt')
  await mount(api, launcher)
  await press('Launcher')
  await press('Use demo')
  await press('Run checks')
  expect(text('[aria-label="Full report"]')).toContain(
    '2 enabled mods · 1 winning file · 0 blockers',
  )
  expect((await api.status()).folder).toBeNull()
  await press('Use demo for deployment')
  await press('Open Deployment')
  await press('Preview deploy')
  expect(existsSync(demo)).toBe(false)
  await apply()
  expect(readFileSync(demo, 'utf8')).toBe('2')
  await mount(api, launcher)
  await press('Launcher')
  await press('Run checks')
  expect(text('[aria-labelledby="ln-checks"]')).toContain('1 unchanged')
  await press('Open Deployment')
  await press('Preview purge')
  await apply()
  expect(existsSync(demo)).toBe(false)
  expect(read('pine.txt')).toBe('BASE')
})

test('imports and exports a private save from Launcher and keeps it out of another profile', async () => {
  const launcher: LauncherApi = async (target, launcher) => bridge({ target, launcher })
  mkdirSync(join(dir, 'incoming'))
  mkdirSync(join(dir, 'export'))
  writeFileSync(join(dir, 'incoming', 'slot.ess'), 'save bytes')
  writeFileSync(join(dir, 'incoming', 'notes.txt'), 'private')
  await mount(api, launcher)
  await press('Launcher')
  await press('Import Saves')
  expect(text('[aria-labelledby="ln-folders"]')).toContain('Imported 1 file')
  await press('Export Saves')
  const files = readdirSync(join(dir, 'export'), { recursive: true, withFileTypes: true }).filter(
    (f) => f.isFile(),
  )
  expect(files.map((f) => f.name)).toEqual(['slot.ess'])
  expect(readFileSync(join(files[0]!.parentPath, 'slot.ess'), 'utf8')).toBe('save bytes')
  bridge({ type: 'select', id: other })
  await mount(api, launcher)
  await press('Launcher')
  expect(button('Export Saves')!.disabled).toBe(true)
  bridge({ type: 'select', id: 'default' })
  await mount(api, launcher)
  await press('Launcher')
  expect(button('Export Saves')!.disabled).toBe(false)
})

test('offers a workspace reload when a saved profile changes while Launcher is open', async () => {
  await mount(api, async (target, launcher) => bridge({ target, launcher }))
  await press('Launcher')
  await press('Use demo')
  bridge({ type: 'save', target: { id: 'default', revision: 2 }, rows: [...rows].reverse() })
  await press('Run checks')
  expect(text('.alert')).toContain('changed elsewhere')
  await press('Reload')
  await press('Run checks')
  expect(text('[aria-label="Full report"]')).toContain('2 enabled mods')
})
