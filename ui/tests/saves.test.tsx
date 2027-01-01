import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Event } from '../history'
import type { LogsApi } from '../logs'
import {
  app,
  bridge,
  button,
  deployment,
  desk,
  dispatch,
  field,
  key,
  labelled,
  load,
  mount,
  press,
  query,
  text,
  type,
  visit,
  wait,
} from './app'

const folder = (group: string, id = 'default') => {
  const path = join(app.dir, 'library.library', 'profiles', id, group)
  mkdirSync(path, { recursive: true })
  return path
}
const long = (n: number) => {
  const bytes = Buffer.alloc(4)
  bytes.writeUInt32LE(n)
  return bytes
}
const word = (text: string) => {
  const bytes = Buffer.alloc(2)
  bytes.writeUInt16LE(text.length)
  return Buffer.concat([bytes, Buffer.from(text)])
}
/** A save as Skyrim writes it, without compression. */
function game(name: string, character: string, level: number, plugins: string[], id?: string) {
  const head = Buffer.concat([
    ...[long(12), long(level), word(character), long(level), word('Whiterun')],
    ...[word('012.34.56'), word('NordRace'), Buffer.alloc(18), long(0), long(0), Buffer.alloc(2)],
  ])
  const lists = Buffer.concat([
    Buffer.from([plugins.length]),
    ...plugins.map(word),
    Buffer.alloc(2),
  ])
  const body = Buffer.concat([Buffer.from([78]), long(lists.length), lists])
  const file = [Buffer.from('TESV_SAVEGAME'), long(head.length), head, body]
  writeFileSync(join(folder('saves', id), name), Buffer.concat(file))
}
/** A plugin that has nothing in it. */
const plugin = [...Buffer.from('TES4'), ...Array<number>(20).fill(0)]
const rows = () => [...document.querySelectorAll<HTMLElement>('.at-saves .at-mod')]
const fact = (label: string) =>
  [...document.querySelectorAll('button')].find((b) => b.ariaLabel?.startsWith(label + ':'))!
async function open(label: string) {
  await visit('profiles')
  await wait(100)
  await act(async () => fact(label).click())
  await wait(200)
}

test('the menu of a profile opens its folder', async () => {
  const asked: unknown[] = []
  const ask: typeof desk.ask = (type, more) => (asked.push([type, more]), desk.ask(type, more))
  await mount({ desk: { ...desk, ask } })
  await visit('profiles')
  await act(async () => {
    query('.at-card').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }))
  })
  await press('Open folder')
  expect(asked).toContainEqual(['profileFolder', { id: 'default' }])
  expect(document.querySelector('main [role=alert]')).toBeNull()
})

test('the saves of a profile show what they miss, and turn that on', async () => {
  const own = (name: string, fixture: number) => {
    const details = { name, version: '1.0', category: '', author: '' }
    const files = [[name + '.esp', plugin]]
    return (bridge({ fixture, details, files }) as { variantId: string }).variantId
  }
  const oak = { variantId: own('Oak', 1), enabled: false }
  own('Snow', 2)
  await dispatch({
    type: 'save',
    target: { id: 'default', revision: 1 },
    rows: [oak],
  })
  game('Save1.ess', 'Lydia', 31, ['Oak.esp', 'Snow.esp', 'Gone.esp'])
  game('Save2.ess', 'Serana', 12, [])
  writeFileSync(join(folder('saves'), 'Save3.ess'), 'broken')
  await mount()
  await wait(300)
  await open('Saves')
  expect(rows()).toHaveLength(3)
  const lydia = rows().find((row) => row.textContent!.includes('Lydia'))!
  expect(lydia.textContent).toContain('Level 31Whiterun12:34')
  expect(lydia.textContent).toContain('3 missing')
  await act(async () => lydia.click())
  await wait(200)
  const needs = () => [...document.querySelectorAll('.needs li')].map((li) => li.textContent)
  expect(needs()).toEqual([
    'Oak.espIn Oak 1.0',
    'Snow.espIn Snow 1.0',
    'Gone.espNot in your library',
  ])
  await press('Enable 2 mods')
  await wait(1500)
  expect((await load()).profiles[0].rows.map((row) => row.enabled)).toEqual([true, true])
  expect(rows().find((row) => row.textContent!.includes('Lydia'))!.textContent).toContain(
    '1 missing',
  )
  // One that cannot be read says why.
  await act(async () =>
    rows()
      .find((row) => row.textContent!.includes('Save3'))!
      .click(),
  )
  expect(text('.at-saves')).toContain('Atrium cannot read this save.')
})

test('saves are copied, removed and kept from other profiles', async () => {
  const other = (await dispatch({ type: 'create', name: 'Survival' })).selectedId!
  await dispatch({ type: 'select', id: 'default' })
  for (const n of [1, 2, 3]) game(`Save${n}.ess`, 'Hero ' + n, n, [])
  await mount()
  await wait(300)
  await open('Saves')
  const only = () => button('Only this profile sees its saves')!
  expect(only().ariaChecked).toBe('false')
  await act(async () => only().click())
  await wait(100)
  expect(only().ariaChecked).toBe('true')
  expect(await desk.ask('ownSaves', { profileId: 'default' })).toBe(true)

  // The keyboard picks as in every list.
  await act(async () => rows()[0].focus())
  await key(rows()[0], 'End')
  await wait(50)
  expect(document.activeElement).toBe(rows()[2])
  await key(rows()[2], 'Home', { shiftKey: true })
  expect(text('[role=status]')).toContain('3 selected')
  await key(rows()[0], 'Escape')
  await key(rows()[0], ' ')
  await key(rows()[0], 'ArrowDown', { shiftKey: true })
  expect(text('[role=status]')).toContain('2 selected')
  await press('Copy to')
  await press('Survival')
  await wait(200)
  expect(text('.at-saves [role=status]')).toBe('Copied 2 saves to Survival')
  await press('Copy to')
  await press('Survival')
  await wait(200)
  expect(text('.at-saves [role=alert]')).toContain('The other profile has a save of this name.')
  expect(readFileSync(join(folder('saves', other), 'Save3.ess')).length).toBeGreaterThan(50)

  await press('Remove')
  expect(text('dialog:last-of-type')).toContain('Remove 2 saves?')
  await act(async () =>
    [...document.querySelectorAll<HTMLButtonElement>('dialog button.primary')].at(-1)!.click(),
  )
  await wait(300)
  expect(rows()).toHaveLength(1)
})

