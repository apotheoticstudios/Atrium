import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { beforeEach, expect, test } from 'vitest'
import { placesOf } from '../features/MakeMod'
import type { Event } from '../history'
import type { Desk } from '../requests'
import {
  app,
  bridge,
  button,
  deployment,
  desk,
  field,
  launcher,
  library,
  load,
  mount,
  openRun,
  press,
  query,
  runs,
  text,
  twoMods,
  type,
  visit,
  wait,
} from './app'

const CRASH = `Skyrim SSE v1.6.1170
CrashLoggerSSE v1-15-0-0 Dec 24 2024 00:53:02

Unhandled exception "EXCEPTION_ACCESS_VIOLATION" at 0x7FFB25F41B2C oakroots.dll+0001B2C\tmov rax, [rcx]

PROBABLE CALL STACK:
\t[0] 0x7FFB25F41B2C      oakroots.dll+0001B2C
`
const documents = 'Documents/My Games/Skyrim Special Edition/'
type Fake = {
  game?: boolean
  files?: Record<string, string>
  code?: number | null
  program?: string
}
/** Something ran for an hour, wrote these files and ended with this code. */
async function ran(subject: string, { game = false, files = {}, code = 0, ...more }: Fake) {
  const { id, revision } = (await load()).profiles[0]
  const { program = game ? 'library.demo/SkyrimSE.exe' : 'forge/Forge.exe' } = more
  const run = { game, subject, program, files: Object.entries(files), code }
  return bridge({ run, target: { id, revision } }) as Event
}
/** The bridge with news about runs. */
function live() {
  let tell: Parameters<Desk['runs']>[0] = () => {}
  const released: number[] = []
  const own: Desk = {
    ...desk,
    runs: async (cb) => {
      tell = cb
      return () => {}
    },
    release: async (id) => void released.push(id),
  }
  const news = async (event: Event | null) => {
    await act(async () => tell(event))
    await wait(100)
  }
  return { desk: own, news, released }
}
beforeEach(async () => {
  await launcher(null, { type: 'demo' })
})

test('a crash says what may have caused it, and what changed since the last good run', async () => {
  const mod = { name: 'Roots', version: '1', author: '', category: '' }
  const files = [['SKSE/Plugins/OakRoots.dll', [1]]]
  const { variantId } = bridge({ fixture: 1, details: mod, files }) as { variantId: string }
  const ini = documents + 'Skyrim.ini'
  await ran('Skyrim', { game: true, files: { [ini]: '[Display]\niSize H=1080\n' } })
  const row = { variantId, enabled: true }
  bridge({ type: 'save', target: { id: 'default', revision: 1 }, rows: [row] })

  const { news, ...props } = live()
  await mount({ desk: props.desk })
  const crash = await ran('Skyrim', {
    game: true,
    code: 0xc0000005,
    files: {
      [ini]: '[Display]\niSize H=1440\n',
      [documents + 'SKSE/crash-2026-12-28.log']: CRASH,
      [documents + 'SKSE/oak.log']: '[error] Oak has no roots\n',
    },
  })
  await news(crash)
  expect(text('.at-note')).toContain('Skyrim: Crashed')
  expect(text('.at-note')).toContain('Skyrim crashed inside oakroots.dll.')

  await press('Show report')
  await wait(200)
  expect(document.querySelector('.at-note')).toBeNull()
  expect(text('[role=tab][aria-selected=true]')).toBe('Report')
  const report = text('.at-event .report')
  expect(report).toContain('LikelySkyrim crashed inside oakroots.dll.Roots 1, new since')
  expect(report).toContain('Mods added 1Roots 1')
  expect(report).toContain('oak.logOak has no roots')
  await press('Show crash log')
  await wait(50)
  expect(text('.at-event pre')).toBe(CRASH)
  await press('Back')

  // A settings file shows what the run changed in it.
  await press('Files3')
  await wait(50)
  const [file] = [...document.querySelectorAll<HTMLElement>('.at-event button.link')].filter((el) =>
    el.textContent!.endsWith('Skyrim.ini'),
  )
  await act(async () => file.click())
  await wait(50)
  expect(text('[aria-label="Changed settings"]')).toBe('iSize H1080 → 1440')

  // The person knows better how it went.
  await press('Overview')
  expect(field('Result').textContent).toContain('Crashed')
  await type(field('Result'), 'good')
  await wait(50)
  await press('Done')
  await wait(50)
  await press('Runs')
  expect(runs()[0]).toBe('Ran Skyrim')
})

