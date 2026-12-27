import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { App } from '../App'
import { RunBox } from '../features/RunBox'
import type { LauncherApi, LaunchState } from '../launcher'
import type { PreviewApi } from '../preview'
import type { Workspace } from '../types'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const tool = { id: 't', name: 'LOOT', path: 'C:\\LOOT\\LOOT.exe', status: 'ready' as const }
const windows: LaunchState = {
  game: {
    folder: 'C:\\Games\\Skyrim Special Edition',
    runtime: '1.6.1170.0',
    source: 'steam',
    skse: true,
    valid: true,
  },
  platform: 'Windows',
  data: null,
  tools: [tool, { ...tool, id: 'u', name: 'Old', status: 'missing' }],
  checks: [{ label: 'Runtime', detail: 'Skyrim SE 1.6.1170.0', level: 'ok' }],
  blockers: 0,
  report: null,
}
const target = { id: 'a', revision: 4 }
const notice = 'Atrium does not put your mods into the game folder yet.'
let root: Root
let now: LaunchState
const api = vi.fn<LauncherApi>()
const onBusy = vi.fn()
const setUp = vi.fn()

const text = () => document.body.textContent
const status = () => document.querySelector('.mo-run [role=status]')!.textContent
const picker = () => document.querySelector<HTMLSelectElement>('[aria-label="Program to run"]')!
const offered = () => [...picker().options].map((o) => o.textContent)
const button = (label: string) =>
  [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!
async function press(label: string) {
  await act(async () => {
    button(label).focus()
    button(label).click()
  })
}
async function pick(name: string) {
  await act(async () => {
    picker().value = [...picker().options].find((o) => o.textContent === name)!.value
    picker().dispatchEvent(new Event('change', { bubbles: true }))
  })
}
async function mount(dirty = false) {
  await act(async () => root?.unmount())
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  await act(async () =>
    root.render(<RunBox api={api} onBusy={onBusy} setUp={setUp} target={target} dirty={dirty} />),
  )
}
beforeEach(() => {
  vi.resetAllMocks()
  now = windows
  api.mockImplementation(async () => now)
})
afterEach(async () => act(async () => root.unmount()))

test('starts with SKSE, says what Skyrim will not load and keeps the focus on Run', async () => {
  await mount()
  expect(offered()).toEqual(['SKSE', 'Skyrim Special Edition', 'LOOT', 'Old'])
  expect(text()).toContain(notice)
  let finish!: (state: LaunchState | null) => void
  api.mockImplementation(() => new Promise((resolve) => (finish = resolve)))
  await press('Run')
  await press('Run')
  expect(status()).toContain('Waiting for your confirmation. Atrium then checks every file')
  expect(api.mock.calls).toEqual([
    [target, { type: 'status' }],
    [target, { type: 'runGame', skse: true }],
  ])
  // A cancelled confirmation started nothing.
  await act(async () => finish(null))
  expect(status()).toBe('')
  await press('Run')
  await act(async () => finish(now))
  expect(status()).toBe('Started SKSE.')
  expect(document.activeElement).toBe(button('Run'))
  expect(onBusy.mock.calls.flat()).toEqual([true, false, true, false])
})

test('tools run without the launch checks, and the choice is still there next time', async () => {
  await mount(true)
  expect(button('Run').disabled).toBe(true)
  expect(text()).toContain('Save or discard your changes first.')
  await pick('Old')
  expect(button('Run').disabled).toBe(true)
  expect(text()).toContain('moved or deleted')
  await pick('LOOT')
  expect(text()).not.toContain(notice)
  await press('Run')
  expect(api.mock.lastCall).toEqual([target, { type: 'runTool', id: 't' }])
  await mount()
  expect(picker().value).toBe('t')
  await pick('Skyrim Special Edition')
  await press('Run')
  expect(api.mock.lastCall).toEqual([target, { type: 'runGame', skse: false }])
  await pick('SKSE')
})

test('a failed launch check blocks Skyrim, whether the page knows it already or not', async () => {
  await mount()
  api.mockRejectedValueOnce({ code: 'LAUNCH_BLOCKED', message: 'Skyrim was not started. Oak: …' })
  await press('Run')
  expect(document.querySelector('[role=alert]')!.textContent).toBe('Skyrim was not started. Oak: …')
  expect(status()).toBe('')
  expect(button('Run').disabled).toBe(false)

  const recovery = { label: 'Recovery', detail: 'Recover first.', level: 'blocked' as const }
  now = { ...windows, checks: [...windows.checks, recovery], blockers: 1 }
  await mount()
  expect(button('Run').disabled).toBe(true)
  expect(text()).toContain('A launch check failed. Recovery: Recover first.')
  expect(text()).toContain(notice)
})

test('a Mac explains why it cannot start Skyrim, and a demo has nothing to start', async () => {
  now = { ...windows, platform: 'macOS', tools: [{ ...tool, status: 'unsupported' }] }
  await mount()
  expect(button('Run').disabled).toBe(true)
  expect(text()).toContain('Skyrim only runs on Windows.')
  await pick('LOOT')
  expect(button('Run').disabled).toBe(true)
  expect(text()).toContain('does not run on this computer')

  now = { ...windows, game: { ...windows.game!, source: 'demo', skse: false }, tools: [] }
  await mount()
  expect(offered()).toEqual(['No programs yet'])
  expect(button('Run').disabled).toBe(true)
  await press('Set up…')
  expect(setUp).toHaveBeenCalledOnce()
})

test('a failed status can be retried', async () => {
  api.mockRejectedValueOnce({ code: 'BUSY', message: 'The library is busy.' })
  await mount()
  expect(document.querySelector('[role=alert]')!.textContent).toContain('The library is busy.')
  await press('Retry')
  expect(document.querySelector('[role=alert]')).toBeNull()
  expect(offered()).toContain('LOOT')
})

test('sits above the tabs of the Mod Organizer page and leads to Launcher', async () => {
  const policy = { rules: [], overrides: {} }
  const data: Workspace = {
    profiles: [{ ...target, name: 'Default', rows: [], policy }],
    selectedId: 'a',
    variants: [],
    compact: false,
    bookmarks: [],
  }
  await mount()
  await act(async () =>
    root.render(
      <App
        dispatch={async () => data}
        preview={{ inspect: () => new Promise(() => {}) } as Partial<PreviewApi> as PreviewApi}
        launcher={api}
      />,
    ),
  )
  await press('Mod Organizer')
  const parts = [...document.querySelectorAll('.mo-run, .mo-tabs')].map((el) => el.className)
  expect(parts).toEqual(['mo-run', 'mo-tabs'])
  await pick('SKSE')
  await press('Run')
  expect(status()).toBe('Started SKSE.')
  await press('Set up…')
  expect(document.querySelector('h1')!.textContent).toBe('Launcher')
})
