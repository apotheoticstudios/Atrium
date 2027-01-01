import { act } from 'react'
import { expect, test } from 'vitest'
import type { LauncherApi, LaunchState } from '../launcher'
import { NO_SIZE, sizeOf, type Size } from '../screen'
import { button, desk, labelled, launcher, mount, press, text, type, visit } from './app'

test('a size of Skyrim has whole numbers that fit', () => {
  expect(sizeOf('2560', '1440')).toEqual([2560, 1440])
  expect(sizeOf('640', '480')).toEqual([640, 480])
  expect(sizeOf('16384', '16384')).toEqual([16384, 16384])
  for (const [width, height] of [
    ['', ''],
    ['639', '480'],
    ['640', '479'],
    ['16385', '1080'],
    ['1920', '1080.5'],
    ['-1920', '1080'],
    ['1e4', '1080'],
    ['wide', '1080'],
  ])
    expect(sizeOf(width, height)).toBeUndefined()
})

const line = () =>
  [...document.querySelectorAll<HTMLElement>('.at-set .row')].find(
    (row) => row.querySelector('.k')!.textContent === 'Resolution',
  )!
const about = () => line().querySelector('.v > .muted')!.textContent
const choose = async (way: string) => {
  const select = labelled<HTMLSelectElement>('Resolution')
  await act(async () => {
    select.value = way
    select.dispatchEvent(new Event('change', { bubbles: true }))
  })
}
/** Starts Skyrim, and keeps what each start got. */
function skyrim() {
  const sent: unknown[] = []
  const api: LauncherApi = async (target, action) => {
    if (action.type !== 'runGame') {
      const now = (await launcher(target, action)) as LaunchState
      const game = { folder: 'C:\\Skyrim', runtime: '1.6.1170.0', skse: true }
      return { ...now, game: { ...game, source: 'steam', valid: true }, checks: [], blockers: 0 }
    }
    sent.push(action.screen)
    return launcher(target, { type: 'status' })
  }
  return { sent, api }
}

test('the size of Skyrim stays, follows the monitor or is an own one', async () => {
  const { sent, api } = skyrim()
  let found: Size | null = [2560, 1440]
  const props = { launcher: api, monitor: async () => found }
  const started = async () => {
    await press('Launch')
    return sent.at(-1)
  }
  await mount(props)
  await visit('settings')
  const select = labelled<HTMLSelectElement>('Resolution')
  expect([...select.options].map((option) => option.textContent)).toEqual([
    'Leave as it is',
    'Same as my monitor',
    'My own size',
  ])
  // Nobody's game changes without a choice.
  expect(select.value).toBe('leave')
  expect(await started()).toBeUndefined()

  await choose('monitor')
  expect(about()).toContain('2560 × 1440')
  expect(await started()).toBe('monitor')
  // Somebody changes it in Windows and comes back.
  found = [3840, 2160]
  await act(async () => dispatchEvent(new Event('focus')))
  expect(about()).toContain('3840 × 2160')
  found = null
  await act(async () => dispatchEvent(new Event('focus')))
  expect(about()).toContain('No monitor found, so Skyrim keeps its size')
  found = [3840, 2160]
  await act(async () => dispatchEvent(new Event('focus')))

  // An own size begins with that of the monitor.
  await choose('own')
  expect([
    labelled<HTMLInputElement>('Width').value,
    labelled<HTMLInputElement>('Height').value,
  ]).toEqual(['3840', '2160'])
  expect(await started()).toEqual({ own: [3840, 2160] })
  expect(button('Save')!.disabled).toBe(true)
  await type(labelled<HTMLInputElement>('Width'), '19 20')
  await press('Save')
  expect(line().querySelector('[role=alert]')!.textContent).toBe(NO_SIZE)
  expect(labelled<HTMLInputElement>('Width').getAttribute('aria-invalid')).toBe('true')
  // What does not fit was not saved.
  expect(await started()).toEqual({ own: [3840, 2160] })
  await type(labelled<HTMLInputElement>('Width'), '1920')
  expect(line().querySelector('[role=alert]')).toBeNull()
  await type(labelled<HTMLInputElement>('Height'), '1200')
  await press('Save')
  expect(button('Save')!.disabled).toBe(true)
  expect(await started()).toEqual({ own: [1920, 1200] })

  // It is the same after a restart, and the own size waits for the next time.
  await mount(props)
  await visit('settings')
  expect(labelled<HTMLSelectElement>('Resolution').value).toBe('own')
  await choose('leave')
  expect(line().querySelector('input')).toBeNull()
  expect(await started()).toBeUndefined()
  await choose('own')
  expect([
    labelled<HTMLInputElement>('Width').value,
    labelled<HTMLInputElement>('Height').value,
  ]).toEqual(['1920', '1200'])
})

test('it says if SSE Display Tweaks sets the size', async () => {
  const asked: unknown[] = []
  const ask = ((type, more) => {
    if (type !== 'tweaksSize') return desk.ask(type, more)
    asked.push(more)
    return Promise.resolve(true)
  }) as typeof desk.ask
  await mount({ desk: { ...desk, ask }, monitor: async () => [1920, 1080] })
  await visit('settings')
  // It does not matter as long as Atrium sets none.
  expect(line().querySelector('[role=alert]')).toBeNull()
  expect(asked).toEqual([])
  await choose('monitor')
  expect(line().querySelector('[role=alert]')!.textContent).toContain('SSE Display Tweaks')
  expect(asked).toEqual([{ profileId: 'default' }])
  await choose('leave')
  expect(line().querySelector('[role=alert]')).toBeNull()

  // The library of this test does not have that mod.
  await mount({ monitor: async () => [1920, 1080] })
  await visit('settings')
  await choose('monitor')
  expect(text('.at-set [role=alert]')).toBe('')
})