test('a program that runs shows it, and Atrium can stop waiting for it', async () => {
  writeFileSync(join(app.dir, 'Forge.exe'), '')
  writeFileSync(join(app.dir, 'tool'), join(app.dir, 'Forge.exe'))
  await launcher(null, { type: 'addTool' })
  const { news, released, ...props } = live()
  await ran('Skyrim', { game: true, code: null })
  await ran('Forge', { code: null })
  await mount({ desk: props.desk })
  expect(query<HTMLButtonElement>('.at-launch').disabled).toBe(true)
  expect(text('.at-launch')).toBe('Running')
  await visit('tools')
  expect(text('.at-toollist [data-id]:last-of-type .status')).toBe('Running')
  await press('Stop waiting')
  expect(released).toHaveLength(1)
  await openRun('Running Forge')
  expect(button('Make a mod')).toBeUndefined()
  await press('Done')
  // It ends well, so nobody needs to hear about it.
  await news(null)
  expect(document.querySelector('.at-note')).toBeNull()
})

test('what a tool wrote becomes a mod', async () => {
  await ran('Forge', {
    files: {
      'forge/Out/textures/a.dds': 'a',
      'forge/Out/Oak.esp': 'b',
      'forge/forge.txt': 'c',
      'library.demo/Data/scripts/oak.pex': 'd',
    },
  })
  await mount()
  await openRun('Ran Forge')
  await press('Files4')
  await wait(50)
  await press('Make a mod')
  await wait(50)
  const choices = [...field('From').querySelectorAll('option')].map((el) => el.textContent)
  expect(choices).toEqual(['Tool/Out, 2 files', 'Folder of Skyrim, 1 file'])
  await type(field('Name'), 'Forged')
  await press('Make')
  await wait(200)
  expect(document.querySelector('dialog')).toBeNull()
  expect(text('.at-note')).toContain('Added Forged')
  const { variants, profiles } = await load()
  const made = variants.find(({ name }) => name === 'Forged')!
  const files = bridge({ inspect: made.id }) as { path: string }[]
  expect(files.map(({ path }) => path)).toEqual(['Oak.esp', 'textures/a.dds'])
  expect(profiles[0].rows).toEqual([{ variantId: made.id, enabled: true }])
})

