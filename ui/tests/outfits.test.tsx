import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Outfits } from '../outfits'
import type { Desk } from '../requests'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
  field,
  key,
  mount,
  press,
  profile,
  query,
  text,
  type,
  until,
  visit,
  wait,
} from './app'

const IRON = 'meshes/iron/robe_1.nif'
const SILK = 'meshes/silk/robe_1.nif'
const SETS = 'CalienteTools/BodySlide/SliderSets'
const BODYSLIDE = 'CalienteTools/BodySlide/BodySlide x64.exe'
app.own = true

const OPEN = 'Run Outfit builder'
/** Not the one of a message behind it. */
const close = () => act(async () => query('.at-builder .cancel').click())
const data = (file: string) => join(app.dir, 'test-data', file)
const read = (file: string) => readFileSync(data(file), 'utf8')
const bytes = (text: string) => [...Buffer.from(text)]
/** What Tools says about it. */
const row = () => text('.at-toollist [data-id]:has([aria-label="Edit Outfit builder"]) .status')
const status = () => text('.at-builder [role=status]')
const news = () => document.querySelector('[aria-label="Tools, new outfits to build"]')
/** Opens the window from Tools. */
async function builder() {
  await until(() => document.querySelector('nav [href="#tools"]'))
  await visit('tools')
  await until(() => button(OPEN))
  await press(OPEN)
}

function mod(fixture: number, name: string, files: Record<string, string>) {
  const details = { name, version: '1', category: '', author: '' }
  const list = Object.entries(files).map(([path, text]) => [path, bytes(text)])
  const { variantId } = bridge({ fixture, details, files: list }) as { variantId: string }
  return { variantId, enabled: true }
}
/** Puts the profile into the folder of the game. */
async function deployed() {
  bridge({ deployment: { type: 'choose' } })
  const { id, revision } = await profile()
  const plan = bridge({ deployment: { type: 'preview', target: { id, revision } } })
  bridge({ deployment: { type: 'apply', id: (plan as { id: string }).id } })
}
/** A deployed profile with two mods. The program is the stand-in beside the bridge. */
async function open(props: { desk?: Desk } = {}) {
  await dispatch({ type: 'load' })
  const rows = [
    mod(1, 'Iron', { [IRON]: 'iron' }),
    mod(2, 'Shapes', {
      [SILK]: 'silk',
      [SETS + '/iron.osp']: IRON,
      [SETS + '/silk.osp']: SILK,
      [BODYSLIDE]: 'made up',
    }),
  ]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  await deployed()
  await mount(props)
  await builder()
  await until(() => !status().startsWith('Looking'))
}
const choose = async (label: string, value: string) => {
  await type(field(label), value)
  await wait()
}

test('one press builds the outfits, makes them a mod and deploys it', async () => {
  await open()
  expect(status()).toBe('Choose first, then build.')
  expect(text('.at-outfits')).toContain('Body3BA')
  expect((button('Build outfits') as HTMLButtonElement).disabled).toBe(true)
  await choose('Preset for 3BA', 'Mine')
  await until(() => status() !== 'Choose first, then build.')
  expect(status()).toBe('2 of 2 outfits are new or changed.')
  expect(news()).not.toBeNull()
  await press('Build outfits')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('The outfits fit your body2 outfits built.')
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  await until(() => status() === '2 outfits are up to date.')
  expect(status()).toBe('2 outfits are up to date.')
  expect(button('Build outfits')).toBeUndefined()
  expect(news()).toBeNull()

  // The choice is still there, and another one builds again, in place of the last mod.
  await mount()
  await builder()
  await until(() => !status().startsWith('Looking'))
  expect(field('Preset for 3BA').value).toBe('Mine')
  await choose('Preset for 3BA', 'Other')
  await until(() => button('Build outfits'))
  await press('Build outfits')
  await until(() => document.querySelector('.at-note'))
  expect(read(IRON)).toBe('Other: iron')
  expect((await profile()).rows).toHaveLength(3)
})

test('changes of the profile are deployed first', async () => {
  await open()
  await choose('Preset for 3BA', 'Mine')
  await until(() => button('Build outfits') && !status().startsWith('Choose'))
  const own = await profile()
  const rows = own.rows.map((row, i) => ({ ...row, enabled: i > 0 }))
  await dispatch({ type: 'save', target: { id: own.id, revision: own.revision }, rows })
  await mount()
  await builder()
  await until(() => button('Build outfits'))
  expect(existsSync(data(IRON))).toBe(true)
  await press('Build outfits')
  await until(() => document.querySelector('.at-note'))
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([false, true, true])
})

