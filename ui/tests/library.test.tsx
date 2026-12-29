import { readdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Choice, LibraryApi, Offer, Wizard } from '../types'
import {
  add,
  app,
  button,
  column,
  dispatch,
  field,
  key,
  library,
  load,
  mount,
  offerOf,
  press,
  profile,
  query,
  rightClick,
  saved,
  text,
  twoMods,
  type,
  visit,
  wait,
} from './app'

const drop = async (...offers: Offer[]) => {
  await act(async () => app.drop({ Ok: offers }))
  await wait()
}
/** What the desktop tells about archives. The window and its queue both listen. */
const hearing = () => {
  type Listener = Parameters<LibraryApi['progress']>[0]
  const all = new Set<Listener>()
  return {
    notify: (update: Parameters<Listener>[0]) => all.forEach((listener) => listener(update)),
    progress: async (listener: Listener) => {
      all.add(listener)
      return () => void all.delete(listener)
    },
  }
}
const versions = async () => (await load()).variants.map((v) => `${v.name} ${v.version}`).sort()

test('the first start leads to an empty library, and a ZIP into the open profile', async () => {
  localStorage.clear()
  await mount()
  expect(text('main')).toBe('')
  await press('Start')
  expect(text('.at-none')).toBe('Drop mod files here.')
  await press('Import')
  expect(field('Name').value).toBe('Pines')
  expect(field('Version').value).toBe('1.0')
  await press('Import')
  await saved()
  expect(document.querySelector('dialog')).toBeNull()
  expect(column('> .name')).toEqual(['Pines'])
  expect((await profile()).rows).toHaveLength(1)
  await mount()
  expect(text('.at-first')).toBe('')
})

test('a mod has the same size in Mods, in Library and in its details', async () => {
  await twoMods()
  await mount()
  const { variants } = await load()
  const { bytes, expandedBytes } = variants.find((v) => v.name === 'Oak')!.archive!
  const size = `${bytes + expandedBytes} B`
  expect(column('> :last-child')[0]).toBe(size)
  await rightClick(query('main .at-mod[data-i="0"]'))
  await press('Details')
  expect(text('.at-details')).toContain(`Size${size}, ${expandedBytes} B of it unpacked`)
  await visit('library')
  expect(column('> :last-child')[0]).toBe(size)
})

test('several ZIPs come one after another, and a new version replaces the old one', async () => {
  await mount()
  await drop(offerOf(1), offerOf(2), offerOf(3))
  expect(text('dialog')).toContain('1 of 3')
  await press('Import')
  expect(text('dialog')).toContain('2 of 3')
  expect(text('dialog')).toContain('A new version. 1.0 stays in the library.')
  await press('Import')
  await press('Skip')
  await saved()
  expect(await versions()).toEqual(['Pines 1.0', 'Pines 2.0'])
  const { variants } = await load()
  const newest = variants.find((v) => v.version === '2.0')!
  expect((await profile()).rows).toEqual([{ variantId: newest.id, enabled: true }])

  expect(document.querySelectorAll('.at-libinfo .v')).toHaveLength(2)

  // Only the version that no profile has can go.
  expect(button('Delete version 2.0')!.disabled).toBe(true)
  await press('Delete version 1.0')
  await press('Cancel')
  expect(await versions()).toHaveLength(2)
  await press('Delete version 1.0')
  await press('Delete')
  expect(await versions()).toEqual(['Pines 2.0'])
  // A single version is in the list already, so the panel has no list of versions.
  expect(document.querySelector('.at-libinfo .v')).toBeNull()
})

