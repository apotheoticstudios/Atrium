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
  key,
  labelled,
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
const close = () => act(async () => query('.at-bench footer .quiet').click())
const data = (file: string) => join(app.dir, 'test-data', file)
const read = (file: string) => readFileSync(data(file), 'utf8')
const bytes = (text: string) => [...Buffer.from(text)]
/** What Tools says about it. */
const row = () => text('.at-toollist [data-id]:has([aria-label="Edit Outfit builder"]) .status')
const status = () => text('.at-bench :is(footer, .none) > [role=status]')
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
/** Opens one of the lines at the left. */
const go = (name: string) =>
  act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-bench nav .ln')]
      .find((line) => line.querySelector('span')!.textContent === name)!
      .click(),
  )
const choose = async (label: string, name: string) => {
  const tiles = labelled(label).querySelectorAll('button')
  await act(async () => [...tiles].find((tile) => tile.textContent === name)!.click())
  await wait()
}
const chosen = (label: string) => labelled(label).querySelector('[aria-checked=true]')?.textContent
/** The main button, which says how many it builds. */
const build = () =>
  [...document.querySelectorAll<HTMLButtonElement>('.at-bench button')].find((one) =>
    one.textContent!.startsWith('Build '),
  )

test('one press builds the outfits, makes them a mod and deploys it', async () => {
  await open()
  expect(status()).toBe('Choose first, then build.')
  expect(text('.at-bench nav')).toContain('Women')
  expect(text('.at-bench nav')).toContain('3BA')
  expect(build()!.disabled).toBe(true)
  await choose('Shape for 3BA', 'Mine')
  await until(() => status() !== 'Choose first, then build.')
  expect(status()).toBe('2 of 2 outfits are new or changed.')
  expect(news()).not.toBeNull()
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('The outfits fit your body2 outfits built.')
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  await until(() => status() === '2 outfits are up to date.')
  expect(status()).toBe('2 outfits are up to date.')
  expect(build()).toBeUndefined()
  expect(news()).toBeNull()

  // The choice is still there, and another one builds again, in place of the last mod.
  await mount()
  await builder()
  await until(() => !status().startsWith('Looking'))
  expect(chosen('Shape for 3BA')).toBe('Mine')
  await choose('Shape for 3BA', 'Other')
  await until(() => build())
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  expect(read(IRON)).toBe('Other: iron')
  expect((await profile()).rows).toHaveLength(3)
})

test('changes of the profile are deployed first', async () => {
  await open()
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Choose'))
  const own = await profile()
  const rows = own.rows.map((row, i) => ({ ...row, enabled: i > 0 }))
  await dispatch({ type: 'save', target: { id: own.id, revision: own.revision }, rows })
  await mount()
  await builder()
  await until(() => build())
  expect(existsSync(data(IRON))).toBe(true)
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([false, true, true])
})

test('a question before the build is asked in the window, and not behind it', async () => {
  await open()
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Choose'))
  const own = await profile()
  const rows = own.rows.map((row, i) => ({ ...row, enabled: i > 0 }))
  await dispatch({ type: 'save', target: { id: own.id, revision: own.revision }, rows })
  writeFileSync(data(SILK), 'changed by hand')
  await mount()
  await builder()
  await until(() => build())
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-bench .at-note')).toContain('A mod file was changed')
  expect(document.querySelectorAll('.at-note')).toHaveLength(1)
  await press('Use the original file')
  await until(() => text('.at-note').includes('The outfits fit your body'))
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  // Closed, the window leaves what Atrium says where it always is.
  await close()
  expect(text('.at-corner .at-note')).toContain('The outfits fit your body')
  await press(OPEN)
  expect(document.querySelector('.at-bench .at-note')).toBeNull()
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
  expect(document.querySelector('.at-bench')).toBeNull()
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
  await choose('Shape for 3BA', 'Mine')
  await until(() => !status().startsWith('Choose'))
  await press(build()!.textContent!)
  await until(() => button('Stop'))
  // This has nothing to do with the build.
  await until(() => text('.at-note').includes('Set up BodySlide?'))
  expect(text('.at-corner')).toContain('Set up BodySlide?')
  // The build goes on without the window, which can be opened again.
  await close()
  expect(document.querySelector('.at-bench')).toBeNull()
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
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Choose'))
  await press(build()!.textContent!)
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
  await until(() => build())
  await press(build()!.textContent!)
  await until(() => read(IRON) === 'iron')
  expect(existsSync(data(SILK))).toBe(false)
  await until(() => status() === 'There is nothing to build.')
  expect(status()).toBe('There is nothing to build.')
})

