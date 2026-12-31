import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { act } from 'react'
import { expect, test, vi } from 'vitest'
import { moment } from '../features/words'
import type { LauncherApi } from '../launcher'
import type { Backup, Desk } from '../requests'
import type { Dispatch, Progress } from '../types'
import {
  add,
  app,
  button,
  deployment,
  desk,
  dispatch,
  launcher,
  load,
  mount,
  press,
  query,
  text,
  twoMods,
  visit,
  wait,
} from './app'

const fail = (code: string, message: string) => () => Promise.reject({ code, message })
const other = fail('OTHER_DRIVE', 'The library and this folder are on different drives.')

test('Settings shows where the library is and moves it', async () => {
  await twoMods()
  mkdirSync(join(app.dir, 'picked'))
  await mount()
  await visit('settings', 'Library')
  const old = join(app.dir, 'library.library')
  expect(text('.at-set')).toContain(old)
  await press('Move the library')
  expect(text('dialog')).toContain('then Atrium restarts')
  await press('Choose folder')
  expect(text('dialog')).toContain('Atrium restarts now.')
  expect(button('Cancel')!.disabled).toBe(true)
  expect(existsSync(old)).toBe(false)
  expect(existsSync(join(app.dir, 'picked', 'Atrium library', 'blobs'))).toBe(true)
  expect((await load()).variants.length).toBe(2)
})

test('a move says how far it is, can stop, and says why it did not work', async () => {
  let report = (_: Progress) => {}
  let end = (_?: unknown) => {}
  let stopped = 0
  await mount({
    desk: {
      ...desk,
      ask: (type, more) =>
        type === 'moveLibrary'
          ? new Promise((resolve, reject) => {
              end = (err) => (err ? reject(err) : resolve(null as never))
            })
          : desk.ask(type, more),
      progress: async (cb) => {
        report = cb
        return () => {}
      },
      cancel: async () => void stopped++,
    },
  })
  await visit('settings', 'Library')
  await press('Move the library')
  await press('Choose folder')
  await act(async () =>
    report({ stage: 'Moving the library', done: 1, total: 4, cancellable: true }),
  )
  expect(text('dialog [role=status]')).toBe('Moving the library')
  expect(document.querySelector<HTMLElement>('dialog .at-track i')!.style.width).toBe('25%')
  // How long it still takes is only known after some time, and again for each stage.
  const now = vi.spyOn(Date, 'now').mockReturnValue(Date.now() + 60_000)
  const step = (stage: string, done: number) =>
    act(async () => report({ stage, done, total: 4, cancellable: true }))
  await step('Moving the library', 2)
  expect(text('dialog .left')).toBe('2 min left')
  await step('Removing the old files', 1)
  expect(document.querySelector('dialog .left')).toBeNull()
  now.mockRestore()
  // The window stays open meanwhile.
  expect(app.guard!(() => {})).toBe(true)
  await press('Cancel')
  expect(stopped).toBe(1)
  await act(async () => end({ code: 'CANCELLED', message: 'Stopped.' }))
  expect(document.querySelector('dialog [role=alert]')).toBeNull()
  expect(app.guard!(() => {})).toBe(false)
  // The user closed the dialog of the system.
  await press('Choose folder')
  await act(async () => end())
  await wait()
  expect(text('dialog h2')).toBe('Move library?')
  await press('Choose folder')
  await act(async () => end({ code: 'NO_SPACE', message: 'This drive is full.' }))
  expect(text('dialog [role=alert]')).toBe('This drive is full.')
  await press('Cancel')
  expect(document.querySelector('dialog')).toBeNull()
})