test('the next archives are unpacked meanwhile, and the order stays the one of the queue', async () => {
  const { notify, progress: listen } = hearing()
  const asked = new Map<number, { done: () => void; fail: () => void }>()
  const cancelled: number[] = []
  await mount({
    library: {
      ...library,
      progress: listen,
      prepare: (token) =>
        new Promise((done, fail) => asked.set(token, { done: () => done(), fail: () => fail({}) })),
      cancel: async (token) => void cancelled.push(token),
    },
  })
  const names = ['Oak', 'Fir', 'Elm', 'Ash', 'Yew', 'Bay', 'Box']
  const offers = names.map((name, i) => offerOf(i + 1, `${name} v1.0.zip`))
  await drop(...offers)
  const tokens = offers.map(({ token }) => token)
  const next = () => [...document.querySelectorAll('.at-after li')].map((li) => li.textContent)
  expect([...asked.keys()]).toEqual(tokens.slice(0, 5))
  expect(next()).toEqual(['Fir', 'Elm', 'Ash', 'Yew'].map((name) => `${name} v1.0.zipWaiting`))

  // They end in any order.
  const progress = { stage: 'Extracting files', done: 9, total: 20, cancellable: true }
  await act(async () => {
    asked.get(tokens[3])!.done()
    asked.get(tokens[2])!.fail()
    notify({ token: tokens[1], progress })
    notify({ token: tokens[4], progress: { ...progress, stage: 'Checking archive' } })
    notify({ token: 999, progress })
  })
  expect(next()).toEqual([
    'Fir v1.0.zipUnpacking 45%',
    'Elm v1.0.zipCan’t open',
    'Ash v1.0.zipReady',
    'Yew v1.0.zipReading',
  ])
  await press('Import')
  expect([...asked.keys()]).toEqual(tokens.slice(0, 6))
  expect(next()).toHaveLength(4)
  await press('Import')
  // One that fails or is left out changes nothing for the others.
  await press('Skip')
  await press('Import')
  await saved()
  const { variants } = await load()
  const rows = (await profile()).rows
  expect(rows.map((row) => variants.find((v) => v.id === row.variantId)!.name)).toEqual([
    'Oak',
    'Fir',
    'Ash',
  ])
  expect(new Set(cancelled)).toEqual(new Set(tokens.slice(0, 4)))
  await press('Cancel')
  expect(document.querySelector('dialog')).toBeNull()
  expect(new Set(cancelled)).toEqual(new Set(tokens))
})

test('importing a ZIP again repairs files that the library lost', async () => {
  await mount()
  await drop(offerOf(1))
  await press('Import')
  await saved()
  rmSync(join(app.dir, 'library.library', 'blobs'), { recursive: true })
  const [{ archive }] = (await load()).variants
  await drop({ ...offerOf(1), bytes: archive!.bytes })
  expect(text('dialog')).toContain('Importing it again repairs it.')
  await press('Import')
  expect(text('.at-note')).toContain('Repaired Pines 1.0')
  expect(readdirSync(join(app.dir, 'library.library', 'blobs'))).toHaveLength(1)
})

test('an import shows how far it is, can be cancelled and keeps the window open', async () => {
  const { notify, progress: listen } = hearing()
  let fail!: () => void
  let cancelled: number | undefined
  await mount({
    library: {
      ...library,
      progress: listen,
      importZip: () =>
        new Promise((_, reject) => (fail = () => reject({ code: 'CANCELLED', message: '' }))),
      cancel: async (token) => {
        cancelled = token
        fail()
      },
    },
  })
  await drop(offerOf(1))
  await press('Import')
  // More ZIPs join the queue without touching the import that is running.
  await drop(offerOf(2))
  expect(text('dialog')).toContain('1 of 2')
  expect(app.guard!(() => {})).toBe(true)
  const progress = { stage: 'Extracting files', done: 4, total: 10, cancellable: false }
  await act(async () => notify({ token: 2, progress }))
  expect(text('dialog [role=status]')).toBe('Preparing')
  await act(async () => notify({ token: 1, progress }))
  expect(text('dialog [role=status]')).toBe('Extracting files')
  expect(query('dialog .at-track i').style.width).toBe('40%')
  expect(button('Cancel')!.disabled).toBe(true)
  await act(async () => notify({ token: 1, progress: { ...progress, cancellable: true } }))
  await press('Cancel')
  expect(cancelled).toBe(1)
  expect(text('dialog')).toContain('Pines v2.0.zip')
  await press('Cancel')
  expect(app.guard!(() => {})).toBe(false)
  expect(await versions()).toEqual([])
})