test('saves wait for Atrium to record the last run, and then show the new ones', async () => {
  let busy = 2
  let ended!: (event: Event | null) => void
  game('Save1.ess', 'Lydia', 31, [])
  await mount({
    desk: {
      ...desk,
      saves: async (...from) => {
        if (busy-- > 0) throw { code: 'LIBRARY_BUSY', message: 'Try again shortly.' }
        return desk.saves(...from)
      },
      runs: async (cb) => {
        ended = cb
        return () => {}
      },
    },
  })
  await wait(300)
  await open('Saves')
  expect(text('.at-saves')).toContain('Reading the saves')
  expect(document.querySelector('.at-saves [role=alert]')).toBeNull()
  // It tries again every second.
  await wait(1200)
  await wait(1200)
  expect(rows()).toHaveLength(1)
  game('Auto1.ess', 'Serana', 12, [])
  await act(async () => ended(null))
  await wait(200)
  expect(rows()).toHaveLength(1)
  await act(async () => ended({ id: 1, kind: 'game', details: {} } as Event))
  await wait(300)
  expect(rows()).toHaveLength(2)
})

test('INI settings are changed, added and removed together', async () => {
  writeFileSync(
    join(folder('ini'), 'Skyrim.ini'),
    '[General]\r\nsLanguage=ENGLISH\r\nuExterior=36\r\n',
  )
  await mount()
  await wait(300)
  await open('INI files')
  expect(text('.at-ini h3')).toBe('General')
  await type(field('sLanguage'), 'GERMAN')
  await press('Remove uExterior')
  expect(text('.at-ini form')).toContain('Will be removed')
  await press('Undo uExterior')
  // Back to what it was is no change.
  expect(button('Save 1 change')).toBeDefined()
  await press('Remove uExterior')

  // Another new Skyrim.ini would hide the shared one, but this file is only extra.
  await press('SkyrimPrefs.ini')
  expect(text('.at-ini form')).toContain('no SkyrimPrefs.ini of its own')
  expect(button('Add setting')!.disabled).toBe(true)
  await press('SkyrimCustom.ini')
  await press('Add setting')
  await type(labelled('Section'), 'Display')
  await type(labelled('Name'), 'fDefaultWorldFOV')
  await type(labelled('Value'), '90')
  await press('Add')
  expect(field('fDefaultWorldFOV').value).toBe('90')
  await press('Save 3 changes')
  await wait(200)
  expect(document.querySelector('dialog')).toBeNull()
  const read = (name: string) => readFileSync(join(folder('ini'), name), 'latin1')
  expect(read('Skyrim.ini')).toBe('[General]\r\nsLanguage=GERMAN\r\n')
  expect(read('SkyrimCustom.ini')).toContain('fDefaultWorldFOV=90')
})

test('INI settings say when Resolution decides the size', async () => {
  const size = '[Display]\r\niSize H=720\r\niSize W=1280\r\n'
  writeFileSync(join(folder('ini'), 'SkyrimPrefs.ini'), size)
  const status = async () => ({ ...(await deployment.status()), game: true })
  const shown = async (way: string) => {
    localStorage.setItem('atrium.resolution', JSON.stringify({ way }))
    await mount({ deployment: { ...deployment, status } })
    await wait(300)
    await open('INI files')
    expect(text('.at-ini')).not.toContain('Resolution')
    await press('SkyrimPrefs.ini')
    expect(field('iSize W').value).toBe('1280')
    return text('.at-ini > .warning')
  }
  expect(await shown('leave')).toBe('')
  expect(await shown('monitor')).toContain('Resolution in Settings sets the size')
})

test('a profile without saves or INI files offers to import them', async () => {
  const incoming = join(app.dir, 'incoming')
  mkdirSync(incoming)
  writeFileSync(join(incoming, 'Skyrim.ini'), '[Papyrus]\r\nbEnableLogging=0\r\n')
  await mount()
  await wait(300)
  await open('Saves')
  expect(query('.at-saves .none').textContent).toContain('This profile has no saves.')
  await press('Done')
  await open('INI files')
  await press('Import')
  await wait(300)
  expect(field('bEnableLogging').value).toBe('0')
})

test('the Papyrus log is turned on in the INI file of the profile', async () => {
  const logs: LogsApi = {
    files: async () => ({ entries: [], cursor: {} as never }),
    page: async () => ({ entries: [], next: null }) as never,
    added: async () => () => {},
  }
  await mount({ logs })
  await visit('logs')
  await wait(100)
  await press('Papyrus')
  await wait(100)
  expect(button('Turn on')!.disabled).toBe(true)
  const ini = join(folder('ini'), 'Skyrim.ini')
  writeFileSync(ini, '[Papyrus]\r\nbEnableLogging=0\r\n')
  await press('SKSE')
  await press('Papyrus')
  await wait(100)
  await press('Turn on')
  await wait(100)
  expect(readFileSync(ini, 'latin1')).toBe('[Papyrus]\r\nbEnableLogging=1\r\n')
  expect(text('.at-nolines')).toContain('It is on in this profile')
})