test('a question before the build is asked in the window, and not behind it', async () => {
  await open()
  await choose('Preset for 3BA', 'Mine')
  await until(() => button('Build outfits') && !status().startsWith('Choose'))
  const own = await profile()
  const rows = own.rows.map((row, i) => ({ ...row, enabled: i > 0 }))
  await dispatch({ type: 'save', target: { id: own.id, revision: own.revision }, rows })
  writeFileSync(data(SILK), 'changed by hand')
  await mount()
  await builder()
  await until(() => button('Build outfits'))
  await press('Build outfits')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-builder .at-note')).toContain('A mod file was changed')
  expect(document.querySelectorAll('.at-note')).toHaveLength(1)
  await press('Use the original file')
  await until(() => text('.at-note').includes('The outfits fit your body'))
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  // Closed, the window leaves what Atrium says where it always is.
  await close()
  expect(text('.at-corner .at-note')).toContain('The outfits fit your body')
  await press(OPEN)
  expect(document.querySelector('.at-builder .at-note')).toBeNull()
})

test('Tools says what the builder is waiting for', async () => {
  await open()
  await close()
  expect(row()).toBe('New to build')
  await show(PLAN, false)
  await close()
  expect(row()).toBe('2 not built')
  // A page that a message leads to is not behind the window.
  await press(OPEN)
  await visit('mods')
  expect(document.querySelector('.at-builder')).toBeNull()
})

test('Deploy in the window shows the outfits after it', async () => {
  await dispatch({ type: 'load' })
  const rows = [mod(1, 'Shapes', { [SILK]: 'silk', [SETS + '/silk.osp']: SILK })]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  bridge({ deployment: { type: 'choose' } })
  await mount()
  await builder()
  expect(status()).toBe('Deploy Default to build its outfits here.')
  await press('Deploy')
  await until(() => status() === 'Choose first, then build.')
  expect(status()).toBe('Choose first, then build.')
  expect(read(SILK)).toBe('silk')
})

test('a mod that is deleted during a build leaves the game after it', async () => {
  let end = () => {}
  const ask = (async (type: string, body: unknown) => {
    const answer = await desk.ask(type as never, body as never)
    if (type === 'buildOutfits') await new Promise<void>((done) => (end = done))
    return answer
  }) as Desk['ask']
  await open({ desk: { ...desk, ask } })
  await choose('Preset for 3BA', 'Mine')
  await until(() => !status().startsWith('Choose'))
  await press('Build outfits')
  await until(() => button('Stop'))
  // This has nothing to do with the build.
  await until(() => text('.at-note').includes('Set up BodySlide?'))
  expect(text('.at-corner')).toContain('Set up BodySlide?')
  // The build goes on without the window, which can be opened again.
  await close()
  expect(document.querySelector('.at-builder')).toBeNull()
  expect(row()).toBe('Building')
  await press(OPEN)
  expect(button('Stop')).toBeDefined()
  await close()
  await visit('library')
  const rows = [...document.querySelectorAll<HTMLElement>('main .at-mod[data-id]')]
  const iron = rows.find((row) => row.textContent!.startsWith('Iron'))!
  await act(async () => iron.click())
  await key(iron, 'Delete')
  await press('Delete')
  expect(read(IRON)).toBe('iron')
  expect(text('.at-note')).not.toContain('Iron')
  await act(async () => end())
  await until(() => read(SILK) === 'Mine: silk')
  expect((await profile()).rows).toHaveLength(2)
})

test('without anything to build, the meshes of the last build leave the game', async () => {
  await open()
  await choose('Preset for 3BA', 'Mine')
  await until(() => button('Build outfits') && !status().startsWith('Choose'))
  await press('Build outfits')
  await until(() => document.querySelector('.at-note'))
  const own = await profile()
  const rows = own.rows.map((row, i) => (i === 1 ? { ...row, enabled: false } : row))
  rows.push(mod(3, 'Empty', { [SETS + '/none.osp']: '', [BODYSLIDE]: 'made up' }))
  await dispatch({ type: 'save', target: { id: own.id, revision: own.revision }, rows })
  await mount()
  // Atrium still has to deploy that.
  await press('Deploy')
  await until(() => read(IRON) && !existsSync(data(SETS + '/iron.osp')))
  await builder()
  await until(() => button('Build outfits'))
  await press('Build outfits')
  await until(() => read(IRON) === 'iron')
  expect(existsSync(data(SILK))).toBe(false)
  await until(() => status() === 'There is nothing to build.')
  expect(status()).toBe('There is nothing to build.')
})

test('a copy of the profile knows the answers', async () => {
  await open()
  await choose('Preset for 3BA', 'Other')
  await until(() => button('Build outfits') && !status().startsWith('Choose'))
  await press('Build outfits')
  await until(() => document.querySelector('.at-note'))
  const { id, revision } = await profile()
  await dispatch({ type: 'create', name: 'Copy', source: { id, revision } })
  await mount()
  await builder()
  await press('Deploy')
  await until(() => status().endsWith('changed.'))
  expect(field('Preset for 3BA').value).toBe('Other')
})

