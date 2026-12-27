import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { Launcher } from '../features/Launcher'
import type { LaunchAction, LauncherApi, LauncherProps, LaunchState } from '../launcher'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const empty: LaunchState = {
  game: null,
  platform: 'macOS',
  data: {
    folder: '/atrium/profiles/a',
    groups: [
      { group: 'saves', files: 2, bytes: 2048, problem: null },
      { group: 'ini', files: 0, bytes: 0, problem: null },
    ],
  },
  tools: [],
  checks: [],
  blockers: 0,
  report: null,
}
const demo: LaunchState = {
  ...empty,
  game: { folder: '/atrium/demo', runtime: '1.6.1170', source: 'demo', skse: true, valid: true },
}
const first = { id: 'a', revision: 1, name: 'Default' }
let root: Root
let props: LauncherProps
let now: LaunchState
const respond = vi.fn<LauncherApi>()
const onBusy = vi.fn()
const goToDeployment = vi.fn()

const main = () => document.getElementById('root')!
const section = (area: string) => document.querySelector(`[aria-labelledby=ln-${area}]`)!
const status = (area: string) => section(area).querySelector('[role=status]')!.textContent
const alert = () => document.querySelector('[role=alert]')?.textContent
const button = (label: string) =>
  [...document.querySelectorAll('button')].find(
    (b) => b.getAttribute('aria-label') === label || b.textContent?.trim() === label,
  )
async function press(label: string) {
  const found = button(label)
  if (!found || found.disabled) throw Error('Missing or disabled button ' + label)
  await act(async () => {
    found.focus()
    found.click()
  })
}
async function render(change: Partial<LauncherProps> = {}) {
  props = { ...props, ...change }
  await act(async () => root.render(<Launcher {...props} />))
}
// Answers status with the current state and one action with a result or a rejection.
function answer(type: LaunchAction['type'], result: () => LaunchState | null) {
  respond.mockImplementation(async (_, action) => {
    if (action.type !== type) return now
    const next = result()
    if (next) now = next
    return next
  })
}
function deferred() {
  let resolve!: (state: LaunchState | null) => void
  const promise = new Promise<LaunchState | null>((done) => (resolve = done))
  return { promise, resolve }
}
const sent = (type: LaunchAction['type']) => respond.mock.calls.filter(([, a]) => a.type === type)

beforeEach(() => {
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(main())
  now = empty
  vi.resetAllMocks()
  respond.mockImplementation(async () => now)
  props = { api: respond, selected: first, dirty: false, onBusy, goToDeployment }
})
afterEach(async () => act(async () => root.unmount()))

test('loads once per profile revision, sends only id and revision, and drops stale answers', async () => {
  const slow = deferred()
  respond.mockImplementationOnce(() => slow.promise)
  await render()
  expect(main().textContent).toContain('Loading launcher status…')
  await render({ selected: { ...first, revision: 2 } })
  expect(section('folders').textContent).toContain('2 files · 2.0 KiB')
  await act(async () => slow.resolve({ ...empty, data: null }))
  expect(section('folders').textContent).toContain('2 files · 2.0 KiB')
  await render({ api: (...args) => respond(...args), selected: { ...first, revision: 2 } })
  expect(respond.mock.calls).toEqual([
    [{ id: 'a', revision: 1 }, { type: 'status' }],
    [{ id: 'a', revision: 2 }, { type: 'status' }],
  ])
  expect(onBusy).not.toHaveBeenCalled()

  // The last profile's files must not appear under the next profile's name.
  const next = deferred()
  respond.mockImplementationOnce(() => next.promise)
  await render({ selected: { id: 'b', revision: 1, name: 'Other' } })
  expect(section('folders').textContent).not.toContain('2 files')
  expect(button('Choose folder')!.disabled).toBe(true)
  await act(async () => next.resolve({ ...empty, data: { folder: '/b', groups: [] } }))
  expect(section('folders').textContent).toContain('/b')
  expect(button('Export Saves')!.disabled).toBe(true)
  await render({ selected: null })
  expect(respond.mock.lastCall).toEqual([null, { type: 'status' }])
  expect(button('Import Saves')).toBeUndefined()
})

test('a failed status can be retried', async () => {
  respond.mockRejectedValueOnce({ code: 'BUSY', message: 'The library is busy.' })
  await render()
  expect(alert()).toContain('The library is busy.')
  expect(button('Choose folder')).toBeUndefined()
  await press('Retry')
  expect(alert()).toBeUndefined()
  expect(button('Choose folder')!.disabled).toBe(false)
})