test('a large archive shows how far the reading is, and closing the window ends it', async () => {
  const { notify, progress: listen } = hearing()
  const ends: (() => void)[] = []
  const cancelled: number[] = []
  await mount({
    library: {
      ...library,
      progress: listen,
      installer: () => new Promise((resolve) => ends.push(() => resolve(null))),
      cancel: async (token) => void cancelled.push(token),
    },
  })
  const bar = () => document.querySelector('dialog [role=status]')?.textContent
  await drop(offerOf(1), offerOf(2), offerOf(3))
  // A small one would be done by now.
  expect(bar()).toBeUndefined()
  await wait(350)
  expect(bar()).toBe('Reading archive')
  const progress = { stage: 'Reading installer', done: 3, total: 4, cancellable: true }
  await act(async () => notify({ token: 1, progress }))
  expect(bar()).toBe('Reading installer')
  expect(query('dialog .at-track i').style.width).toBe('75%')
  expect(button('Import')!.disabled).toBe(true)
  expect(cancelled).toEqual([])
  await press('Skip')
  expect(cancelled).toEqual([1])

  expect(text('dialog')).toContain('2 of 3')
  await wait(350)
  expect(bar()).toBe('Reading archive')
  await act(async () => ends[1]())
  expect(bar()).toBeUndefined()
  expect(button('Import')!.disabled).toBe(false)
  await press('Skip')
  await press('Cancel')
  expect(document.querySelector('dialog')).toBeNull()
  expect(cancelled).toEqual([1, 2, 3])
})

test('the pages of an installer decide what is imported', async () => {
  const asked: Choice[][] = []
  const wizard = (choices: Choice[]): Wizard => {
    const on = choices[0]?.options ?? []
    const option = (name: string, i: number) => ({
      ...{ name, description: '', image: null, kind: 'optional' as const },
      ...{ on: on.includes(i), locked: false, fits: [], lacks: [] },
    })
    const group = { name: 'Size', kind: 'exactlyOne' as const, complete: on.length > 0 }
    const options = ['Small', 'Large'].map(option)
    return {
      ...{ name: 'Pines', image: null, unmet: null, missing: [], bytes: 5 },
      pages: [{ step: 0, name: 'Textures', groups: [{ ...group, options }] }],
      ready: on.length > 0,
      files: on.length,
    }
  }
  const sent: unknown[] = []
  await mount({
    library: {
      ...library,
      installer: async () => wizard([]),
      pages: async (_, choices) => {
        asked.push(choices)
        return wizard(choices)
      },
      importZip: async (token, details, choices) => {
        sent.push(choices)
        return library.importZip(token, details, choices)
      },
    },
  })
  await drop(offerOf(1))
  await press('Next')
  expect(button('Import')!.disabled).toBe(true)
  const [, large] = document.querySelectorAll<HTMLInputElement>('dialog input')
  await act(async () => large.click())
  await wait()
  const choices = [{ step: 0, group: 0, options: [1] }]
  expect(asked).toEqual([choices])
  expect(text('dialog footer')).toContain('1 file')
  await press('Import')
  await saved()
  expect(sent).toEqual([choices])
  expect(await versions()).toEqual(['Pines 1.0'])
})

test('an installer asks for a few pictures at a time, and for none once it is closed', async () => {
  const options = [...Array(9).keys()].map((i) => ({
    ...{ name: `Bark ${i}`, description: '', image: `${i}.png`, kind: 'optional' as const },
    ...{ on: false, locked: false, fits: [], lacks: [] },
  }))
  const group = { name: 'Bark', kind: 'any' as const, complete: true, options }
  const asked: string[] = []
  const ends: ((image: ArrayBuffer) => void)[] = []
  const closed: number[] = []
  await mount({
    library: {
      ...library,
      installer: async () => ({
        ...{ name: 'Pines', image: null, unmet: null, missing: [], bytes: 5, ready: true },
        ...{ files: 1, pages: [{ step: 0, name: 'Bark', groups: [group] }] },
      }),
      image: (_, image) => {
        asked.push(image)
        return new Promise((resolve) => ends.push(resolve))
      },
      closeInstaller: async (token) => void closed.push(token),
    },
  })
  await drop(offerOf(1))
  await press('Next')
  expect(asked).toEqual(['0.png', '1.png', '2.png', '3.png'])
  await act(async () => ends[2](new ArrayBuffer(3)))
  await wait(50)
  expect(document.querySelectorAll('dialog img[src]')).toHaveLength(1)
  expect(asked).toHaveLength(5)
  expect(closed).toEqual([])
  await press('Back')
  expect(closed).toEqual([1])
  await act(async () => ends.forEach((end) => end(new ArrayBuffer(3))))
  await wait(50)
  expect(asked).toHaveLength(5)
})