test('the output of a tool keeps its mod up to date by itself', async () => {
  const program = 'Pandora Behaviour Engine+.exe'
  writeFileSync(join(app.dir, program), '')
  writeFileSync(join(app.dir, 'tool'), join(app.dir, program))
  await launcher(null, { type: 'addTool' })
  // Another mod with one of these files, which would win if it was up to the order.
  const about = { name: 'Moves', version: '1', author: '', category: '' }
  const moves = bridge({ fixture: 1, details: about, files: [['meshes/a.hkx', [1]]] })
  const { variantId } = moves as { variantId: string }
  const { news, ...props } = live()
  await mount({ desk: props.desk })
  const output = (text: string) => ({
    'library.library/profiles/default/output/pandora_output/meshes/a.hkx': text,
    'library.library/profiles/default/output/pandora_output/meshes/b.hkx': 'b',
  })
  const pandora = async (files: Record<string, string>, code: number | null = 0) =>
    news(await ran('Pandora', { files, code, program }))
  const names = async () => {
    const { profiles, variants } = await load()
    const name = (id: string) => variants.find((v) => v.id === id)!.name
    return profiles[0].rows.map((row) => name(row.variantId))
  }

  await pandora(output('one'))
  expect(text('.at-note')).toContain('Added Pandora Output')
  expect(text('.at-note')).toContain('Deploy Default to use it.')
  expect(await names()).toEqual(['Pandora Output'])
  const [target] = (await load()).profiles
  const rows = [...target.rows, { variantId, enabled: true }]
  bridge({ type: 'save', target: { id: 'default', revision: target.revision }, rows })
  await mount({ desk: props.desk })
  await pandora(output('two'))
  expect(text('.at-note')).toContain('Updated Pandora Output')
  expect(await names()).toEqual(['Pandora Output', 'Moves'])

  // It wins without a question, and nobody has to clear that.
  await visit('conflicts')
  expect(text('.at-pairs .at-mod')).toContain('Resolved')
  expect(query('.at-pairs .at-side[aria-pressed=true]').textContent).toBe('Pandora Output')
  expect(document.querySelector('.at-pairs .clear')).toBeNull()
  expect(query('.at-court [aria-current]').className).not.toContain('alert')
  await act(async () => query('.at-pairs .at-side[aria-pressed=false]').click())
  expect(query('.at-pairs .at-side[aria-pressed=true]').textContent).toBe('Moves')
  expect(document.querySelector('.at-pairs .clear')).not.toBeNull()
  expect(button('Undo')!.disabled).toBe(false)
  await wait(400)

  const { revision } = (await load()).profiles[0]
  await pandora(output('two'))
  expect(text('.at-note')).toContain('Pandora Output is up to date')
  await wait(50)
  await pandora({})
  expect(text('.at-note')).toContain('Pandora wrote nothing')
  await pandora(output('three'), 1)
  expect(text('.at-note')).toContain('Pandora: Ended with an error')
  expect(text('.at-note')).toContain('Its output stays as it was.')
  expect((await load()).profiles[0].revision).toBe(revision)

  // There is no way back to a profile with a version that is gone.
  await pandora(output('four'))
  await wait(50)
  expect(button('Undo')!.disabled).toBe(true)
  // The first one is gone too, so an older state has the newest, and a message says that.
  expect((await load()).variants.map(({ name }) => name).sort()).toEqual([
    'Moves',
    'Pandora Output',
  ])
  await visit('plugins')
  await press('Restore')
  await act(async () => [...document.querySelectorAll<HTMLElement>('.at-moment')].at(-2)!.click())
  await wait(50)
  await press('Restore')
  await wait(50)
  expect(text('.at-note')).toContain('Restored with newer output')
  expect(text('.at-note')).toContain('so Pandora Output is newer than the rest.')
  expect(await names()).toEqual(['Pandora Output'])
})

test('the last run of a tool opens from its row, and its files become a mod there', async () => {
  writeFileSync(join(app.dir, 'Forge.exe'), '')
  writeFileSync(join(app.dir, 'tool'), join(app.dir, 'Forge.exe'))
  const { tools } = (await launcher(null, { type: 'addTool' }))!
  await ran('Forge', { files: { 'library.demo/Data/scripts/oak.pex': 'd' } })
  localStorage.setItem('atrium.runs', JSON.stringify({ default: { [tools[0].id]: Date.now() } }))
  await mount()
  await visit('tools')
  await act(async () => query('.at-toollist .last button').click())
  await wait(50)
  expect(text('dialog')).toContain('Ran Forge')
  await press('Files1')
  await wait(50)
  await press('Make a mod')
  await wait(50)
  await press('Make')
  await wait(200)
  expect(document.querySelector('dialog')).toBeNull()
  expect((await load()).variants.map(({ name }) => name)).toEqual(['Forge output'])
})

const CHANGED = {
  path: 'Data/Oak.esp',
  code: 'CHANGED',
  message: 'It changed.',
  expected: 'a',
  actual: 'b',
  action: 'reclaim' as const,
}
/** As if this file was in the way until a mod with this name has it. */
const until =
  (name: () => string): typeof deployment.preview =>
  async (target) => {
    const known = (await load()).variants.some((variant) => variant.name === name())
    return { ...(await deployment.preview(target)), blockers: known ? [] : [CHANGED] }
  }
