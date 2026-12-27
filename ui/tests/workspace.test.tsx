import { execFileSync } from 'node:child_process'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { mkdtempSync, readdirSync, rmSync } from 'node:fs'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { beforeEach, afterEach, expect, test } from 'vitest'
import { App } from '../App'
import type { DeploymentApi } from '../deployment'
import type { PreviewApi } from '../preview'
import { inferMetadata, bytes } from '../features/format'
import type { Dispatch, LibraryApi, DropResult } from '../types'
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
let live = false
const dispatch: Dispatch = async (action) => bridge(action)
function bridge(action: unknown) {
  const binary = resolve(
    'target/debug/examples',
    process.platform === 'win32' ? 'bridge.exe' : 'bridge',
  )
  const out = execFileSync(binary, live ? [dir, 'library'] : [dir], {
    encoding: 'utf8',
    input: JSON.stringify(action),
  })
  const result = JSON.parse(out)
  if (result.Err) throw result.Err
  return result.Ok
}
async function mount(library?: LibraryApi, preview?: PreviewApi, deployment?: DeploymentApi) {
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  await act(async () =>
    root.render(
      <App
        dispatch={dispatch}
        library={library}
        preview={preview}
        deployment={deployment}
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
  live = false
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
/** False if the page asks before a reload, which would lose what is not saved. */
function mayReload() {
  return window.dispatchEvent(new Event('beforeunload', { cancelable: true }))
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
  const press = (key: string) =>
    act(async () => {
      labelled('Move Aether Skies').dispatchEvent(
        new KeyboardEvent('keydown', { key, altKey: true, bubbles: true }),
      )
    })
  await press('End')
  expect(query('tbody tr:last-child .mod-name b').textContent).toBe('Aether Skies')
  await press('Home')
  expect(query('tbody tr .mod-name b').textContent).toBe('Aether Skies')
  await press('ArrowDown')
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
  expect(mayReload()).toBe(true)
  await click('Remove Emberlight')
  expect(mayReload()).toBe(false)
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

const archive = (token: number) => ({ token, filename: 'Pines v' + token + '.0.zip', bytes: 250 })
let drop: (payload: DropResult) => void
const api: LibraryApi = {
  choose: async () => [archive(1)],
  drop: async (cb) => {
    drop = cb
    return () => {}
  },
  progress: async () => () => {},
  cancel: async () => {},
  importZip: async (token, details) => bridge({ fixture: token, details }),
  files: async (id) => bridge({ inspect: id }),
  remove: async (id) => bridge({ remove: id }),
  open: async () => {},
}
async function startLibrary(library = api) {
  await act(async () => root.unmount())
  live = true
  await mount(library)
}
test('import progress and cancellation apply only to the current archive', async () => {
  let notify!: Parameters<LibraryApi['progress']>[0]
  let cancel!: () => void
  let cancelled: number | undefined
  await startLibrary({
    ...api,
    progress: async (listener) => {
      notify = listener
      return () => {}
    },
    importZip: () =>
      new Promise((_, reject) => {
        cancel = () => reject({ code: 'CANCELLED' })
      }),
    cancel: async (token) => {
      cancelled = token
      cancel()
    },
  })
  await click('New profile')
  await act(async () => drop({ Ok: [archive(3)] }))
  await click('Cancel')
  expect(document.querySelector('dialog')).toBeNull()
  await act(async () => drop({ Ok: [archive(1)] }))
  await click('Import')
  // More ZIPs join the queue without touching the import that is running.
  await act(async () => drop({ Ok: [archive(2)] }))
  expect(query('dialog').textContent).toContain('1 more in queue')
  expect(guard?.(() => {})).toBe(true)
  expect(mayReload()).toBe(false)
  const progress = { stage: 'Extracting files', done: 4, total: 10, cancellable: true }
  await act(async () => notify({ token: 2, progress }))
  expect(query('dialog [role=status]').textContent).toBe('Preparing')
  await act(async () => notify({ token: 1, progress }))
  expect(query<HTMLProgressElement>('progress').position).toBe(0.4)
  await act(async () => notify({ token: 1, progress: { ...progress, cancellable: false } }))
  await expect(click('Cancel import')).rejects.toThrow()
  await act(async () => notify({ token: 1, progress }))
  await click('Cancel import')
  expect(cancelled).toBe(1)
  expect(query('dialog').textContent).toContain('Pines v2.0.zip')
  await click('Cancel')
  expect(guard?.(() => {})).toBe(false)
  expect((await dispatch({ type: 'load' })).variants).toHaveLength(0)
})
test('local catalogue starts empty, imports, deduplicates, and preserves an unsaved profile across a drop', async () => {
  await startLibrary()
  expect((await dispatch({ type: 'load' })).variants).toEqual([])
  await click('Add from library')
  await click('Import ZIP')
  expect(query<HTMLInputElement>('dialog input').value).toBe('Pines')
  await click('Import')
  await click('Done')
  await click('Add Pines')
  await act(async () => drop({ Ok: [archive(1), archive(2)] }))
  await click('Import')
  expect(query('dialog [role=status]').textContent).toContain('already in the library')
  await click('Next archive')
  await click('Import')
  await click('Done')
  expect((await dispatch({ type: 'load' })).profiles[0].rows).toHaveLength(0)
  await click('Save changes')
  const data = await dispatch({ type: 'load' })
  expect(data.variants).toHaveLength(2)
  expect(data.profiles[0].rows[0].variantId).toEqual(
    data.variants.find((v) => v.version === '1.0')!.id,
  )
  await click('Pines')
  expect(query('dialog').textContent).toContain('Data/pine.txt')
  expect(query('dialog').textContent).toContain('Used by Default')
  await click('Close')
  await input(labelled('Version of Pines'), data.variants.find((v) => v.version === '2.0')!.id)
  await click('Save changes')
  expect((await dispatch({ type: 'load' })).profiles[0].rows[0].variantId).toEqual(
    data.variants.find((v) => v.version === '2.0')!.id,
  )
  await click('Pines')
  expect(query('dialog').textContent).toContain('Used by Default')
  await input(labelled('Inspect version'), data.variants.find((v) => v.version === '1.0')!.id)
  expect(query('dialog').textContent).toContain('Pines v1.0.zip')
  expect(query('dialog').textContent).toContain('No saved profile')
  await click('Remove version')
  await click('Confirm removal')
  const after = await dispatch({ type: 'load' })
  expect(after.variants.map((v) => v.version)).toEqual(['2.0'])
  expect(after.profiles[0].rows[0].variantId).toBe(after.variants[0].id)
})
test('importing a ZIP again repairs files that the library lost', async () => {
  await startLibrary()
  await act(async () => drop({ Ok: [archive(1)] }))
  await click('Import')
  await click('Done')
  rmSync(join(dir, 'library.library', 'blobs'), { recursive: true })
  await act(async () => drop({ Ok: [archive(1)] }))
  await click('Import')
  expect(query('dialog [role=status]').textContent).toContain('Pines 1.0 is repaired')
  expect(readdirSync(join(dir, 'library.library', 'blobs'))).toHaveLength(1)
})
test('remove an unused version only after confirmation', async () => {
  await startLibrary()
  await act(async () => drop({ Ok: [archive(1)] }))
  await click('Import')
  await click('Done')
  await click('Pines')
  await click('Remove version')
  await click('Confirm removal')
  expect((await dispatch({ type: 'load' })).variants).toHaveLength(0)
})
test('save, inspect and remove a bookmark without downloading anything', async () => {
  await startLibrary()
  await click('Library')
  await click('Bookmarks (0)')
  await click('Save link')
  await input(query('[name=title]'), 'Pines')
  await input(query('[name=url]'), 'https://example.org/mod')
  await click('Save bookmark')
  expect(query('.bookmark').textContent).toContain('https://example.org/mod')
  await click('Remove Pines')
  await click('Remove')
  expect((await dispatch({ type: 'load' })).bookmarks).toEqual([])
})
test('filename metadata, binary sizes and year suffixes', () => {
  expect(inferMetadata('Pines v2.1.0.ZIP')).toEqual({ name: 'Pines', version: '2.1.0' })
  expect(inferMetadata('Oak-1.2.zip')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Pack 2025.zip').name).toBe('Pack 2025')
  expect(inferMetadata('Oak 1.2 (1).zip')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Pack (2).zip').name).toBe('Pack (2)')
  // Nexus Mods adds a mod ID, the version and the upload time.
  expect(inferMetadata('Static-3-Mesh Fix-12345-v1-2-0b-1600000000 (1).zip')).toEqual({
    name: 'Static-3-Mesh Fix',
    version: '1.2.0b',
  })
  expect(inferMetadata('Pines-6289-3-1650000000.zip')).toEqual({ name: 'Pines', version: '3' })
  expect([...inferMetadata('🌲'.repeat(80) + '.zip').name]).toHaveLength(64)
  expect(bytes(2048)).toBe('2.0 KiB')
})

test('inspect a real conflict, persist a choice, fix a cycle and compare a saved profile', async () => {
  await act(async () => root.unmount())
  live = true
  const oak = await api.importZip(1, { name: 'Oak', version: '1.0', category: '', author: '' })
  const snow = await api.importZip(2, { name: 'Snow', version: '1.0', category: '', author: '' })
  const rows = [oak, snow].map((r) => ({ variantId: r.variantId, enabled: true }))
  const target = { id: 'default', revision: 1 }
  await dispatch({ type: 'save', target, rows })
  const preview: PreviewApi = {
    inspect: async (req) => bridge({ preview: req }),
    compare: async (target) => bridge({ preview: { target }, compare: true }),
  }
  const reopen = async () => {
    await act(async () => root.unmount())
    await mount(api, preview)
    await click('Conflicts')
  }
  await mount(api, preview)
  await click('Review conflicts')
  expect(query('.cx-why').textContent).toContain('Snow 1.0 wins')
  await click('Use this file from Oak 1.0')
  expect(query('.cx-why').textContent).toContain('Oak 1.0 wins')
  expect(query<HTMLButtonElement>('.intro .primary').disabled).toBe(true)
  await click('Save changes')
  await reopen()
  expect(query('.cx-why').textContent).toContain('Oak 1.0 wins')
  await click('Use mod order')
  await click('Priority rules (0)')
  expect(labelled('Conflicts for Snow').textContent).toContain('1 won')
  expect(labelled('Conflicts for Oak').textContent).toContain('1 lost')
  const library = await dispatch({ type: 'load' })
  const oakMod = library.variants.find((v) => v.id === oak.variantId)!
  const snowMod = library.variants.find((v) => v.id === snow.variantId)!
  await input(labelled('Earlier mod'), snowMod.modId)
  await click('Add rule')
  expect(labelled('Conflicts for Oak').textContent).toContain('1 won')
  expect(query('.cx-why').textContent).toContain('Manual order alone would select Snow 1.0')
  expect(query('.cx-why').textContent).toContain('Oak 1.0 wins')
  await input(labelled('Earlier mod'), oakMod.modId)
  await click('Add rule')
  expect(query('.priority-warning').textContent).toContain('Oak → Snow → Oak')
  expect(document.querySelector('.cx')).toBeNull()
  await click('Save changes')
  expect(query('.alert').textContent).toContain('loop')
  expect((await dispatch({ type: 'load' })).profiles[0].revision).toBe(3)
  await click('Remove rule Oak before Snow')
  await click('Save changes')
  await reopen()
  await click('Compare folder')
  expect(query('.comparison-path').textContent).toContain('test-data')
  expect(query('.cx-result').textContent).toContain('Add')
  await click('Close comparison')
  expect(query('.cx-why').textContent).toContain('Oak 1.0 wins')
  await click('Mod list')
  await act(async () => labelled('Enable Oak').click())
  await click('Conflicts')
  expect(query('.cx-why').textContent).toContain('Snow 1.0 wins')
  await click('Discard')
  await click('Mod list')
  await click('Remove Oak')
  await click('Save changes')
  expect((await dispatch({ type: 'load' })).profiles[0].policy.rules).toEqual([])
})

test('the Mod Organizer previews a change before saving, keeps its place and imports a dropped ZIP', async () => {
  await act(async () => root.unmount())
  live = true
  const oak = await api.importZip(1, { name: 'Oak', version: '1.0', category: '', author: '' })
  const snow = await api.importZip(2, { name: 'Snow', version: '1.0', category: '', author: '' })
  const rows = [oak, snow].map((r) => ({ variantId: r.variantId, enabled: true }))
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  const other = (await dispatch({ type: 'create', name: 'Other' })).selectedId!
  await dispatch({ type: 'select', id: 'default' })
  // The first save above made revision 2, which is what this fake target holds.
  const idle = { folder: null, missing: false, managed: 0, released: [], recovery: null }
  const deployed = { id: 'default', name: 'Default', revision: 2 }
  await mount(
    api,
    { inspect: async (req) => bridge({ preview: req }), compare: async () => null },
    { status: async () => ({ ...idle, deployed }) } as Partial<DeploymentApi> as DeploymentApi,
  )
  const conflicts = (name: string) =>
    labelled('Enable ' + name)
      .closest('tr')!
      .querySelector('.conflicts-col')!.textContent
  const enabled = async () =>
    (await dispatch({ type: 'load' })).profiles
      .find((p) => p.id === 'default')!
      .rows.map((r) => r.enabled)
  await click('Mod Organizer')
  expect(query('.mo-deploy b').textContent).toBe('Deployed')
  expect(conflicts('Oak')).toContain('1 lost')
  expect(conflicts('Snow')).toContain('1 won')
  await act(async () => labelled('Enable Snow').click())
  expect(query('.mo-deploy b').textContent).toBe('Earlier version deployed')
  expect(conflicts('Oak')).toBe('')
  expect(await enabled()).toEqual([true, true])
  await click('Save changes')
  expect(await enabled()).toEqual([true, false])
  expect(query('.mo-deploy b').textContent).toBe('Earlier version deployed')
  // Another window renames the profile, so the revision held here is out of date.
  await dispatch({ type: 'rename', target: { id: 'default', revision: 3 }, name: 'Renamed' })
  await click('Move down Oak')
  await click('Discard')
  expect(labelled('Enable Oak').closest('tr')!.sectionRowIndex).toBe(0)
  expect(query('[role=alert]').textContent).toContain('This profile changed elsewhere')
  await click('Reload')
  expect(document.querySelector('[role=alert]')).toBeNull()
  await input(query('.organizer [aria-label=Profile]'), other)
  expect(query('.organizer').textContent).toContain('No mods in this profile')
  expect(query('.mo-deploy b').textContent).toBe('Not deployed')
  // Another window switches profile during the import. The result must stay on screen.
  await dispatch({ type: 'select', id: 'default' })
  await act(async () => drop({ Ok: [archive(3)] }))
  await click('Import')
  await click('Done')
  await click('Add Pines')
  expect(query('.mo-active').textContent).toBe('Active 2 of 3')
})
test('a ZIP dropped on the Mod Organizer without any profile still opens the import', async () => {
  await startLibrary()
  await dispatch({ type: 'delete', target: { id: 'default', revision: 1 } })
  await act(async () => root.unmount())
  await mount(api, { inspect: async () => Promise.reject(), compare: async () => null })
  await click('Mod Organizer')
  expect(query('h1').textContent).toBe('Create a profile')
  await act(async () => drop({ Ok: [archive(1)] }))
  await click('Import')
  await click('Done')
  expect((await dispatch({ type: 'load' })).variants).toHaveLength(1)
})
