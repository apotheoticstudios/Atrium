import { existsSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { beforeEach, expect, test } from 'vitest'
import type { Event } from '../history'
import type { LaunchAction, LauncherApi } from '../launcher'
import type { Desk } from '../requests'
import {
  app,
  bridge,
  button,
  deployment,
  desk,
  dispatch,
  launcher,
  load,
  mount,
  press,
  profile,
  query,
  text,
  twoMods,
  visit,
  wait,
} from './app'

const ran: string[] = []
/** Every program can run here, and none ever does. */
const pretend: LauncherApi = async (target, action) => {
  const runs = action.type === 'runTool'
  if (runs) ran.push(action.id)
  const next = await launcher(target, runs ? { type: 'status' } : action)
  const ready = (status: string) => (status === 'unsupported' ? 'ready' : status) as 'ready'
  return next && { ...next, tools: next.tools.map((t) => ({ ...t, status: ready(t.status) })) }
}
const asks: string[] = []
const spy: Desk = {
  ...desk,
  ask: async (type, more) => {
    if (type === 'runtimePage') asks.push(JSON.stringify(more))
    return desk.ask(type, more)
  },
}
const start = async () => {
  await mount({ launcher: pretend, desk: spy })
  await wait(300)
}
let packs = 10
async function put(name: string, version: string, files: [string, number[]][]) {
  const details = { name, version, category: '', author: '' }
  const answer = bridge({ fixture: ++packs, details, files }) as { variantId: string }
  return answer.variantId
}
const xedit = (version: string) =>
  put('SSEEdit', version, [
    ['SSEEdit/SSEEdit64.exe', [packs]],
    ['SSEEdit/Edit Scripts/a.pas', [1]],
  ])
const lods = (version: string) =>
  put('DynDOLOD', version, [
    ['DynDOLOD/DynDOLODx64.exe', [packs]],
    ['DynDOLOD/TexGenx64.exe', [packs]],
  ])
const title = () => text('.at-note b')
const status = (name: string) =>
  [...document.querySelectorAll('.at-toollist .at-mod')]
    .find((row) => row.querySelector('.name')?.textContent === name)
    ?.querySelector('.status')?.textContent
const settle = () => wait(400)

beforeEach(async () => {
  ran.length = asks.length = 0
  await twoMods()
})

test('SSEEdit asks once, gets its own folder, and its folder can go with it', async () => {
  const id = await xedit('4.1.4')
  await start()
  const folder = join(app.dir, 'Atrium Tools', 'SSEEdit')
  expect(title()).toBe('Set up SSEEdit?')
  expect(text('.at-note p')).toBe(
    `It is a program and not a mod, so it goes into its own folder: ${folder}.`,
  )
  await press('Not now')
  await start()
  expect(document.querySelector('.at-note')).toBeNull()

  // The library says what it is, and gives it to no profile.
  await visit('library')
  await act(async () =>
    query(`[data-id="${(await load()).variants.find((v) => v.id === id)!.modId}"]`).click(),
  )
  expect(text('.at-libinfo')).toContain('You find it in Tools')
  expect(document.querySelector('.at-libinfo [role=switch]')).toBeNull()

  await visit('tools')
  await press('Add tool')
  await press('SSEEdit')
  await settle()
  expect(title()).toBe('Set up SSEEdit')
  expect(existsSync(join(folder, '4.1.4', 'SSEEdit64.exe'))).toBe(true)
  expect(status('SSEEdit')).toBe('Ready')
  expect((await profile()).rows).toHaveLength(2)

  await xedit('4.1.5')
  await start()
  expect(title()).toBe('Update SSEEdit?')
  expect(text('.at-note p')).toContain('The one of version 4.1.4 stays.')
  await press('Update')
  await settle()
  expect(title()).toBe('Updated SSEEdit to 4.1.5')
  // The older one is nothing new.
  await start()
  expect(document.querySelector('.at-note')).toBeNull()

  writeFileSync(join(folder, '4.1.5', 'mine.txt'), 'mine')
  await visit('tools')
  await press('Edit SSEEdit')
  await press('Remove')
  await settle()
  expect(title()).toBe('Delete the folders of SSEEdit too?')
  expect(text('.at-note p')).toContain('1 file in them is not from Atrium or changed: mine.txt.')
  await press('Keep folders')
  expect(existsSync(folder)).toBe(true)
  await press('Add tool')
  await press('SSEEdit')
  await settle()
  await press('Edit SSEEdit')
  await press('Remove')
  await settle()
  await press('Delete folders')
  await settle()
  expect(existsSync(folder)).toBe(false)
})

test('a tool that somebody added is left alone', async () => {
  const path = join(app.dir, 'SSEEdit.exe')
  writeFileSync(path, '')
  writeFileSync(join(app.dir, 'tool'), path)
  await start()
  await visit('tools')
  await press('Add tool')
  await wait(100)
  await xedit('4.1.5')
  await start()
  expect(document.querySelector('.at-note')).toBeNull()
  await visit('tools')
  await press('Edit SSEEdit')
  await press('Remove')
  await settle()
  expect(title()).toBe('Set up SSEEdit?')
})

test('DynDOLOD says what it lacks, and TexGen runs without its old output', async () => {
  writeFileSync(join(app.dir, 'no-dotnet'), '')
  await lods('3')
  await start()
  expect(title()).toBe('Set up DynDOLOD and TexGen?')
  await press('Set up')
  await settle()
  await press('Close')
  await visit('tools')
  expect(status('TexGen')).toBe('Needs .NET 10')
  await press('Run DynDOLOD')
  await settle()
  expect(title()).toBe('DynDOLOD needs .NET 10')
  await press('Open Microsoft’s page')
  expect(asks).toEqual(['{"dotnet":true}'])
  await press('Run anyway')
  expect(ran).toHaveLength(1)

  rmSync(join(app.dir, 'no-dotnet'))
  await start()
  await visit('tools')
  expect(status('TexGen')).toBe('Ready')
  expect(status('DynDOLOD')).toBe('Needs Resources SE')
  const mods = [
    await put('DynDOLOD Resources SE', '1', [['meshes/a.nif', [1]]]),
    await put('DLL', '1', [['SKSE/Plugins/DynDOLOD.dll', [1]]]),
  ]
  const { rows, revision } = await profile()
  await dispatch({
    type: 'save',
    target: { id: 'default', revision },
    rows: [...rows, ...mods.map((variantId) => ({ variantId, enabled: true }))],
  })
  await start()
  await visit('tools')
  expect(status('DynDOLOD')).toBe('Run TexGen first')

  // TexGen runs, and what it wrote becomes a mod that is not deployed yet.
  const own = async () => ({ id: 'default', revision: (await profile()).revision })
  const program = 'Atrium Tools/DynDOLOD/3/TexGenx64.exe'
  const files = [['Atrium Tools/Output/default/texgen_output/textures/a.dds', 'one']]
  const run = { game: false, subject: 'TexGen', program, files, code: 0 }
  const event = bridge({ run, target: await own() }) as Event
  await desk.ask('captureOutput', { event: event.id, target: await own() })
  await deployment.choose()
  await start()
  await visit('tools')
  expect(status('DynDOLOD')).toBe('Deploy first')
  await press('Run DynDOLOD')
  await settle()
  await press('Deploy and run')
  await wait(800)
  expect(ran).toHaveLength(2)
  expect(existsSync(join(app.dir, 'test-data/textures/a.dds'))).toBe(true)
  expect(status('DynDOLOD')).toBe('Ready')

  await press('Run TexGen')
  await settle()
  expect(title()).toBe('Turn off the old output of TexGen?')
  expect(ran).toHaveLength(2)
  await press('Turn off and run')
  await wait(1200)
  expect(ran).toHaveLength(3)
  expect(existsSync(join(app.dir, 'test-data/textures/a.dds'))).toBe(false)
  expect((await profile()).rows.at(-1)!.enabled).toBe(false)
  expect(status('DynDOLOD')).toBe('Run TexGen first')
})
