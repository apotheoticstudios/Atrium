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
  installed,
  key,
  labelled,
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
  until,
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
  expect(document.querySelector('dialog')).toBeNull()
  await saved()
  expect(text('.at-corner')).toBe('Installed Pines 1.0')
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
  await drop(offerOf(1), offerOf(2))
  await installed()
  expect(text('.at-corner')).toBe('Installed 2 mods')
  expect(await versions()).toEqual(['Pines 1.0', 'Pines 2.0'])
  const { variants } = await load()
  const newest = variants.find((v) => v.version === '2.0')!
  expect((await profile()).rows).toEqual([{ variantId: newest.id, enabled: true }])

  expect(document.querySelectorAll('.at-libinfo .v')).toHaveLength(2)

  await press('Delete version 2.0')
  expect(text('dialog')).toContain('This also takes it out of Default. This frees')
  await press('Cancel')
  expect(await versions()).toHaveLength(2)
  await press('Delete version 1.0')
  expect(text('dialog')).not.toContain('takes it out')
  await press('Delete')
  expect(await versions()).toEqual(['Pines 2.0'])
  // A single version is in the list already, so the panel has no list of versions.
  expect(document.querySelector('.at-libinfo .v')).toBeNull()
})

test('many archives that fail share one notice', async () => {
  let damaged = true
  const reasons = new Map([[2, 'The drive is full.']])
  await mount({
    library: {
      ...library,
      prepare: async (token) => {
        if (damaged) throw { code: 'BAD_ZIP', message: reasons.get(token) ?? 'It is damaged.' }
      },
    },
  })
  const names = ['Oak', 'Fir', 'Elm', 'Ash']
  await drop(...names.map((name, i) => offerOf(i + 1, `${name} v1.0.zip`)))
  await until(() => text('.at-corner').includes('4 mods'))
  expect(document.querySelectorAll('.at-corner [role=alert]')).toHaveLength(1)
  expect(text('.at-corner [role=alert]')).toContain('Can’t install 4 modsThe reasons differ.')
  await press('Show mods')
  expect(text('dialog')).toContain('Fir: The drive is full.')
  await press('Done')

  reasons.clear()
  await press('Try again')
  await until(() => text('.at-corner').includes('4 modsIt is damaged.'))
  expect(text('.at-corner')).toContain('Can’t install 4 modsIt is damaged.')
  damaged = false
  await press('Try again')
  await installed()
  expect((await versions()).sort()).toEqual(['Ash 1.0', 'Elm 1.0', 'Fir 1.0', 'Oak 1.0'])
  expect(document.querySelector('.at-corner [role=alert]')).toBeNull()
})

test('the next archives are unpacked meanwhile, and the order stays the one of the queue', async () => {
  const asked = new Map<number, { done: () => void; fail: () => void }>()
  const cancelled: number[] = []
  await mount({
    library: {
      ...library,
      prepare: (token) =>
        new Promise((done, reject) => {
          const fail = () => reject({ code: 'BAD_ZIP', message: 'This archive is damaged.' })
          asked.set(token, { done: () => done(), fail })
        }),
      cancel: async (token) => void cancelled.push(token),
    },
  })
  const names = ['Oak', 'Fir', 'Elm', 'Ash', 'Yew', 'Bay', 'Box']
  const offers = names.map((name, i) => offerOf(i + 1, `${name} v1.0.zip`))
  await drop(...offers)
  const tokens = offers.map(({ token }) => token)
  expect([...asked.keys()]).toEqual(tokens.slice(0, 5))
  expect(text('.at-adding')).toContain('Installing Oak')
  expect(text('.at-adding')).toContain('6 more mods after this')

  // They end in any order.
  await act(async () => {
    asked.get(4)!.done()
    asked.get(2)!.fail()
  })
  await wait()
  expect(await versions()).toEqual([])
  await act(async () => asked.get(1)!.done())
  await saved()
  // One that fails or is left out changes nothing for the others.
  expect(text('[role=alert]')).toContain('Can’t install FirThis archive is damaged.')
  expect(text('.at-adding')).toContain('Installing Elm')
  expect([...asked.keys()]).toEqual(tokens)
  await press('Cancel Elm')
  expect(cancelled).not.toContain(4)
  await act(async () => [3, 5, 6, 7].forEach((token) => asked.get(token)!.done()))
  await installed()
  const { variants } = await load()
  const order = async () =>
    (await profile()).rows.map((row) => variants.find((v) => v.id === row.variantId)?.name)
  expect(await order()).toEqual(['Oak', 'Ash', 'Yew', 'Bay', 'Box'])

  await press('Try again')
  await act(async () => asked.get(2)!.done())
  await installed()
  expect((await versions()).includes('Fir 1.0')).toBe(true)
  expect(document.querySelector('[role=alert]')).toBeNull()
  expect(new Set(cancelled)).toEqual(new Set(tokens))
})