test('another drive leads to moving the library, in Settings and after Deploy', async () => {
  await twoMods()
  const mac: LauncherApi = async (target, action) => {
    if (action.type === 'bindDemo') return other()
    const state = await launcher(target, action)
    return state && { ...state, platform: 'macOS' }
  }
  await mount({ launcher: mac, deployment: { ...deployment, choose: other } })
  await visit('settings')
  expect(text('.at-set')).toContain('on the drive of the library')
  for (const way of ['Use demo', 'Change the deploy folder']) {
    await press(way)
    expect(text('.at-set')).toContain('different drives')
    await press('Move library')
    expect(text('dialog h2')).toBe('Move library?')
    await press('Cancel')
    await mount({ launcher: mac, deployment: { ...deployment, choose: other } })
    await visit('settings')
  }
  await deployment.choose()
  await mount({ deployment: { ...deployment, preview: other } })
  await press('Deploy')
  expect(text('.at-note')).toContain('different drives')
  expect(button('Try again')).toBeDefined()
  await press('Move library')
  expect(text('dialog h2')).toBe('Move library?')
})

/** A library that opens once `ready` is called. */
function closed(code: string, message = 'It does not open.') {
  let open = false
  const own: Dispatch = async (action) =>
    open ? dispatch(action) : Promise.reject({ code, message })
  return { own, ready: () => (open = true) }
}

test('a missing library is found again', async () => {
  await add('Oak', 1)
  const { own, ready } = closed('LIBRARY_MISSING', 'The folder of the library is gone.')
  const answers = [
    async () => false,
    fail('NOT_A_LIBRARY', 'This folder is no Atrium library.'),
    async () => ready(),
  ]
  const find = () => answers.shift()!()
  await mount({ dispatch: own, desk: { ...desk, find } as Desk })
  expect(text('.at-off')).toContain('The folder of the library is gone.')
  await press('Find library')
  expect(document.querySelector('.at-off .at-fail2')).toBeNull()
  await press('Find library')
  expect(text('.at-off .at-fail2')).toBe('This folder is no Atrium library.')
  await press('Find library')
  expect(text('main')).toContain('Oak')
})

test('a damaged catalogue offers its backups, and a busy one only waits', async () => {
  const copies: Backup[] = [
    { name: 'b.sqlite3', time: Date.parse('2026-12-03T14:05'), bytes: 4096, update: false },
    { name: 'a-v8.sqlite3', time: Date.parse('2026-12-01T09:00'), bytes: 2048, update: true },
  ]
  const asked: string[] = []
  let gone = true
  const own: Desk = {
    ...desk,
    backups: async () => copies,
    restore: async (name) => {
      asked.push(name)
      if (gone) return fail('NO_BACKUP', 'This copy is gone.')()
    },
  }
  await mount({ dispatch: closed('DATABASE_LOCKED').own, desk: own })
  expect(document.querySelector('.at-copies')).toBeNull()

  const { own: broken, ready } = closed('DAMAGED_DATABASE')
  await mount({ dispatch: broken, desk: own })
  expect([...document.querySelectorAll('.at-copies li')].map((li) => li.textContent)).toEqual([
    '3 Dec, 14:054 KBRestore',
    '1 Dec, 09:002 KB, from before an updateRestore',
  ])
  await press('Restore 1 Dec, 09:00')
  expect(text('dialog')).toContain('as they were on 1 Dec, 09:00')
  expect(asked).toEqual([])
  await press('Restore')
  expect(text('dialog [role=alert]')).toBe('This copy is gone.')
  gone = false
  await press('Restore')
  expect(asked).toEqual(['a-v8.sqlite3', 'a-v8.sqlite3'])
  // Atrium restarts now. Nothing else can be pressed until then.
  expect(button('Restore')!.disabled).toBe(true)
  await mount({ dispatch: broken, desk: own })
  ready()
  await press('Try again')
  expect(document.querySelector('.at-off')).toBeNull()
})