test('what a tool changed in deployed files stays with one press', async () => {
  const run = (text: string) =>
    ran('SSEEdit', {
      files: { 'library.demo/Data/Oak.esp': text, 'library.demo/Data/Backups/Oak.esp': 'old' },
    })
  await run('cleaned')
  await deployment.choose()
  await twoMods()
  let name = 'SSEEdit output'
  await mount({ deployment: { ...deployment, preview: until(() => name) } })
  await press('Deploy')
  await wait(50)
  expect(text('.at-note')).toContain('A mod file was changed')
  expect(text('.at-note')).toContain(
    'Oak.esp is different from when you last deployed. Which one do you want in the game?',
  )
  expect(button('Use the original file')).toBeDefined()
  await press('Keep the changed file')
  await wait(200)
  expect(text('.at-note')).toContain('Added SSEEdit output')
  expect(text('.at-deploy')).toBe('Deployed')
  const first = (await load()).variants.find(({ name }) => name === 'SSEEdit output')!
  expect((await library.files(first.id)).map(({ path }) => path)).toEqual(['Oak.esp'])

  // The next one does not take its place.
  await run('cleaned again')
  name = 'SSEEdit output 2'
  await mount({ deployment: { ...deployment, preview: until(() => name) } })
  await press('Oak')
  await press('Deploy')
  await wait(50)
  await press('Keep the changed file')
  await wait(200)
  const { variants, profiles } = await load()
  const names = variants.map(({ name }) => name).sort()
  expect(names).toEqual(['Oak', 'SSEEdit output', 'SSEEdit output 2', 'Snow'])
  expect(profiles[0].rows.length).toBe(4)
})

test('a file that something else changed while Atrium is open stays with one press', async () => {
  // Atrium has seen the folder before.
  await desk.ask('lookOutside')
  await deployment.choose()
  await twoMods()
  const preview = until(() => 'Changed files')
  await mount({ deployment: { ...deployment, preview } })
  mkdirSync(join(app.dir, 'library.demo/Data'), { recursive: true })
  writeFileSync(join(app.dir, 'library.demo', CHANGED.path), 'cleaned')
  await press('Deploy')
  await wait(100)
  await press('Keep the changed file')
  await wait(200)
  expect(text('.at-note')).toContain('Added Changed files')
  expect(text('.at-deploy')).toBe('Deployed')
})

test('the card of a profile counts the saves of a run as soon as it ended', async () => {
  const { news, ...props } = live()
  await mount({ desk: props.desk })
  await visit('profiles')
  const saves = () =>
    [...document.querySelectorAll('button')].find((b) => b.ariaLabel?.startsWith('Saves:'))
      ?.textContent
  expect(saves()).toContain('None')
  const save = 'library.library/profiles/default/saves/Save1.ess'
  await news(await ran('Skyrim', { game: true, files: { [save]: 'made up' } }))
  expect(saves()).toContain('1 file, 7 B')
})

test('a run whose end nobody saw says so', async () => {
  await ran('Skyrim', { game: true })
  const unseen = { verdict: 'unclear', code: null, meaning: null }
  const ask = (async (type: 'events', more: Record<string, unknown>) => {
    const events = await desk.ask(type, more as never)
    if (type !== 'events') return events
    return events.map((e) => ({ ...e, details: { ...e.details, ...unseen } }))
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await openRun('Ran Skyrim')
  expect(field('Result').textContent).toContain('Unclear')
  expect(text('.at-event .at-form')).toContain('EndAtrium did not see how it ended.')
})

test('a run that cannot be read says so', async () => {
  await ran('Skyrim', { game: true, code: 0xc0000005 })
  const ask = (async (type: 'events', more: object) => {
    if (String(type) === 'runReport') throw { code: 'DATABASE', message: 'It is gone.' }
    return desk.ask(type, more as Record<string, unknown>)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await openRun('Ran Skyrim, Crashed')
  expect(text('.at-event [role=alert]')).toBe('It is gone.')
  expect(button('Make a mod')).toBeUndefined()
})

test('the folder that stands for Data is found', () => {
  const places = (...paths: string[]) => placesOf(paths).map(({ from }) => from)
  expect(places('Tool/DynDOLOD_Output/Textures/a.dds')).toEqual(['Tool/DynDOLOD_Output'])
  expect(places('Output/meshes/a.nif', 'output/x.esp')).toEqual(['Output'])
  expect(places('Output/Data/meshes/a.nif')).toEqual(['Output'])
  expect(places('Output/dyndolod_output/DynDOLOD.esp')).toEqual(['Output/dyndolod_output'])
  expect(places('Data/meshes/a.nif', 'd3d11.dll')).toEqual([null])
  expect(places('Tool/Logs/a.txt', 'Documents/Skyrim.ini', 'AppData/plugins.txt')).toEqual([])
})