test('a copy of the profile knows the answers', async () => {
  await open()
  await choose('Shape for 3BA', 'Other')
  await until(() => build() && !status().startsWith('Choose'))
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  const { id, revision } = await profile()
  await dispatch({ type: 'create', name: 'Copy', source: { id, revision } })
  await mount()
  await builder()
  await press('Deploy')
  await until(() => status().endsWith('changed.'))
  expect(chosen('Shape for 3BA')).toBe('Other')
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
const lines = async (name: string) => {
  await go(name)
  return [...document.querySelectorAll(`.at-pane [aria-label="${name}"] li`)].map((li) =>
    [...li.children].map((child) => child.textContent),
  )
}

test('the page says what does not fit, and names the mods', async () => {
  await show(PLAN)
  expect(status()).toBe('1,199 outfits are up to date.')
  expect(chosen('Body of women')).toBe('3BA')
  expect(await lines('Not built')).toEqual([
    ['Oak Nude', 'Atrium does not know this body.'],
    ['Silk 3BA', 'Unable to load input nif'],
    ['Wool 3BA', 'BodySlide does not say why. It must be version 6.1 or newer.'],
    ['Twin', 'Another outfit has the same name.'],
    ['Odd', 'Its file is damaged.'],
  ])
  expect(await lines('For another body')).toEqual([['meshes\\cape\\cape', '']])
  expect(await lines('Keep their shape')).toEqual([
    ['meshes\\odd', ''],
    ['Old Robes 1.0', '2 pieces'],
  ])
  expect(await lines('Look at them')).toEqual([['Boots', 'does not say for which body it is']])
  // There is only one body for men, and one shape for it.
  await go('Men')
  expect(document.querySelector('[aria-label="Body of men"]')).toBeNull()
  expect(chosen('Shape for HIMBO')).toBe('His')
  expect(button('Try the rest again')).toBeDefined()
})

test('a body and its shape stay chosen until that body is gone', async () => {
  const { sent } = await show(PLAN)
  await choose('Body of women', 'BHUNP')
  await choose('Shape for 3BA', 'Other')
  expect(sent.at(-1)!.answers).toEqual({ bodies: ['BHUNP'], presets: ['3BA=Other'] })
  await choose('Body of women', '3BA')
  expect(sent.at(-1)!.answers!.bodies).toEqual(['3BA'])
  const { sent: later } = await show({ ...PLAN, installed: [['BHUNP'], []] }, false)
  expect(later.map(({ answers }) => answers!.bodies)).toEqual([['3BA'], []])
})

test('a long list of shapes has a search', async () => {
  const presets = Array.from({ length: 30 }, (_, i) => `Shape ${i}`)
  const builds = [{ ...PLAN.builds[0]!, preset: 'Shape 1', presets }]
  await show({ ...PLAN, builds })
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(24)
  await press('Show more (6)')
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(30)
  expect(button('Show more (6)')).toBeUndefined()
  await type(labelled('Find a shape'), 'shape 2')
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(11)
  await type(labelled('Find a shape'), 'nothing')
  expect(text('.at-pane')).toContain('Nothing has this name.')
})

test.each([
  ['Each person has their own shape in the game', []],
  ['No mod has a shape for this body', [{ set: '3BA', why: 'no preset fits this body' }]],
])('without a shape to choose, it says: %s', async (says, guessed) => {
  const builds = [{ ...PLAN.builds[0]!, preset: 'Plain body', presets: ['Plain body'] }]
  await show({ ...PLAN, builds, guessed })
  expect(text('.at-pane')).toContain(says)
  expect(document.querySelector('[aria-label="Shape for 3BA"]')).toBeNull()
})

test('nothing else changes the game folder during a build, which can be stopped', async () => {
  const { stopped, answer } = await show({ ...PLAN, needed: true })
  await press(build()!.textContent!)
  await until(() => button('Stop'))
  expect(status()).toBe('Building outfits. This can take minutes. You can close this window.')
  expect(labelled('Shape for 3BA').querySelectorAll('button:not(:disabled)')).toHaveLength(0)
  expect(build()).toBeUndefined()
  await press('Stop')
  expect(stopped()).toBe(1)
  await wait()
  expect(document.querySelector('.at-note')).toBeNull()
  expect(build()).toBeDefined()
  await press(build()!.textContent!)
  await until(() => button('Stop'))
  // A no to the question whether BodySlide may start.
  await answer(null)
  await wait()
  expect(document.querySelector('.at-note')).toBeNull()
  await press(build()!.textContent!)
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