test('importing a ZIP again repairs files that the library lost', async () => {
  await mount()
  await drop(offerOf(1))
  await installed()
  rmSync(join(app.dir, 'library.library', 'blobs'), { recursive: true })
  const [{ archive }] = (await load()).variants
  await drop({ ...offerOf(1), bytes: archive!.bytes })
  await saved()
  expect(text('.at-note:last-child')).toContain('Repaired Pines 1.0')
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
  // More ZIPs join the queue without touching the import that is running.
  await drop(offerOf(2))
  expect(text('.at-adding')).toContain('1 more mod after this')
  expect(app.guard!(() => {})).toBe(true)
  await wait()
  expect(text('.at-corner')).toContain('Atrium is still working')
  const progress = { stage: 'Extracting files', done: 4, total: 10, cancellable: false }
  await act(async () => notify({ token: 2, progress }))
  expect(text('.at-adding [role=status]')).toBe('Reading archive')
  await act(async () => notify({ token: 1, progress }))
  expect(text('.at-adding [role=status]')).toBe('Extracting files')
  expect(query('.at-adding .at-track i').style.width).toBe('40%')
  expect(button('Cancel Pines')!.disabled).toBe(true)
  await act(async () => notify({ token: 1, progress: { ...progress, cancellable: true } }))
  await press('Cancel Pines')
  expect(cancelled).toBe(1)
  expect(text('.at-adding')).not.toContain('more')
  await press('Cancel Pines')
  expect(cancelled).toBe(2)
  expect(document.querySelector('.at-adding')).toBeNull()
  expect(app.guard!(() => {})).toBe(false)
  expect(await versions()).toEqual([])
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
  expect(text('dialog h2')).toBe('Pines')
  expect(button('Install')!.disabled).toBe(true)
  const [, large] = document.querySelectorAll<HTMLInputElement>('dialog input')
  await act(async () => large.click())
  await wait()
  const choices = [{ step: 0, group: 0, options: [1] }]
  expect(asked).toEqual([choices])
  expect(text('dialog footer')).toContain('1 file')
  await press('Install')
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
  expect(asked).toEqual(['0.png', '1.png', '2.png', '3.png'])
  await act(async () => ends[2](new ArrayBuffer(3)))
  await wait(50)
  expect(document.querySelectorAll('dialog img[src]')).toHaveLength(1)
  expect(asked).toHaveLength(5)
  expect(closed).toEqual([])
  await press('Cancel')
  expect(await versions()).toEqual([])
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
  }
  await visit('mods')
  await again()
  expect(on()).toEqual([false, true])
  await press('Install')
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
  await installed()
  expect(text('.at-corner')).toContain('Installed all files of Pines 1.0')
  expect(text('.at-corner')).toContain('which Atrium never runs')
  expect(await versions()).toEqual(['Pines 1.0'])
})

test('what looks wrong about an archive is said once it is installed', async () => {
  const importZip: LibraryApi['importZip'] = async (...all) => ({
    ...(await library.importZip(...all)),
    notes: ['Nothing in this archive looks like files for Skyrim.'],
  })
  await mount({ library: { ...library, importZip } })
  await drop(offerOf(1))
  await installed()
  expect(text('.at-corner')).toContain('Check Pines 1.0')
  expect(text('.at-corner')).toContain('Nothing in this archive looks like files for Skyrim.')
  expect(await versions()).toEqual(['Pines 1.0'])
})

test('mods go in and out of any profile, and deleting one takes it out of all of them', async () => {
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
  await press('All3')
  const oak = [...document.querySelectorAll<HTMLElement>('main .at-mod[data-id]')][1]
  await act(async () => oak.click())
  await press('Other')
  await key(oak, 'Delete')
  expect(text('dialog')).toContain('This also takes it out of Default and Other.')
  await press('Delete')
  await saved()
  expect(await versions()).toEqual(['Fir 1.0', 'Snow 1.0'])
  expect((await profile()).rows).toHaveLength(1)
  expect((await profile('Other')).rows).toHaveLength(1)
  expect((await load()).selectedId).toBe('default')
  await type(document.querySelector('[aria-label="Search the library"]')!, 'zzz')
  expect(text('.at-none')).toBe('No mods match.')
})