test('Settings makes backups and restores one', async () => {
  let asked: unknown
  const ask = (async (type: 'backups', more?: Record<string, unknown>) => {
    if (String(type) !== 'restoreBackup') return desk.ask(type, more)
    asked = more
    return null
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await visit('settings', 'Library')
  await wait(100)
  const row = () =>
    [...document.querySelectorAll('.at-set .row')].find((row) =>
      row.textContent!.startsWith('Backups'),
    )!.textContent
  expect(row()).toContain('There are none yet')
  expect(button('Restore a backup')!.disabled).toBe(true)
  await press('Back up')
  await wait(300)
  expect(row()).toContain('Mods, profiles and choices of ')
  await press('Restore a backup')
  const [{ name, time }] = await desk.ask('backups')
  await press('Restore ' + moment(time))
  expect(text('dialog:last-of-type')).toContain('What changed after that is lost.')
  expect(text('dialog:last-of-type')).toContain('The game folder stays as it is')
  await press('Restore')
  await wait(100)
  expect(asked).toEqual({ name })
})

test('a purge still works if the backup does not have the deployed profile', async () => {
  await twoMods()
  const file = join(app.dir, 'test-data', 'pine.txt')
  writeFileSync(file, 'BASE')
  await desk.ask('makeBackup')
  const source = { id: 'default', revision: 2 }
  const { selectedId } = await dispatch({ type: 'create', name: 'Later', source })
  await deployment.choose()
  const { id } = await deployment.preview({ id: selectedId!, revision: 1 })
  await deployment.apply(id)
  const [{ name }] = await desk.ask('backups')
  await desk.ask('restoreBackup', { name })
  // The bridge starts again with every command.
  await mount()
  expect((await load()).profiles.map((profile) => profile.name)).toEqual(['Default'])
  expect(readFileSync(file, 'utf8')).toBe('2')
  await visit('settings')
  await press('Change the deploy folder')
  expect(text('.at-set')).toContain('Mods are still in this folder.')
  await press('Purge mods')
  expect(readFileSync(file, 'utf8')).toBe('BASE')
  expect(button('Purge mods')!.disabled).toBe(true)
})

test('mods and profiles of Mod Organizer 2 come into the library', async () => {
  const put = (path: string, text: string) => {
    const file = join(app.dir, 'picked', path)
    mkdirSync(dirname(file), { recursive: true })
    writeFileSync(file, text)
  }
  put('ModOrganizer.ini', '[General]\ngameName=@ByteArray(Skyrim Special Edition)\n')
  put('mods/Oak/textures/a.dds', 'oak')
  put('mods/Ash/textures/a.dds', 'ash')
  put('mods/Empty/meta.ini', '')
  put('profiles/Main/modlist.txt', '# Made up\n+Oak\n+Ash\n-Empty\n')
  put('profiles/Other/modlist.txt', '-Ash\n')
  let closes = true
  const ask = (async (type: 'backups', more?: Record<string, unknown>) => {
    if (String(type) === 'bringOver') closes = !app.guard!(() => {})
    return desk.ask(type, more)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await visit('settings', 'Library')
  await press('Import from another manager')
  await press('Choose folder')
  await wait(200)
  expect(text('dialog')).toContain('Atrium copies 3 mods')
  await press('Other')
  await press('Import')
  await wait(700)
  expect(text('dialog')).toContain('Imported 2 mods. Some things were left out.')
  // The window stays open while mods are copied.
  expect([closes, app.guard!(() => {})]).toEqual([false, false])
  expect(text('dialog li')).toContain('Empty: has no files, and was left out.')
  await press('Done')
  const { profiles, variants, selectedId } = await load()
  expect(variants.map(({ name }) => name).sort()).toEqual(['Ash', 'Oak'])
  expect(profiles.map(({ name }) => name)).toEqual(['Default', 'Main'])
  expect(profiles[1].id).toBe(selectedId)
  expect(text('.at-court')).toContain('Main')
})

test('the detailed log stays on while Atrium is open', async () => {
  const asked: unknown[] = []
  const ask = (async (type: 'backups', more?: Record<string, unknown>) => {
    if (String(type) === 'detailedLog') asked.push(more)
    return desk.ask(type, more)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await visit('settings', 'App')
  const on = () => query('[aria-label="Detailed log"] [aria-checked=true]').textContent
  expect(on()).toBe('Off')
  await act(async () => query('[aria-label="Detailed log"] [value=on]').click())
  await wait(50)
  await visit('mods')
  await visit('settings', 'App')
  expect(on()).toBe('On')
  expect(asked).toEqual([{ on: true }])
})
