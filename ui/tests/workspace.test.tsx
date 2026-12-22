import { execFileSync } from 'node:child_process'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { mkdtempSync, rmSync } from 'node:fs'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { beforeEach, afterEach, expect, test } from 'vitest'
import { App } from '../App'
import type { Dispatch } from '../types'
import { move, pin, sameRows } from '../features/order'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
// jsdom does not implement modal focus trapping. Use its real form controls.
HTMLDialogElement.prototype.showModal = function () {
  this.open = true
}
HTMLDialogElement.prototype.close = function () {
  this.open = false
}
let dir: string
let root: Root
let guard: ((close: () => void) => boolean) | undefined
const dispatch: Dispatch = async (action) => {
  const binary = resolve(
    'target/debug/examples',
    process.platform === 'win32' ? 'bridge.exe' : 'bridge',
  )
  const out = execFileSync(binary, [dir], { encoding: 'utf8', input: JSON.stringify(action) })
  const result = JSON.parse(out)
  if (result.Err) throw result.Err
  return result.Ok
}
async function mount() {
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  await act(async () =>
    root.render(
      <App
        dispatch={dispatch}
        onCloseGuard={(fn) => {
          guard = fn
          return () => {
            guard = undefined
          }
        }}
      />,
    ),
  )
}
beforeEach(async () => {
  dir = mkdtempSync(join(tmpdir(), 'atrium-ui-'))
  await mount()
})
afterEach(async () => {
  await act(async () => root.unmount())
  rmSync(dir, { recursive: true, force: true })
})
function query<T extends HTMLElement = HTMLElement>(css: string): T {
  const el = document.querySelector<T>(css)
  if (!el) throw Error('Missing ' + css + ' in ' + document.body.textContent)
  return el
}
function labelled(label: string) {
  return query('[aria-label="' + label + '"]')
}
async function click(label: string) {
  const btn = Array.from(document.querySelectorAll('button')).find(
    (b) => b.getAttribute('aria-label') === label || b.textContent?.trim() === label,
  )
  if (!btn || btn.disabled) throw Error('Missing or disabled button ' + label)
  await act(async () => btn.click())
}
async function input(el: HTMLElement, value: string) {
  const isSelect = el instanceof HTMLSelectElement
  const setter = Object.getOwnPropertyDescriptor(
    isSelect ? HTMLSelectElement.prototype : HTMLInputElement.prototype,
    'value',
  )!.set!
  await act(async () => {
    setter.call(el, value)
    el.dispatchEvent(new Event(isSelect ? 'change' : 'input', { bubbles: true }))
  })
}
test('clone, toggle, pin and keyboard reorder survive a restart without changing the source', async () => {
  await click('Profiles')
  await click('Clone Northern Wilds')
  await input(query('dialog input'), 'Alpine')
  await click('Clone profile')
  expect(query('h1').textContent).toBe('Alpine')
  await input(labelled('Version of Aether Skies'), 'sky-1')
  await act(async () => labelled('Enable Aether Skies').click())
  await act(async () => {
    labelled('Move Aether Skies').dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowDown', altKey: true, bubbles: true }),
    )
  })
  expect(query('tbody tr .mod-name b').textContent).toBe('Pines of the North')
  await click('Save changes')
  await act(async () => root.unmount())
  await mount()
  expect(query('h1').textContent).toBe('Alpine')
  expect((labelled('Enable Aether Skies') as HTMLInputElement).checked).toBe(false)
  expect((labelled('Version of Aether Skies') as HTMLSelectElement).value).toBe('sky-1')
  expect(query('tbody tr .mod-name b').textContent).toBe('Pines of the North')
  await input(labelled('Profile'), 'north')
  expect(query('tbody tr .mod-name b').textContent).toBe('Aether Skies')
  expect((labelled('Enable Aether Skies') as HTMLInputElement).checked).toBe(true)
  expect((labelled('Version of Aether Skies') as HTMLSelectElement).value).toBe('sky-2')
})
test('empty profile, add from library, save, rename, compact preference and delete', async () => {
  await click('New profile')
  await input(query('dialog input'), 'Northern Wilds')
  await click('Create profile')
  expect(query('[role=alert]').textContent).toMatch(/already/)
  await input(query('dialog input'), 'One')
  await click('Create profile')
  await click('Add from library')
  await input(labelled('Search mods'), 'audio')
  expect(document.querySelectorAll('tbody tr')).toHaveLength(1)
  await click('Add Echoes of the Reach')
  await click('View mod list')
  await click('Save changes')
  await click('Rename One')
  await input(query('dialog input'), 'Two')
  await click('Rename')
  await click('Settings')
  await act(async () => query('main input').click())
  expect((await dispatch({ type: 'load' })).compact).toBe(true)
  await click('Profiles')
  await click('Delete Two')
  await click('Delete profile')
  const saved = await dispatch({ type: 'load' })
  expect(saved.profiles).toHaveLength(2)
  expect(saved.variants.some((v) => v.id === 'audio')).toBe(true)
})
test('filter prevents hidden moves, close and selection guards keep drafts, stale revision cannot overwrite', async () => {
  await input(labelled('Filter mods'), 'disabled')
  expect((labelled('Move Echoes of the Reach') as HTMLButtonElement).disabled).toBe(true)
  await click('Clear')
  await click('Remove Emberlight')
  let closed = false
  await act(async () => {
    expect(
      guard?.(() => {
        closed = true
      }),
    ).toBe(true)
  })
  await click('Cancel')
  expect(closed).toBe(false)
  await input(labelled('Profile'), 'light')
  await click('Cancel')
  await dispatch({ type: 'rename', name: 'Other', target: { id: 'north', revision: 1 } })
  await click('Save changes')
  expect(query('[role=alert]').textContent).toMatch(/changed elsewhere/)
  expect(document.querySelectorAll('tbody tr')).toHaveLength(8)
  await click('Reload')
  await click('Discard changes')
  expect(query('h1').textContent).toBe('Other')
  expect(document.querySelectorAll('tbody tr')).toHaveLength(9)
})
test('invalid reorder or pin leaves original rows untouched', () => {
  const a = [
    { variantId: 'a', enabled: true },
    { variantId: 'b', enabled: false },
  ]
  expect(move(a, 0, 2)).toBe(a)
  expect(pin(a, 'b', 'a')).toBe(a)
  expect(sameRows(a, move(a, 0, 1))).toBe(false)
  expect(pin(a, 'b', 'v2')[1]).toEqual({ variantId: 'v2', enabled: false })
})

test('dragging a handle moves the row only on drop and Escape cancels', async () => {
  const handle = labelled('Move Aether Skies')
  const dest = query('tbody tr:nth-child(2) td')
  const original = document.elementFromPoint
  try {
    document.elementFromPoint = () => dest
    handle.setPointerCapture = () => {}
    handle.hasPointerCapture = () => true
    const pointer = async (type: string) =>
      act(async () => {
        const ev = new MouseEvent(type, { bubbles: true, button: 0, clientY: 150 })
        Object.assign(ev, { pointerId: 1, isPrimary: true })
        handle.dispatchEvent(ev)
      })
    await pointer('pointerdown')
    await act(async () => {
      handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    })
    await pointer('pointerup')
    expect(query('tbody tr .mod-name b').textContent).toBe('Aether Skies')
    await pointer('pointerdown')
    await pointer('pointerup')
    expect(query('tbody tr .mod-name b').textContent).toBe('Pines of the North')
    await click('Discard')
    expect(query('tbody tr .mod-name b').textContent).toBe('Aether Skies')
  } finally {
    document.elementFromPoint = original
  }
})