/** Rows of Clean up: what they say, and whether they are ticked. */
const ticks = () =>
  [...document.querySelectorAll('.at-clean [role=checkbox]')].map((row) => [
    [...row.children]
      .slice(1, 3)
      .map((part) => part.textContent!.split(',')[0])
      .join(' '),
    row.getAttribute('aria-checked'),
  ])
const tick = (name: string) =>
  act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-clean [role=checkbox]')]
      .find((row) => row.textContent!.startsWith(name))!
      .click(),
  )
/** Oak is in use with an older version, Snow only in another profile, and Fir and Elm nowhere. */
async function unusedMods() {
  await add('Oak', 1)
  const rows = [await add('Oak', 2, '2.0'), await add('Snow', 3)]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  await dispatch({ type: 'create', name: 'Other', source: { id: 'default', revision: 2 } } as never)
  await dispatch({ type: 'select', id: 'default' })
  const { revision } = await profile()
  await dispatch({ type: 'save', target: { id: 'default', revision }, rows: rows.slice(0, 1) })
  await add('Fir', 4)
  await add('Elm', 5)
}

test('Clean up ticks whole groups, and never lists what any profile has', async () => {
  await unusedMods()
  await mount()
  await visit('library')
  await press('Clean up')
  expect(ticks()).toEqual([
    ['Older versions 1 version', 'true'],
    ['Oak 1.0', 'true'],
    ['In no profile 2 mods', 'false'],
    ['Elm 1.0', 'false'],
    ['Fir 1.0', 'false'],
  ])
  const group = () => ticks()[2][1]
  await tick('Elm')
  expect(group()).toBe('mixed')
  await tick('In no profile')
  expect(group()).toBe('true')
  expect(text('.at-clean .primary')).toMatch(/^Delete 3, /)
  await tick('In no profile')
  expect(group()).toBe('false')
  await tick('Older versions')
  expect(document.querySelector<HTMLButtonElement>('.at-clean .primary')!.disabled).toBe(true)
})

test('all unused mods go in one go, and a stop on the way lists what is left', async () => {
  await unusedMods()
  let broken = true
  const remove: LibraryApi['remove'] = async (id) => {
    const { name } = (await load()).variants.find((v) => v.id === id)!
    if (name === 'Fir' && broken) throw { code: 'IO', message: 'The drive is gone.' }
    await library.remove(id)
  }
  await mount({ library: { ...library, remove } })
  await visit('library')
  await rightClick(document.querySelector('main .at-mod[data-id]')!)
  const items = [...document.querySelectorAll('#at-libmenu button')].map((b) => b.textContent)
  expect(items.at(-1)).toBe('Delete all unused mods')
  await press('Delete all unused mods')
  expect(ticks().map(([, ticked]) => ticked)).toEqual(['false', 'false', 'true', 'true', 'true'])
  await act(async () => query('.at-clean .primary').click())
  await wait(200)
  expect(text('.at-clean [role=alert]')).toBe('The drive is gone.')
  expect(ticks().slice(2)).toEqual([
    ['In no profile 1 mod', 'true'],
    ['Fir 1.0', 'true'],
  ])
  expect(await versions()).toEqual(['Fir 1.0', 'Oak 1.0', 'Oak 2.0', 'Snow 1.0'])

  broken = false
  await act(async () => query('.at-clean .primary').click())
  await wait(200)
  expect(document.querySelector('.at-clean')).toBeNull()
  expect(await versions()).toEqual(['Oak 1.0', 'Oak 2.0', 'Snow 1.0'])
  expect((await profile()).rows).toHaveLength(1)
  expect((await profile('Other')).rows).toHaveLength(2)
  await rightClick(document.querySelector('main .at-mod[data-id]')!)
  expect(button('Delete all unused mods')).toBeUndefined()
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

test('a list comes back as it was left, but without its search', async () => {
  await twoMods()
  await mount()
  await visit('mods')
  const list = () => query('.at-modlist')
  const names = () => [...list().querySelectorAll('.at-mod .name')].map((el) => el.textContent)
  const order = names()
  await press('Name')
  await press('Name')
  const sorted = names()
  expect(sorted).toEqual([...order].sort().reverse())
  list().scrollTop = 40
  await visit('library')
  await visit('mods')
  expect(names()).toEqual(sorted)
  expect(list().scrollTop).toBe(40)
  await type(labelled('Search mods'), order[0]!)
  await visit('library')
  await visit('mods')
  expect(labelled<HTMLInputElement>('Search mods').value).toBe('')
  expect(names()).toEqual(sorted)
  expect(list().scrollTop).toBe(0)
})