test('sets up a demo without Skyrim, offers it to Deployment and forgets it', async () => {
  await render()
  expect(button('Use demo for deployment')).toBeUndefined()
  answer('demo', () => demo)
  await press('Use demo')
  expect(status('game')).toBe(
    'Demo selected. Run checks or use its Data folder for a test deployment.',
  )
  expect(section('game').textContent).toContain('Offline demo')
  expect(section('game').textContent).toContain('confirm file changes')
  // The button is gone, so its section takes focus.
  expect(document.activeElement?.id).toBe('ln-game')
  await press('Use demo for deployment')
  expect(sent('bindDemo')).toHaveLength(1)
  await press('Open Deployment')
  expect(goToDeployment).toHaveBeenCalledOnce()
  answer('forget', () => empty)
  await press('Forget')
  expect(section('game').textContent).toContain('No game folder yet')
  expect(status('game')).toBe('Path cleared. Atrium did not delete any files.')
})

test('reports a missing Steam copy and an invalid folder', async () => {
  await render()
  await press('Detect in Steam')
  expect(status('game')).toContain('not in your local Steam folders')
  const game = { ...demo.game!, source: 'manual' as const, runtime: null, skse: false }
  answer('choose', () => ({ ...empty, game: { ...game, valid: false } }))
  await press('Choose folder')
  expect(section('game').textContent).toContain('Needs attention')
  expect(section('game').textContent).toContain('Unknown')
  expect(section('game').textContent).toContain('Not found')
  answer('detect', () => ({ ...empty, game: { ...game, source: 'steam', runtime: '1.6.1170' } }))
  await press('Detect in Steam')
  expect(status('game')).toBe('Found Skyrim Special Edition in Steam.')
  expect(section('game').textContent).toContain('1.6.1170')
})

test('blocks repeat clicks, pairs onBusy calls and leaves a cancelled dialog alone', async () => {
  await render()
  const dialog = deferred()
  respond.mockImplementation(() => dialog.promise)
  const choose = button('Choose folder')!
  await act(async () => {
    choose.focus()
    choose.click()
    choose.click()
    button('Use demo')!.click()
  })
  expect(respond).toHaveBeenCalledTimes(2)
  expect(status('game')).toBe('Waiting for you to choose a folder…')
  expect(button('Add tool')!.disabled).toBe(true)
  expect(onBusy.mock.calls).toEqual([[true]])
  await act(async () => dialog.resolve(null))
  expect(onBusy.mock.calls).toEqual([[true], [false]])
  expect(status('game')).toBe('')
  expect(alert()).toBeUndefined()
  expect(document.activeElement).toBe(choose)
  expect(choose.disabled).toBe(false)
})

test('only checks a saved profile with a game, and labels every result', async () => {
  await render()
  const hint = () => document.getElementById('ln-hint')!.textContent
  expect(button('Run checks')!.disabled).toBe(true)
  expect(hint()).toContain('Choose a game folder')
  now = demo
  await render({ dirty: true, selected: { ...first, revision: 2 } })
  expect(button('Run checks')!.disabled).toBe(true)
  expect(hint()).toContain('Save or discard')
  await render({ selected: null })
  expect(hint()).toContain('Create or select a profile')
  await render({ dirty: false, selected: first })
  answer('check', () => ({
    ...demo,
    checks: [
      { label: 'Game folder', detail: 'Readable', level: 'ok' },
      { label: 'SKSE', detail: 'Version not verified', level: 'warning' },
      { label: 'More issues', detail: '1,980 further issues', level: 'blocked' },
    ],
    blockers: 2000,
    report: 'line one\nline two',
  }))
  await press('Run checks')
  // The list stops at 20 problems with files, but the count does not.
  expect(status('checks')).toBe('2,000 blockers · 1 warning')
  expect([...section('checks').querySelectorAll('li')].map((li) => li.textContent)).toEqual([
    ' OKGame folderReadable',
    ' WarningSKSEVersion not verified',
    ' BlockedMore issues1,980 further issues',
  ])
  expect(section('checks').querySelector('pre')!.textContent).toBe('line one\nline two')
})

test('imports, exports and shows one group, and counts what an import added', async () => {
  await render()
  const [saves] = empty.data!.groups
  const grown = { ...empty.data!, groups: [{ ...saves!, files: 5 }] }
  answer('import', () => ({ ...empty, data: grown }))
  await press('Import Saves')
  expect(respond.mock.lastCall).toEqual([
    { id: 'a', revision: 1 },
    { type: 'import', group: 'saves' },
  ])
  expect(status('folders')).toBe('Imported 3 files into Saves.')
  await press('Import Saves')
  expect(status('folders')).toContain('Nothing new to import into Saves.')
  expect(button('Export INI files')!.disabled).toBe(true)
  await press('Export Saves')
  expect(sent('export')[0]![1]).toEqual({ type: 'export', group: 'saves' })
  await press('Show Plugin lists in Finder')
  expect(sent('show')[0]![1]).toEqual({ type: 'show', group: 'plugins' })
})