test('installing a mod again starts with what was chosen the last time', async () => {
  await twoMods()
  const old = [{ step: 0, group: 0, options: [1] }]
  const wizard = (choices: Choice[]): Wizard => {
    const on = choices[0]?.options ?? [0]
    const options = ['Small', 'Large'].map((name, i) => ({
      ...{ name, description: '', image: null, kind: 'optional' as const },
      ...{ on: on.includes(i), locked: false, fits: [], lacks: [] },
    }))
    const group = { name: 'Size', kind: 'exactlyOne' as const, complete: true, options }
    return {
      ...{ name: 'Oak', image: null, unmet: null, missing: [], bytes: 5, ready: true, files: 1 },
      pages: [{ step: 0, name: 'Textures', groups: [group] }],
    }
  }
  const sent: unknown[] = []
  let fits = true
  await mount({
    // The bridge has no archives with an installer.
    dispatch: async (action) => {
      const all = await dispatch(action)
      all.variants.forEach((v) => (v.archive = { ...v.archive!, choices: old }))
      return all
    },
    library: {
      ...library,
      installer: async () => wizard([]),
      pages: async (_, choices) => {
        if (!fits) throw { code: 'BAD_CHOICE', message: 'These choices do not fit.' }
        return wizard(choices)
      },
      importZip: async (token, details, choices) => {
        sent.push(choices)
        return library.importZip(token, details, choices)
      },
    },
  })
  const on = () =>
    [...document.querySelectorAll<HTMLInputElement>('dialog input')].map((el) => el.checked)
  const again = async () => {
    await act(async () =>
      query('.at-modlist .at-mod').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true })),
    )
    await press('Reinstall')
    await wait(100)
    await press('Next')
  }
  await visit('mods')
  await again()
  expect(on()).toEqual([false, true])
  await press('Import')
  await saved()
  expect(sent).toEqual([old])
  expect((await profile()).rows).toHaveLength(2)

  fits = false
  await again()
  expect(on()).toEqual([true, false])
})

test('a script is never run, and says so before the files are imported whole', async () => {
  await mount({
    library: {
      ...library,
      installer: async () => Promise.reject({ code: 'SCRIPTED_INSTALLER', message: 'A script.' }),
    },
  })
  await drop(offerOf(1))
  expect(text('dialog')).toContain('which Atrium never runs')
  await press('Import all files')
  await saved()
  expect(await versions()).toEqual(['Pines 1.0'])
})

test('mods go in and out of any profile, and only unused ones can be deleted', async () => {
  await twoMods()
  await add('Fir', 3)
  await dispatch({ type: 'create', name: 'Other' })
  await dispatch({ type: 'select', id: 'default' })
  await mount()
  await visit('library')
  expect(column('> .name')).toEqual(['Fir', 'Oak', 'Snow'])
  await press('Not used1')
  expect(column('> .name')).toEqual(['Fir'])
  await press('Other')
  expect((await profile('Other')).rows).toHaveLength(1)
  // The open profile stays the same one.
  expect((await load()).selectedId).toBe('default')
  expect(button('Delete')!.disabled).toBe(true)
  await press('Other')
  await key(query('main .at-mod[data-id]'), 'Delete')
  await press('Delete')
  expect(await versions()).toEqual(['Oak 1.0', 'Snow 1.0'])
  await type(document.querySelector('[aria-label="Search the library"]')!, 'zzz')
  expect(text('.at-none')).toBe('No mods match.')
})

test('a column keeps the width it was given, and a double click takes it back', async () => {
  await twoMods()
  // jsdom lays nothing out.
  const width = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'offsetWidth')!
  Object.defineProperty(HTMLElement.prototype, 'offsetWidth', { configurable: true, value: 200 })
  try {
    const own = () => query('.at-library').style.getPropertyValue('--w2')
    const bar = () => query('.at-library [aria-label="Resize Version"]')
    await mount()
    await visit('library')
    await key(bar(), 'ArrowLeft')
    expect(own()).toBe('208px')
    // The names give the room, not the column on the other side.
    expect(query('.at-library').style.getPropertyValue('--w3')).toBe('200px')
    await mount()
    await visit('library')
    expect(own()).toBe('208px')
    await act(async () => bar().dispatchEvent(new MouseEvent('dblclick', { bubbles: true })))
    expect(own()).toBe('')
  } finally {
    Object.defineProperty(HTMLElement.prototype, 'offsetWidth', width)
  }
})