const PLAN: Outfits = {
  needed: false,
  installed: [['3BA', 'BHUNP'], ['HIMBO']],
  builds: [
    { body: '3BA', preset: 'Mine', presets: ['Mine', 'Other'], sets: 1200, changed: 0 },
    { body: 'HIMBO', preset: 'His', presets: ['His'], sets: 1, changed: 0 },
  ],
  questions: [],
  failed: [
    { set: 'Silk 3BA', why: 'Unable to load input nif' },
    { set: 'Wool 3BA', why: null },
  ],
  guessed: [{ set: 'Boots', why: 'does not say for which body it is' }],
  without: [{ mesh: 'meshes\\cape\\cape', sets: ['Cape UNP'] }],
  noFiles: ['meshes\\a\\one', 'meshes\\a\\two', 'meshes\\odd'],
  mods: { 'meshes\\a\\one': 'Old Robes 1.0', 'meshes\\a\\two': 'Old Robes 1.0' },
  saved: null,
  unknownBodies: ['Oak Nude'],
  twice: ['Twin'],
  unreadable: ['Odd'],
}
type Sent = { type: string; answers?: { bodies: string[]; presets: string[] } }
/** The page with this plan. A build waits until `answer` is called. */
async function show(plan: Outfits | string, first = true) {
  const sent: Sent[] = []
  let answer = (_: Outfits | { code: string; message: string } | null) => {}
  const ask = (async (type: string, body: { answers: Sent['answers'] }) => {
    if (type === 'outfits') {
      sent.push({ type, answers: body.answers })
      if (typeof plan === 'string') throw { code: 'NO_SETS', message: plan }
      return plan
    }
    if (type === 'buildOutfits') {
      sent.push({ type, answers: body.answers })
      return new Promise((done, fail) => {
        answer = (now) => (now && 'code' in now ? fail(now) : done(now as never))
      })
    }
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  let stopped = 0
  const cancel = async () => {
    stopped++
    answer({ code: 'CANCELLED', message: 'Cancelled.' })
  }
  await dispatch({ type: 'load' })
  if (first) await deployed()
  await mount({ desk: { ...desk, ask, cancel } })
  await builder()
  return {
    sent,
    stopped: () => stopped,
    answer: (now: Parameters<typeof answer>[0]) => act(async () => answer(now)),
  }
}
const lines = (group: string) =>
  [...document.querySelectorAll(`[role=group][aria-label="${group}"] li`)].map((li) =>
    [...li.children].map((child) => child.textContent),
  )

test('the page says what does not fit, and names the mods', async () => {
  await show(PLAN)
  expect(status()).toBe('1,199 outfits are up to date.')
  expect(lines('Not built')).toEqual([
    ['Oak Nude', 'Atrium does not know this body.'],
    ['Silk 3BA', 'Unable to load input nif'],
    ['Wool 3BA', 'BodySlide does not say why. It must be version 6.1 or newer.'],
    ['Twin', 'Another outfit has the same name.'],
    ['Odd', 'Its file is damaged.'],
  ])
  expect(lines('Without a version for your body')).toEqual([['meshes\\cape\\cape', '']])
  expect(lines('Without files for BodySlide, so they keep their shape')).toEqual([
    ['meshes\\odd', ''],
    ['Old Robes 1.0', '2 pieces'],
  ])
  expect(lines('Built, but look at them in the game')).toEqual([
    ['Boots', 'does not say for which body it is'],
  ])
  // Only what has a choice can be chosen.
  expect(document.querySelectorAll('.at-outfits select')).toHaveLength(2)
  expect(field('Body of women').value).toBe('3BA')
  expect(button('Try the rest again')).toBeDefined()
})

test('a body and its preset stay chosen until that body is gone', async () => {
  const { sent } = await show(PLAN)
  await choose('Body of women', 'BHUNP')
  await choose('Preset for 3BA', 'Other')
  expect(sent.at(-1)!.answers).toEqual({ bodies: ['BHUNP'], presets: ['3BA=Other'] })
  await choose('Body of women', '3BA')
  expect(sent.at(-1)!.answers!.bodies).toEqual(['3BA'])
  const { sent: later } = await show({ ...PLAN, installed: [['BHUNP'], []] }, false)
  expect(later.map(({ answers }) => answers!.bodies)).toEqual([['3BA'], []])
})

test('nothing else changes the game folder during a build, which can be stopped', async () => {
  const { stopped, answer } = await show({ ...PLAN, needed: true })
  await press('Build outfits')
  await until(() => button('Stop'))
  expect(status()).toBe('Building outfits. This can take minutes. You can close this window.')
  expect(field('Preset for 3BA').disabled).toBe(true)
  expect(button('Build outfits')).toBeUndefined()
  await press('Stop')
  expect(stopped()).toBe(1)
  await wait()
  expect(document.querySelector('.at-note')).toBeNull()
  expect(button('Build outfits')).toBeDefined()
  await press('Build outfits')
  await until(() => button('Stop'))
  // A no to the question whether BodySlide may start.
  await answer(null)
  await wait()
  expect(document.querySelector('.at-note')).toBeNull()
  await press('Build outfits')
  await until(() => button('Stop'))
  await answer({ code: 'OUTFITS', message: 'BodySlide is not in Data.' })
  await wait()
  expect(text('.at-note')).toContain('Can’t build the outfitsBodySlide is not in Data.')
})

test('without files for BodySlide, there is nothing to press', async () => {
  await show('No mod of this profile has files for BodySlide, so there is nothing to build.')
  expect(status()).toContain('so there is nothing to build.')
  expect(news()).toBeNull()
})