test('a folder with a bad file says why and leaves the others usable', async () => {
  const [saves] = empty.data!.groups
  const problem = 'This folder has a link.'
  const output = { group: 'output' as const, files: 0, bytes: 0, problem }
  now = { ...empty, data: { folder: '/a', groups: [saves!, output] } }
  await render()
  const row = button('Show Tool output in Finder')!.closest('li')!
  expect(row.textContent).toContain(problem)
  expect(row.textContent).toContain('Blocked')
  expect(row.textContent).not.toContain('Empty')
  // Its own buttons stay on, because the file may be gone by the time they are used.
  for (const label of ['Import Tool output', 'Export Tool output', 'Export Saves'])
    expect(button(label)!.disabled, label).toBe(false)
  const fixed = { folder: '/a', groups: [saves!, { ...output, files: 502, problem: null }] }
  answer('import', () => ({ ...empty, data: fixed }))
  await press('Import Tool output')
  expect(status('folders')).toBe('The import into Tool output finished.')
  expect(row.textContent).toContain('502 files')
})

test('a failed action explains itself and reads the folders again', async () => {
  await render()
  respond.mockImplementation(async (_, action) => {
    if (action.type === 'status') return now
    const [saves] = empty.data!.groups
    now = { ...empty, data: { folder: '/a', groups: [{ ...saves!, files: 3 }] } }
    throw { code: 'IO', message: 'The disk is full.' }
  })
  await press('Import Saves')
  expect(section('folders').querySelector('[role=alert]')!.textContent).toBe('The disk is full.')
  expect(section('folders').textContent).toContain('3 files')
  expect(onBusy.mock.calls).toEqual([[true], [false]])
  // The message of the action survives when the status request fails as well.
  respond.mockImplementation(async (_, { type }) => {
    throw { code: 'IO', message: type === 'status' ? 'Busy.' : 'The disk is full.' }
  })
  await press('Import Saves')
  expect(alert()).toContain('The disk is full.')
  expect(button('Import Saves')).toBeUndefined()
  respond.mockImplementation(async () => now)
  await press('Retry')
  expect(button('Import Saves')!.disabled).toBe(false)
})

test('an action that outlives its profile revision is read again, not shown', async () => {
  await render()
  const slow = deferred()
  respond.mockImplementation((_, action) =>
    action.type === 'status' ? Promise.resolve(now) : slow.promise,
  )
  await press('Use demo')
  await render({ selected: { ...first, revision: 2 } })
  now = demo
  await act(async () => slow.resolve({ ...demo, data: null }))
  expect(respond.mock.lastCall).toEqual([{ id: 'a', revision: 2 }, { type: 'status' }])
  expect(section('game').textContent).toContain('/atrium/demo')
  expect(section('folders').textContent).toContain('2 files')
  expect(onBusy.mock.calls).toEqual([[true], [false]])
})

test('opens only tools that run here and removing one only updates the list', async () => {
  const tool = {
    id: 't',
    name: 'Editor',
    path: '/Applications/Editor.app',
    status: 'ready' as const,
  }
  const old = { ...tool, id: 'u', name: 'Old', status: 'missing' as const }
  await render()
  answer('addTool', () => ({ ...empty, tools: [tool, old] }))
  await press('Add tool')
  expect(status('tools')).toBe('Added Editor.')
  await press('Add tool')
  expect(status('tools')).toBe('That app is already in the list.')
  expect(button('Open Old')!.disabled).toBe(true)
  await press('Open Editor')
  expect(sent('runTool')[0]![1]).toEqual({ type: 'runTool', id: 't' })
  expect(status('tools')).toBe('Opened Editor.')
  answer('removeTool', () => ({ ...empty, tools: [old] }))
  await press('Remove Editor from this list')
  expect(sent('removeTool')[0]![1]).toEqual({ type: 'removeTool', id: 't' })
  expect(status('tools')).toContain('did not delete the app')
  expect(document.activeElement?.id).toBe('ln-tools')

  const exe = { ...tool, id: 'v', name: 'LOOT', status: 'unsupported' as const }
  now = { ...empty, tools: [exe] }
  await render({ selected: { ...first, revision: 9 } })
  expect(button('Open LOOT')!.disabled).toBe(true)
  expect(section('tools').textContent).toContain('Windows programs only run on Windows.')

  now = { ...empty, platform: 'Windows', tools: [{ ...exe, status: 'ready' }] }
  await render({ selected: { ...first, revision: 2 } })
  expect(button('Add tool')!.disabled).toBe(false)
  await press('Open LOOT')
  expect(respond.mock.lastCall).toEqual([
    { id: 'a', revision: 2 },
    { type: 'runTool', id: 'v' },
  ])
  expect(button('Show Saves in Explorer')).toBeDefined()
  now = { ...now, platform: 'Linux' }
  await render({ selected: { ...first, revision: 3 } })
  expect(button('Add tool')).toBeUndefined()
})
