import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Form, Ring, Shown } from '../looks'
import type { OutfitAnswers, Outfits, Part, Why, Worn } from '../outfits'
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
  await until(() => !status().startsWith('Checking'))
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
  await act(async () =>
    [...tiles].find((tile) => tile.querySelector('.name')!.textContent === name)!.click(),
  )
  await wait()
}
const chosen = (label: string) =>
  labelled(label).querySelector('[aria-checked=true] > .name')?.textContent
/** The main button, which says how many it builds. */
const build = () =>
  [...document.querySelectorAll<HTMLButtonElement>('.at-bench button')].find((one) =>
    one.textContent!.startsWith('Build '),
  )

test('one press builds the outfits, makes them a mod and deploys it', async () => {
  await open()
  expect(status()).toBe('2 outfits to build.')
  expect(text('.at-bench nav')).toContain('Women')
  expect(text('.at-bench nav')).toContain('3BA')
  expect(chosen('Shape for 3BA')).toBe('Automatic')
  expect(news()).not.toBeNull()
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain(
    '2 outfits built. From now on, Deploy and Launch build new ones.',
  )
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  await until(() => status() === '2 outfits up to date.')
  expect(status()).toBe('2 outfits up to date.')
  expect(build()).toBeUndefined()
  expect(news()).toBeNull()

  // Another shape builds again, in place of the last mod, and the choice is still there later.
  await choose('Shape for 3BA', 'Other')
  await until(() => build())
  await press(build()!.textContent!)
  await until(() => read(IRON) === 'Other: iron')
  await mount()
  await builder()
  await until(() => !status().startsWith('Checking'))
  expect(chosen('Shape for 3BA')).toBe('Other')
  expect((await profile()).rows).toHaveLength(3)
})

test('the build before the last one comes back with its choices', async () => {
  await open()
  const about = () => [...document.querySelectorAll('.at-bench .part')].at(-1)!.textContent
  const make = async (shape: string) => {
    await press(build()!.textContent!)
    await until(() => read(IRON) === `${shape}: iron`)
    await until(() => status() === '2 outfits up to date.')
  }
  await go('General')
  expect(about()).not.toContain('Previous build')
  await make('Mine')
  expect(about()).toContain('Previous buildAfter your next build, you can return to this one here.')
  expect(button('Restore')).toBeUndefined()
  await go('Women')
  await choose('Shape for 3BA', 'Other')
  await until(() => build())
  await make('Other')
  await go('General')
  expect(about()).toMatch(/From \d+ \w+, \d\d:\d\d\. Restore .* All outfits together use \d+ B\./)

  await press('Restore')
  await until(() => text('.at-note').includes('Previous build restored'))
  expect(read(IRON)).toBe('Mine: iron')
  await until(() => status() === '2 outfits up to date.')
  await go('Women')
  expect(chosen('Shape for 3BA')).toBe('Automatic')
  expect(build()).toBeUndefined()
  // The same again brings back the last one.
  await go('General')
  await press('Restore')
  await until(() => read(IRON) === 'Other: iron')
  await until(() => status() === '2 outfits up to date.')
  await go('Women')
  expect(chosen('Shape for 3BA')).toBe('Other')
})

test('a build of other mods comes back without a new build', async () => {
  const asked: string[] = []
  const watched: Desk = {
    ...desk,
    ask: (type, body) => {
      asked.push(type)
      return desk.ask(type, body)
    },
  }
  await open({ desk: watched })
  await press(build()!.textContent!)
  await until(() => read(IRON) === 'Mine: iron')
  await until(() => status() === '2 outfits up to date.')
  const { id, revision, rows } = await profile()
  const steel = mod(3, 'Steel', { [IRON]: 'steel', [SETS + '/steel.osp']: IRON })
  await dispatch({ type: 'save', target: { id, revision }, rows: [...rows, steel] })
  await mount({ desk: watched })
  await builder()
  await until(() => button('Deploy'))
  await press('Deploy')
  await until(() => read(IRON) === 'Mine: steel')
  await until(() => status().endsWith('up to date.'))
  await go('General')
  asked.length = 0
  await press('Restore')
  await until(() => text('.at-note').includes('Previous build restored'))
  expect(read(IRON)).toBe('Mine: iron')
  expect(asked).not.toContain('buildOutfits')
})

test('changes of the profile are deployed first', async () => {
  await open()
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Checking'))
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

test('a new mod that is not deployed yet is one press away', async () => {
  await open()
  await press(build()!.textContent!)
  await until(() => status() === '2 outfits up to date.')
  const { id, revision, rows } = await profile()
  await dispatch({
    type: 'save',
    target: { id, revision },
    rows: [...rows, mod(3, 'More', { 'readme.txt': 'hello' })],
  })
  await mount()
  await builder()
  const waits = '2 outfits up to date. Your latest changes are not deployed yet.'
  await until(() => status() === waits)
  expect(status()).toBe(waits)
  await press('Deploy')
  await until(() => status() === '2 outfits up to date.')
  expect(status()).toBe('2 outfits up to date.')
  expect(button('Deploy')).toBeUndefined()
})

test('a question before the build is asked in the window, and not behind it', async () => {
  await open()
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Checking'))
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
  await until(() => text('.at-note').includes('Outfits are up to date'))
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  // Closed, the window leaves what Atrium says where it always is.
  await close()
  expect(text('.at-corner .at-note')).toContain('Outfits are up to date')
  await press(OPEN)
  expect(document.querySelector('.at-bench .at-note')).toBeNull()
})

test('Tools says what the builder is waiting for', async () => {
  await open()
  await close()
  expect(row()).toBe('Build needed')
  await show(PLAN, false)
  await close()
  expect(row()).toBe('2 failed')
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
  expect(status()).toBe('Deploy Default to build its outfits.')
  await press('Deploy')
  await until(() => status() === '1 outfit to build.')
  expect(status()).toBe('1 outfit to build.')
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
  await until(() => !status().startsWith('Checking'))
  await press(build()!.textContent!)
  await until(() => button('Stop'))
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

test('nobody is asked to set up BodySlide, which is still there to add', async () => {
  await open()
  await until(() => status() === '2 outfits to build.')
  await close()
  await wait(300)
  expect(document.querySelector('.at-note')).toBeNull()
  await press('Add tool')
  const items = [...document.querySelectorAll('[role=menuitem]')].map((item) => item.textContent)
  expect(items).toEqual(['BodySlide', 'Other program'])
})

test('without anything to build, the meshes of the last build leave the game', async () => {
  await open()
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Checking'))
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  const own = await profile()
  const rows = own.rows.map((row, i) => (i === 1 ? { ...row, enabled: false } : row))
  rows.push(mod(3, 'Empty', { [SETS + '/none.osp']: '', [BODYSLIDE]: 'made up' }))
  await dispatch({ type: 'save', target: { id: own.id, revision: own.revision }, rows })
  await mount()
  // Atrium still has to deploy that, and looks at the outfits after it.
  await press('Deploy')
  await until(() => read(IRON) === 'iron')
  expect(existsSync(data(SILK))).toBe(false)
  await builder()
  await until(() => status() === 'Nothing to build.')
  expect(status()).toBe('Nothing to build.')
})

test('a copy of the profile knows the answers', async () => {
  await open()
  await choose('Shape for 3BA', 'Other')
  await until(() => build() && !status().startsWith('Checking'))
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  const { id, revision } = await profile()
  await dispatch({ type: 'create', name: 'Copy', source: { id, revision } })
  await mount()
  await builder()
  await press('Deploy')
  await until(() => status().endsWith('to build.'))
  expect(chosen('Shape for 3BA')).toBe('Other')
})

/** What the program says about how a shape looks, by its body and its name. */
let figure: (shape: [string, string], turns: boolean) => Shown = () => ({})
const of = (body: string, ...presets: string[]) => ({
  ...{ body, presets, preset: presets[0]!, automatic: { name: presets[0]!, why: null } },
  ...{ from: {}, sizes: {}, sets: 1, changed: 0 },
})
const PLAN: Outfits = {
  needed: false,
  bodySlide: 0,
  installed: [['3BA', 'BHUNP'], ['HIMBO']],
  automatic: [{ name: '3BA', why: null }, null],
  builds: [{ ...of('3BA', 'Mine', 'Other'), sets: 1200 }, of('HIMBO', 'His')],
  choices: [],
  types: { physics: 0, skimpy: 0, heels: 0 },
  fsmp: true,
  failed: [
    { set: 'Silk 3BA', why: 'Unable to load input nif' },
    { set: 'Wool 3BA', why: null },
  ],
  causes: [
    {
      ...{ why: 'Coats is missing BodySlide files.', fix: 'Reinstall it.' },
      ...{ mod: 'Coats', sets: ['Silk 3BA', 'Wool 3BA'] },
    },
  ],
  guessed: [{ set: 'Boots', why: 'its files do not say which body it is for' }],
  without: [{ mesh: 'meshes\\cape\\cape', sets: ['Cape UNP'] }],
  withoutGame: [],
  left: [],
  pieces: [],
  noFiles: ['meshes\\a\\one', 'meshes\\a\\two', 'meshes\\odd'],
  mods: { 'meshes\\a\\one': 'Old Robes 1.0', 'meshes\\a\\two': 'Old Robes 1.0' },
  saved: null,
  earlier: null,
  bytes: 0,
  unknownBodies: ['Oak Nude'],
  twice: ['Twin'],
  unreadable: ['Odd'],
}
type Sent = { type: string; answers?: OutfitAnswers }
/** The page with this plan. A build waits until `answer` is called. */
async function show(plan: Outfits | string, first = true, called?: Record<string, Worn>) {
  const sent: Sent[] = []
  let answer = (_: Outfits | { code: string; message: string } | null) => {}
  const ask = (async (type: string, body: { answers: Sent['answers'] }) => {
    if (type === 'outfits') {
      sent.push({ type, answers: body.answers })
      if (typeof plan === 'string')
        throw { code: plan === 'It broke.' ? 'OUTFITS' : 'NO_SETS', message: plan }
      return plan
    }
    if (type === 'buildOutfits') {
      sent.push({ type, answers: body.answers })
      return new Promise((done, fail) => {
        answer = (now) => (now && 'code' in now ? fail(now) : done(now as never))
      })
    }
    if (type === 'clothingPictures') {
      const { things } = body as unknown as { things: string[] }
      return things.map((id) => ({ id, women: /[>+]/.test(id) ? `data:,${id}` : undefined }))
    }
    if (type === 'outfitFigures') {
      const { shapes, turns } = body as unknown as { shapes: [string, string][]; turns: boolean }
      return shapes.map((one) => figure(one, turns))
    }
    if (type === 'outfitNames') {
      if (!called) throw { code: 'CLOTHING', message: 'It broke.' }
      return called
    }
    if (type === 'clothingModel' || type === 'outfitModel') {
      sent.push({ type, answers: body.answers })
      return { why: type === 'outfitModel' ? 'is new' : 'is old' }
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
    [...li.querySelectorAll(':scope > :not(.picture)')].map((child) => child.textContent),
  )
}

test('the page says what does not fit, and names the mods', async () => {
  await show(PLAN)
  expect(status()).toBe('1,199 outfits up to date, 2 failed.')
  expect(chosen('Body of women')).toBe('Automatic')
  expect(await lines('Failed')).toEqual([
    ['Oak Nude', 'Unsupported body'],
    ['Twin', 'Another outfit has the same name, and BodySlide only reads one of them'],
    ['Odd', 'Damaged file. Download its mod again'],
  ])
  expect(await lines('Incompatible')).toEqual([['Cape', 'cape']])
  expect(await lines('No BodySlide files')).toEqual([['Odd'], ['Old Robes 1.0', '2 pieces']])
  expect(await lines('Manual review')).toEqual([
    ['Boots', 'Its files do not say which body it is for'],
  ])
  // There is only one body for men, and one shape for it.
  await go('Men')
  expect(document.querySelector('[aria-label="Body of men"]')).toBeNull()
  expect(chosen('Shape for HIMBO')).toBe('Automatic')
  expect(button('Retry failed')).toBeDefined()
})

test('outfits that the body may come through are listed, but not those that are fixed', async () => {
  const through: NonNullable<Outfits['through']> = [
    { set: 'Plate', mesh: 'meshes\\plate', size: 320, where: 'chest' },
    { set: 'Coat', mesh: 'meshes\\coat', size: 90, where: 'hips' },
    { set: 'Shirt', mesh: 'meshes\\shirt', size: 30, where: 'arms' },
    { set: 'Robe', mesh: 'meshes\\robe', size: 0, where: 'back' },
  ]
  const pieces = [...through, { set: 'Hat', mesh: 'meshes\\hat' }].map(({ set, mesh }) => {
    return { set, mesh, mod: null, body: '3BA' }
  })
  await show({ ...PLAN, guessed: [], through, pieces })
  expect(await lines('Poor fit')).toEqual([
    ['Plate', 'A large area at the chest'],
    ['Coat', 'An area like a hand at the hips'],
    ['Shirt', 'A small spot at the arms'],
  ])
  // All outfits says it too, where the search looks.
  // The first line is the group.
  const [, ...all] = await lines('All outfits')
  expect(all.map((one) => one.slice(0, 2))).toEqual([
    ['Coat', 'The body may show through at the hips'],
    ['Hat', 'Up to date'],
    ['Plate', 'The body may show through at the chest'],
    ['Robe', 'Up to date. A gap at the back was closed'],
    ['Shirt', 'The body may show through at the arms'],
  ])
})

test('without a body there is nothing to build, but a way to one', async () => {
  const none = {
    ...{ failed: [], causes: [], guessed: [], without: [], noFiles: null, unknownBodies: [] },
  }
  await show({
    ...PLAN,
    ...none,
    needed: false,
    installed: [[], []],
    automatic: [null, null],
    builds: [],
    twice: [],
    unreadable: [],
  })
  expect(status()).toBe('Nothing to build.')
  expect(text('.at-pane')).toContain('No body mod is enabled.')
  expect(build()).toBeUndefined()
  await press('Browse mods')
  expect(document.querySelector('.at-bench')).toBeNull()
  expect(document.querySelector('nav [aria-current]')!.textContent).toContain('Browse')
})

test('a body and its shape stay chosen until that body is gone', async () => {
  const { sent } = await show(PLAN)
  await choose('Body of women', 'BHUNP')
  await choose('Shape for 3BA', 'Other')
  expect(sent.at(-1)!.answers).toEqual({ bodies: ['BHUNP'], presets: ['3BA=Other'] })
  await choose('Body of women', '3BA')
  expect(sent.at(-1)!.answers!.bodies).toEqual(['3BA'])
  const { sent: later } = await show({ ...PLAN, installed: [['BHUNP'], []] }, false)
  // The window asks once more when it opens.
  expect(later.map(({ answers }) => answers!.bodies).slice(0, 2)).toEqual([['3BA'], []])
})

test('Atrium chooses by itself, says why, and can be told otherwise', async () => {
  const plan: Outfits = {
    ...PLAN,
    needed: true,
    automatic: [{ name: '3BA', why: 'From the mod 3BA, which wins here' }, null],
    builds: [
      {
        ...{ ...PLAN.builds[0]!, changed: 12, from: { Other: 'Shapes 2.0' } },
        presets: ['Unknown', 'Other', 'Mine'],
        sizes: { Mine: 0.4, Other: 11.6 },
        automatic: { name: 'Mine', why: 'Last used in BodySlide' },
      },
      { ...PLAN.builds[1]!, automatic: { name: 'His', why: 'The only preset for this body' } },
    ],
    choices: [
      {
        ...{ mesh: 'robe', chosen: 'Robe', automatic: { name: 'Robe', why: 'It wins here' } },
        ...{ sets: ['Robe', 'Robe (HDT)'], from: { 'Robe (HDT)': 'Robes 1.0' } },
        versions: ['', '(HDT)'],
        shapes: { 'Robe (HDT)': 'ShapeData\\Robe.nif' },
      },
      {
        ...{ mesh: 'cape', chosen: 'Cape', automatic: { name: 'Cape', why: null } },
        ...{ sets: ['Cape', 'Cape 2'], from: {}, versions: ['Cape', 'Cape 2'] },
      },
    ],
  }
  const { sent } = await show({ ...plan, withoutGame: ['HIMBO'] })
  expect(text('.at-pane .part')).toContain(
    'Building fits them to the body 3BA and the shape below. 12 to build.',
  )
  // Only the body that lacks them says so.
  const lacks = 'None of your mods fits Skyrim’s original clothes to HIMBO'
  expect(text('.at-pane')).not.toContain('Vanilla clothes')
  await go('Men')
  expect(text('.at-pane')).toContain(lacks)
  await go('Women')
  const tiles = (label: string) =>
    [...labelled(label).querySelectorAll('[role=radio]')].map((tile) => tile.textContent)
  expect(tiles('Body of women')).toEqual([
    ...['Automatic3BA. From the mod 3BA, which wins here', '3BA', 'BHUNP'],
  ])
  // From slim to full.
  expect(tiles('Shape for 3BA')).toEqual([
    ...[
      'AutomaticMine. Last used in BodySlide',
      'MineAbout as big as the default body',
      'Other12% fuller. From Shapes 2.0',
      'Unknown',
    ],
  ])
  const own = () => [...document.querySelectorAll('.ln.own')].map((line) => line.textContent)
  expect([chosen('Body of women'), chosen('Shape for 3BA')]).toEqual(['Automatic', 'Automatic'])
  expect(own()).toEqual([])
  await choose('Body of women', '3BA')
  await choose('Shape for 3BA', 'Other')
  expect(sent.at(-1)!.answers).toEqual({ bodies: ['3BA'], presets: ['3BA=Other'] })
  expect([chosen('Body of women'), chosen('Shape for 3BA')]).toEqual(['3BA', 'Other'])
  expect(own()).toEqual(['Women3BA'])
  await choose('Body of women', 'Automatic')
  await choose('Shape for 3BA', 'Automatic')
  expect(sent.at(-1)!.answers).toEqual({ bodies: [], presets: [] })

  // Of several versions of the same piece one can be chosen, those that nobody is sure of first.
  await go('Versions')
  const versions = () =>
    [...document.querySelectorAll('.at-pane .results > li')].map((line) =>
      [...line.querySelectorAll('span:not(.picture), [aria-expanded]')].map(
        (one) => one.textContent,
      ),
    )
  expect(versions()).toEqual([
    ['Cape', 'No clear match. Check it in the game', 'Automatic: Cape'],
    ['Robe', 'It wins here', 'Automatic: Standard'],
  ])
  await press('Version of Robe: Automatic: Standard')
  expect(tiles('Version of Robe')).toEqual([
    ...['AutomaticStandard', 'Standard', 'Physics (HDT)Robes 1.0'],
  ])
  expect(chosen('Version of Robe')).toBe('Automatic')
  // Each has the picture of what it is made from, and what it makes stands before that.
  const drawn = [...labelled('Version of Robe').querySelectorAll('.picture > *')]
  expect(drawn.map((one) => one.getAttribute('src'))).toEqual([
    ...[null, null, 'data:,robe Robe (HDT)>ShapeData\\Robe.nif'],
  ])
  await choose('Version of Robe', 'Physics (HDT)')
  expect(sent.at(-1)!.answers!.sets).toEqual(['Robe (HDT)'])
  expect(button('Turn Physics (HDT) around')).toBeDefined()
  // It stays open, so that somebody can compare them.
  expect(chosen('Version of Robe')).toBe('Physics (HDT)')
  expect(versions()[1]!.slice(1, 3)).toEqual(['Your choice', 'Physics (HDT)'])
  await choose('Version of Robe', 'Automatic')
  expect(sent.at(-1)!.answers!.sets).toEqual([])
})

test('bodies that followers bring are no clothes without files', async () => {
  const mira = 'meshes\\actors\\character\\mira\\body\\femalebody'
  const noFiles = [mira, 'meshes\\Lynx\\malebody', 'meshes\\odd']
  await show({ ...PLAN, noFiles, mods: { [mira]: 'Mira 2.0' } })
  expect(await lines('No BodySlide files')).toEqual([['Odd']])
  expect(await lines('Own bodies')).toEqual([
    ['Mira', 'Mira 2.0'],
    ['Lynx', 'meshes\\Lynx\\malebody'],
  ])
  // A body never has a picture.
  const signs = [...document.querySelectorAll('.at-pane .results .picture')]
  expect(signs).toHaveLength(2)
  expect(signs.some((sign) => sign.querySelector('img'))).toBe(false)
})

test('single parts of an outfit can be taken off, and put on again', async () => {
  const of = (set: string, parts?: Record<string, string>) => ({
    ...{ set, mesh: 'm\\' + set, mod: 'Robes 1.0', body: '3BA', parts },
  })
  const pieces = [
    of('Coat', { 'No Hood': 'Hood', NoBags: 'Bags' }),
    of('Robe'),
    of('Cape', { Fur: 'Fur' }),
  ]
  const { sent } = await show({ ...PLAN, needed: true, pieces })
  const off = () => sent.at(-1)!.answers!.off
  // Only those that have any.
  expect(await lines('Parts')).toEqual([
    ['Cape', 'Robes 1.0', 'None off'],
    ['Coat', 'Robes 1.0', 'None off'],
  ])
  await press('Parts of Coat: None off')
  await flip('Hood of Coat')
  expect(off()).toEqual([['Coat', 'No Hood']])
  expect(button('Parts of Coat: Hood off')).toBeDefined()
  expect(labelled('Hood of Coat').textContent).toBe('Off')
  await flip('Bags of Coat')
  expect(button('Parts of Coat: 2 of 2 off')).toBeDefined()
  await flip('Hood of Coat')
  expect(off()).toEqual([['Coat', 'NoBags']])
  // It counts as a choice of the user, so it can be reset.
  expect([...document.querySelectorAll('.ln.own')].map((line) => line.textContent)).toEqual([
    'Parts2',
  ])
  await press('Undo changes')
  expect(off()).toBeUndefined()
})

/** The mods on the page with all outfits, and the outfits of those that are open. */
const shelf = () =>
  [...labelled('All outfits').querySelectorAll('li')].map((line) =>
    [...line.children]
      .filter((child) => !child.matches('.picture, ul'))
      .map((child) => child.textContent),
  )
/** The last one with this name is the outfit, if its mod is called the same. */
const flip = async (name: string, detail = 1) => {
  const all = document.querySelectorAll(`.at-pane [role=switch][aria-label="${name}"]`)
  await act(async () =>
    [...all].at(-1)!.dispatchEvent(new MouseEvent('click', { bubbles: true, detail })),
  )
  await wait()
}

test('outfits and whole mods can be disabled and enabled', async () => {
  const names = ['Coat', 'Cape', 'Robe', ...Array.from({ length: 30 }, (_, i) => `Boots ${i}`)]
  const pieces = names.map((set, i) => ({
    ...{ set, mesh: 'm\\' + set, mod: i < 3 ? 'Robes' : null, body: '3BA' },
  }))
  const plan: Outfits = { ...PLAN, needed: true, pieces }
  const { sent } = await show(plan)
  const leave = () => sent.at(-1)!.answers!.leave
  await go('All outfits')
  const loose = ['Not from a mod30 outfits', 'Enabled']
  expect(shelf()).toEqual([['Robes3 outfits', 'Enabled'], loose])
  await press('Robes3 outfits')
  await flip('Coat')
  expect(leave()).toEqual(['m\\Coat'])
  // It stays in its place, so that one press takes it back.
  const open = (coat: string, cape = 'Enabled') => [
    ...[['Cape', cape], ['Coat', coat], ['Robe', cape], loose],
  ]
  expect(shelf()).toEqual([['Robes2 of 3 enabled', 'Enabled'], ...open('Disabled')])
  await flip('Robes')
  expect(leave()).toEqual(['m\\Cape', 'm\\Coat', 'm\\Robe'])
  const none = ['Robes0 of 3 enabled', 'Disabled']
  expect(shelf()).toEqual([none, ...open('Disabled', 'Disabled')])
  expect(await lines('Disabled')).toEqual([
    ['Cape', 'Robes', 'Disabled'],
    ['Coat', 'Robes', 'Disabled'],
    ['Robe', 'Robes', 'Disabled'],
  ])
  // A double click is only one.
  await flip('Coat', 2)
  expect(leave()).toHaveLength(3)
  await flip('Coat')
  expect(leave()).toEqual(['m\\Cape', 'm\\Robe'])
  expect((await lines('Disabled')).map(([name]) => name)).toEqual(['Cape', 'Robe'])
  await go('All outfits')
  await flip('Robes')
  await flip('Robes')
  expect(leave()).toEqual([])
  await go('Women')
  expect(text('.at-bench nav')).not.toContain('Disabled')
})

test('the search shows what it finds in all mods, and the program can write a mesh in another way', async () => {
  const names = Array.from({ length: 130 }, (_, i) => `Boots ${i}`)
  const pieces = names.map((set, i) => ({
    ...{ set, mesh: 'm\\' + set, mod: i < 10 ? 'Shoes' : 'Travel', body: '3BA' },
  }))
  const left = [{ mesh: 'M\\COAT', sets: ['Coat 3BA', 'Coat BHUNP'], mod: 'Shoes', bare: false }]
  const saved = { bodies: [], presets: [], leave: ['m\\coat'] }
  const { sent } = await show({ ...PLAN, needed: true, pieces, left, saved })
  await wait()
  await go('All outfits')
  const [shoes, travel] = [
    ['Shoes10 of 11 enabled', 'Enabled'],
    ['Travel120 outfits', 'Enabled'],
  ]
  expect(shelf()).toEqual([shoes, travel])
  await type(labelled('Find outfits'), 'coat')
  expect(shelf()).toEqual([shoes, ['Coat 3BA', 'Disabled']])
  await flip('Coat 3BA')
  expect(sent.at(-1)!.answers!.leave).toEqual([])
  // The whole mod if it has this name, and never too many lines at once.
  await type(labelled('Find outfits'), 'travel')
  expect(shelf()).toHaveLength(101)
  expect(text('.at-pane')).toContain('20 more. Search to find them.')
  await press('Travel120 outfits')
  expect(shelf()).toEqual([travel])
  await type(labelled('Find outfits'), 'nothing')
  expect(text('.at-pane')).toContain('No matches.')
})

test('shoes with "HDT" for their heels are not called physics', async () => {
  const sets = ['Boots (HDT Hi-Heels)', 'Boots (NiOverride)']
  const boots = { mesh: 'boots', chosen: sets[1]!, sets, from: {}, shapes: {} }
  const automatic = { name: sets[1]!, why: null }
  const versions = ['HDT Hi-Heels', 'NiOverride']
  await show({ ...PLAN, choices: [{ ...boots, automatic, versions }] })
  await go('Versions')
  await press('Version of Boots: Automatic: NiOverride')
  expect(text('.at-pane')).toContain('HDT Hi-Heels')
  expect(text('.at-pane')).not.toContain('Physics')
})

test('an outfit that Atrium fitted without BodySlide files has a name, and can be disabled', async () => {
  const mesh = 'meshes\\harvest\\HarvestDress'
  const one = { set: 'harvest\\HarvestDress', mesh, mod: 'Harvest', body: '3BA', fitted: true }
  const through = [{ set: one.set, mesh, size: 90, where: 'hips' as const }]
  await show({ ...PLAN, pieces: [one] })
  const [, ...all] = await lines('All outfits')
  const name = 'Harvest Dress'
  expect(all).toEqual([[name, 'Up to date. Fitted without BodySlide files', 'Enabled']])
  await show({ ...PLAN, guessed: [], pieces: [one], through }, false)
  expect(await lines('Poor fit')).toEqual([[name, 'Harvest. An area like a hand at the hips']])
  await show({ ...PLAN, guessed: [], pieces: [one], through: [{ ...through[0], size: 0 }] }, false)
  const [, [, closed]] = await lines('All outfits')
  expect(closed).toBe('Up to date. Fitted without BodySlide files. A gap at the hips was closed')
  const { sent } = await show({ ...PLAN, pieces: [one] }, false)
  await go('All outfits')
  await flip(name)
  expect(sent.at(-1)!.answers!.leave).toEqual([mesh])
})

test('an outfit for another body says so', async () => {
  const mesh = 'meshes\\harbor\\SailorDress'
  const one = { set: 'Sailor Dress BHUNP', mesh, mod: 'Harbor', body: '3BA', via: 'BHUNP' }
  const other = { set: 'Tunic', mesh: 'meshes\\tunic', mod: 'Harbor', body: '3BA' }
  await show({ ...PLAN, guessed: [], pieces: [one, other] })
  const [, ...all] = await lines('All outfits')
  expect(all.map(([, more]) => more)).toEqual([
    'Up to date. Made for BHUNP, fitted to your body',
    'Up to date',
  ])
  await show({ ...PLAN, guessed: [], pieces: [{ ...one, why: 'new' as const }, other] }, false)
  expect((await lines('All outfits'))[1]![1]).toBe('To build. New since the last build')
})

test('an outfit is found by its name in the game', async () => {
  const piece = (set: string) => {
    return { set, mesh: `Meshes\\${set}`, mod: 'Robes', body: '3BA' }
  }
  const pieces = [piece('Tunic'), piece('CT77 Ebony Mail')]
  const plan = { ...PLAN, guessed: [], pieces, noFiles: ['meshes\\odd_1.nif'] }
  const called = {
    'meshes\\tunic': { name: 'Fine Clothes', people: 0 },
    'meshes\\ct77 ebony mail': { name: 'Ebony Mail', people: 1 },
    'meshes\\odd': { name: 'Odd Hat', people: 0 },
  }
  await show(plan, true, called)
  const [, ...all] = await lines('All outfits')
  expect(all.map((one) => one.slice(0, 2))).toEqual([
    // Its own name says it already.
    ['CT77 Ebony Mail', 'Up to date. Worn by 1 person'],
    ['Tunic', 'In the game: Fine Clothes. Up to date. Nobody wears it'],
  ])
  // Without the names all else is there.
  await show(plan, false)
  const [, , tunic] = await lines('All outfits')
  expect(tunic!.slice(0, 2)).toEqual(['Tunic', 'Up to date'])
})

test('outfits can be looked at by their type, and say for whom they are', async () => {
  const piece = (set: string, mod: string) => ({ set, mesh: `Meshes\\${set}`, mod, body: '3BA' })
  const pieces = [piece('Apron', 'Work'), piece('Plate', 'Steel'), piece('Mail', 'Work')]
  const called: Record<string, Worn> = {
    'meshes\\apron': {
      ...{ name: 'Apron', kind: ['Simple clothes', 'Cook'] },
      ...{ for: 'Only for cooks', people: 6 },
    },
    'meshes\\plate': { name: 'Plate', kind: ['Heavy armor', 'Steel'], people: 42 },
  }
  // The rest is what a search finds, so that there is a field for one.
  const noFiles = Array.from({ length: 30 }, (_, i) => `meshes\\ring${i}`)
  await show({ ...PLAN, guessed: [], pieces, noFiles }, true, called)
  await go('All outfits')
  const groups = () =>
    [...document.querySelectorAll('.bymod > li > .at-link > .t-strong')].map(
      (one) => one.textContent,
    )
  expect(groups()).toEqual(['Steel', 'Work'])
  const by = labelled('Group outfits') as unknown as HTMLSelectElement
  await act(async () => {
    by.value = 'type'
    by.dispatchEvent(new Event('change', { bubbles: true }))
  })
  expect(groups()).toEqual(['Heavy armor', 'Simple clothes', 'Other'])
  // A type is only a way to look at them, so it has no switch of its own.
  expect(document.querySelector('.bymod > li > [role=switch]')).toBeNull()
  await type(labelled('Find outfits'), 'cooks')
  expect(shelf().slice(1)).toEqual([
    ['Apron', 'Work. Cook. Only for cooks. Up to date. Worn by 6 people', 'Enabled'],
  ])
  await type(labelled('Find outfits'), 'heavy steel')
  expect(
    shelf()
      .slice(1)
      .map(([name]) => name),
  ).toEqual(['Plate'])
  await press('Worn by 42 people')
  expect(text('.at-bench .t-title')).toBe('NPC clothing')
  await until(() => text('.at-logbar h2') === 'All clothes')
  expect(labelled<HTMLInputElement>('Find clothes or a mod').value).toBe('Plate')
})

test('a shape says its type, as NPC looks does', async () => {
  const kinds = { Mine: 'Athletic · Toned' }
  await show({ ...PLAN, builds: [{ ...PLAN.builds[0]!, kinds }] })
  expect(labelled('Shape for 3BA').textContent).toContain('MineAthletic · Toned')
})

test('outfit 2 comes before outfit 10', async () => {
  const piece = (set: string) => ({ set, mesh: `Meshes\\${set}`, mod: 'Robes', body: '3BA' })
  const pieces = [piece('Robe 10'), piece('Robe 2')].map((one) => {
    return { ...one, parts: { hood: 'Hood' } }
  })
  await show({ ...PLAN, guessed: [], pieces })
  const names = async (page: string) => (await lines(page)).map(([name]) => name)
  expect((await names('All outfits')).slice(1)).toEqual(['Robe 2', 'Robe 10'])
  expect(await names('Parts')).toEqual(['Robe 2', 'Robe 10'])
})

test('clothes of the game have their names from there, and say for whom they are', async () => {
  const piece = (file: string, body: string) => ({
    ...{ set: `armor\\${file}`, mesh: `meshes\\armor\\${file}`, mod: 'Skyrim' },
    ...{ body, fitted: true },
  })
  const pieces = [
    piece('iron\\f\\cuirass', '3BA'),
    piece('iron\\m\\cuirass', 'HIMBO'),
    piece('scout\\m\\cuirass', 'HIMBO'),
  ]
  const installed = [['3BA'], ['HIMBO']]
  const plan = { ...PLAN, installed, guessed: [], pieces }
  const called = {
    'meshes\\armor\\iron\\f\\cuirass': { name: 'Iron Armor', people: 3 },
    'meshes\\armor\\iron\\m\\cuirass': { name: 'Iron Armor', people: 1200 },
  }
  await show(plan, true, called)
  const [, ...all] = await lines('All outfits')
  const fine = 'Up to date. Fitted without BodySlide files'
  expect(all.map((one) => one.slice(0, 2))).toEqual([
    ['Iron Armor', `For women. ${fine}. Worn by 3 people`],
    ['Iron Armor', `For men. ${fine}. Worn by 1,200 people`],
    // The file only says what it is, and its folder says more.
    ['Scout Cuirass', fine],
  ])
  await go('Men')
  expect(text('.at-pane')).toContain('2 of them are from Skyrim itself.')
})

test('each outfit says in one sentence how it is, and why a build is needed', async () => {
  const piece = (set: string, why?: Why, part?: Part) => ({
    ...{ set, mesh: `Meshes\\${set}`, mod: 'Robes', body: '3BA' },
    ...(why && { why }),
    ...(part && { part }),
  })
  const pieces = [
    piece('Coat', 'new'),
    piece('Fur', 'changed', 'boots'),
    piece('Iron', undefined, 'boots'),
    piece('Silk'),
    piece('Wool'),
    piece('Boots', 'new'),
    piece('Plain'),
  ]
  const plan: Outfits = {
    ...PLAN,
    ...{ needed: true, pieces, hidden: { 'meshes\\iron': 'Old Boots 1.0' } },
    builds: [{ ...PLAN.builds[0]!, sets: 7, changed: 3 }],
    causes: [{ why: 'Robes is missing files.', fix: '', mod: 'Robes', sets: ['Silk'] }],
    failed: [{ set: 'Silk', why: null }],
    guessed: [{ set: 'Wool', why: 'its shape cannot change', mesh: 'meshes\\wool' }],
    noFiles: [...PLAN.noFiles!, ...Array.from({ length: 30 }, (_, i) => `meshes\\ring${i}`)],
  }
  await show(plan)
  await wait()
  expect(status()).toBe('3 of 7 outfits to build: 2 new, 1 changed.')
  await go('All outfits')
  const [boots, coat, fur, iron, silk, wool] = [
    ['Boots', 'To build. New since the last build', 'Enabled'],
    ['Coat', 'To build. New since the last build', 'Enabled'],
    ['Fur', 'To build. Changed since the last build', 'Enabled'],
    ['Iron', 'Overridden by Old Boots 1.0', 'Enabled'],
    ['Silk', 'Failed. Robes is missing files.', 'Enabled'],
    ['Wool', 'Its shape cannot change', 'Enabled'],
  ]
  const plain = ['Plain', 'Up to date', 'Enabled']
  const all = [boots, coat, fur, iron, plain, silk, wool]
  expect(shelf().slice(1)).toEqual(all)
  // Each word has to be somewhere: in the name, the mod, the kind, or how it is.
  const find = async (text: string) => {
    await type(labelled('Find outfits'), text)
    return document.querySelector('[aria-label="All outfits"]') ? shelf().slice(1) : []
  }
  expect(await find('robes new')).toEqual([boots, coat])
  expect(await find('boots')).toEqual([boots, fur, iron])
  expect(await find('failed')).toEqual([silk])
  expect(await find('failed new')).toEqual([])
  // Here are also those that nothing can be built for.
  expect(await find('gaps')).toEqual([
    ['Cape UNP', 'No version for your body, so it may show gaps'],
  ])
  const ignores = 'No BodySlide files, so it ignores your shape'
  await find('old ignores')
  expect(shelf()).toEqual([['Old Robes 1.02 outfits'], ['One', ignores], ['Two', ignores]])

  expect(await lines('Overridden')).toEqual([['Iron', 'Overridden by Old Boots 1.0']])
  await press('Open Conflicts')
  expect(document.querySelector('nav [href="#conflicts"]')!.ariaCurrent).toBe('page')
  expect(document.querySelector('.at-bench')).toBeNull()

  // One reason for all of them needs no numbers.
  const shape = pieces.map(({ why: _, ...one }) => ({ ...one, why: 'shape' as const }))
  const builds = [{ ...PLAN.builds[0]!, sets: 7, changed: 7 }]
  await show({ ...plan, builds, pieces: shape }, false)
  expect(status()).toBe('7 outfits to build. The shape changed.')
  // Before the first build, there is nothing to say about it.
  const first = pieces.map((one) => ({ ...one, why: 'new' as const }))
  await show({ ...plan, builds, pieces: first, failed: [], causes: [] }, false)
  expect(status()).toBe('7 outfits to build.')
})

test('the body has no switch, and Undo changes takes a choice back', async () => {
  const body = 'meshes\\actors\\character\\character assets\\femalebody'
  const pieces = ['One', 'Two', '3BA Body'].map((set, i) => ({
    ...{ set, mesh: i < 2 ? set : body, mod: i ? 'Mine' : '3BA', body: '3BA' },
  }))
  const { sent } = await show({ ...PLAN, pieces })
  await go('All outfits')
  await press('Mine2 outfits')
  const [mine, one, two] = [
    ['Mine2 outfits', 'Enabled'],
    ['3BA Body', 'Body mesh. Up to date'],
    ['Two', 'Up to date', 'Enabled'],
  ]
  expect(shelf()).toEqual([['3BA1 outfit', 'Enabled'], mine, one, two])
  labelled('Mine').focus()
  // A whole mod goes without its body.
  await flip('Mine')
  expect(sent.at(-1)!.answers!.leave).toEqual(['Two'])
  expect(document.activeElement!.getAttribute('aria-label')).toBe('Mine')
  await press('Undo changes')
  expect(shelf()[1]).toEqual(mine)
  expect(button('Undo changes')).toBeUndefined()
})

test('rules in General choose between versions, and only one side of each counts', async () => {
  const types = { physics: 12, skimpy: 1, heels: 0 }
  const { sent } = await show({ ...PLAN, types })
  await go('General')
  expect(text('.at-logbar h2')).toBe('General')
  expect(
    [...document.querySelectorAll('.at-pane .part header')].map((one) => one.textContent),
  ).toEqual([
    'Physics12 outfits come with and without physics.',
    'Coverage1 outfit comes in a regular and a skimpy version.',
    'HeelsNone of your outfits comes with and without heels. This applies to mods you add later.',
  ])
  expect(labelled('Physics').textContent).toContain(
    'Prefers physics, since Faster HDT-SMP is installed',
  )
  expect(['Physics', 'Coverage', 'Heels'].map(chosen)).toEqual(Array(3).fill('Automatic'))
  expect(document.querySelector('.ln.own')).toBeNull()
  await choose('Physics', 'Without physics')
  await choose('Heels', 'With heels')
  expect(sent.at(-1)!.answers!.prefer).toEqual(['no-physics', 'heels'])
  await choose('Physics', 'With physics')
  expect(sent.at(-1)!.answers!.prefer).toEqual(['heels', 'physics'])
  expect(['Physics', 'Coverage', 'Heels'].map(chosen)).toEqual([
    ...['With physics', 'Automatic', 'With heels'],
  ])
  expect(document.querySelector('.ln.own')!.textContent).toBe('General')
  await choose('Physics', 'Automatic')
  await choose('Heels', 'Automatic')
  expect(sent.at(-1)!.answers!.prefer).toEqual([])
  expect(button('Undo changes')).toBeUndefined()
  // Without the mod for it, nothing with physics moves.
  await show({ ...PLAN, fsmp: false }, false)
  await go('General')
  expect(labelled('Physics').textContent).toContain('Will not move, since Faster HDT-SMP is not')
})

test('what was disabled before can come back, and a body that is gone cannot', async () => {
  const body = 'meshes\\actors\\character\\character assets\\femalebody'
  const guessed = [{ set: 'Cape', mesh: 'cape', why: 'Its name is odd' }]
  await show({
    ...PLAN,
    guessed,
    pieces: [{ set: 'One', mesh: 'One', mod: null, body: '3BA' }],
    left: [
      { mesh: body, sets: ['3BA Body'], mod: null, bare: false },
      { mesh: 'Boots', sets: ['Boots'], mod: 'Shoes', bare: true, part: 'boots' },
    ],
    saved: { bodies: ['Gone'], presets: [], leave: [body, 'Boots'] },
  })
  expect(await lines('Disabled')).toEqual([
    ['3BA Body', 'Body mesh', 'Disabled'],
    ['Boots', 'Shoes. Invisible in the game while disabled', 'Disabled'],
  ])
  // The choices are those of the last build, without the body that no mod brings any more.
  await wait()
  expect(button('Undo changes')).toBeUndefined()
  // What the program says about something stays beside it.
  await go('Manual review')
  await flip('Cape')
  expect(text('.at-pane li')).toBe('CapeIts name is oddDisabled')
  // What is back is not invisible any more.
  await go('Disabled')
  await flip('Boots')
  const boots = [...document.querySelectorAll('.at-pane li')].find((one) =>
    one.textContent!.startsWith('Boots'),
  )
  expect(boots!.textContent).toBe('BootsShoesEnabled')
})

test('a choice that is not there any more counts as automatic', async () => {
  const automatic = { name: 'Mine', why: null }
  const build = { ...PLAN.builds[0]!, automatic }
  await show({ ...PLAN, builds: [build] })
  await choose('Shape for 3BA', 'Other')
  expect(chosen('Shape for 3BA')).toBe('Other')
  // UBE is no choice beside another body, and still has a page.
  const ube = { ...of('UBE', 'Wide'), sets: 3 }
  await show({ ...PLAN, builds: [{ ...build, presets: ['Mine'] }, ube] }, false)
  expect(chosen('Shape for 3BA')).toBe('Automatic')
  await go('UBE')
  expect(text('.at-pane .part')).toContain('3 outfits')
  expect(text('.at-pane .part')).toContain('Only its own races use this body.')
  expect(chosen('Shape for UBE')).toBe('Automatic')
})

/** Not a body, only round posts for its trunk, a leg and an arm. */
const posts = (hips: number): Form => {
  const post = (top: number, x: number, wide: number) =>
    Array.from({ length: 12 }, (_, i): Ring => [
      top - i * 25,
      x,
      0,
      ...Array<number>(16).fill(wide),
    ])
  return [post(800, 0, hips), post(500, 60, 40), post(750, 170, 30)]
}

test('a measured shape is on the body, which can be turned around', async () => {
  const { getContext, toDataURL } = HTMLCanvasElement.prototype
  // Nothing here can draw, so this only keeps how much of the picture would not be empty.
  let much = 0
  const paper = {
    createImageData: (x: number, y: number) => ({ data: new Uint8ClampedArray(x * y * 4) }),
    putImageData: ({ data }: ImageData) => (much = data.filter((one) => one).length),
  }
  Object.assign(HTMLCanvasElement.prototype, {
    getContext: (kind: string) => (kind === '2d' ? paper : null),
    toDataURL: () => `data:,${much}`,
  })
  const sizes = { Mine: 0, Other: 5 }
  // Two bodies can have a shape with one name.
  const builds = [
    { ...of('3BA', 'Mine', 'Other'), sizes },
    { ...of('HIMBO', 'Mine', 'Other'), sizes },
  ]
  // The body of women is there as it is, and that of men cannot be covered.
  const asked: string[] = []
  figure = ([body, name], turns) => {
    if (turns) asked.push(name)
    if (!name.startsWith('Mine')) return {}
    if (body === 'HIMBO') return { form: posts(260) }
    return turns ? { model: ['', '', ''] } : { picture: '/4D/gP+A' }
  }
  try {
    await show({ ...PLAN, builds })
    const tile = (label: string, name: string) =>
      [...labelled(label).querySelectorAll('.tile')].find(
        (one) => one.querySelector('.name')!.textContent === name,
      )!
    const image = (at: Element) => at.querySelector('img')?.getAttribute('src')
    await until(() => image(tile('Shape for 3BA', 'Mine')))
    const hers = image(tile('Shape for 3BA', 'Mine'))
    // One that cannot be seen keeps its sign.
    expect(tile('Shape for 3BA', 'Other').querySelector('.figure')).not.toBeNull()
    // Automatic shows the one that it picks.
    expect(image(tile('Shape for 3BA', 'Automatic'))).toBe(hers)
    expect(document.querySelectorAll('.at-bench [aria-label^="Turn "]')).toHaveLength(2)
    await go('Men')
    await until(() => image(tile('Shape for HIMBO', 'Mine')))
    expect(image(tile('Shape for HIMBO', 'Mine'))).not.toBe(hers)
    await go('Women')
    expect(image(tile('Shape for 3BA', 'Mine'))).toBe(hers)
    await press('Turn Mine around')
    await until(() => text('.turned [role=status]').startsWith('This computer cannot'))
    expect(image(query('.turned'))).toBe(hers)
    // As BodySlide shows it, and on others.
    expect(chosen('Weight')).toBe('Heavy')
    await choose('Weight', 'Slim')
    await until(() => asked.length === 2)
    expect(asked).toEqual(['Mine\t100', 'Mine\t0'])
    // To look at one is not to choose it.
    expect(chosen('Shape for 3BA')).toBe('Automatic')
  } finally {
    figure = () => ({})
    Object.assign(HTMLCanvasElement.prototype, { getContext, toDataURL })
  }
})

test('an outfit to build can be seen as it will be, in the shape that is chosen', async () => {
  // There is no 3D in this test.
  const { getContext } = HTMLCanvasElement.prototype
  HTMLCanvasElement.prototype.getContext = () => null
  const pieces: Outfits['pieces'] = [
    { set: 'Robe', mesh: 'meshes\\+robe', mod: null, body: '3BA', why: 'shape' },
    { set: 'Coat', mesh: 'meshes\\+coat', mod: null, body: '3BA' },
    // Its mod has no mesh that is finished.
    { set: 'Hat', mesh: 'meshes\\hat', mod: null, body: '3BA', why: 'new', shape: 'Hat.nif' },
  ]
  const { sent } = await show({ ...PLAN, pieces })
  await choose('Shape for 3BA', 'Other')
  await go('All outfits')
  const shut = () =>
    act(async () => document.querySelector<HTMLElement>('.turned footer button')!.click())
  const turn = async (name: string, says = 'It is old') => {
    await until(() => button(`Turn ${name} around`))
    await press(`Turn ${name} around`)
    await until(() => text('.turned [role=status]').startsWith(says))
  }
  await turn('Robe')
  expect(chosen('When')).toBe('Now')
  await choose('When', 'After the build')
  await until(() => text('.turned [role=status]').startsWith('It is new'))
  expect(sent.at(-1)).toMatchObject({ type: 'outfitModel', answers: { presets: ['3BA=Other'] } })
  // Both stay, so that somebody can go from one to the other at once.
  const asked = sent.length
  await choose('When', 'Now')
  expect(text('.turned [role=status]')).toMatch(/^It is old/)
  expect(document.querySelectorAll('.turned canvas:not([hidden])')).toHaveLength(1)
  expect(sent).toHaveLength(asked)
  await shut()
  // Nothing changes for this one.
  await turn('Coat')
  expect(document.querySelector('.turned .tiles')).toBeNull()
  await shut()
  // There is no other for this one, so it is at once as it will be.
  await turn('Hat', 'It is new')
  expect(query('.turned img').getAttribute('src')).toBe('data:,meshes\\hat Hat>Hat.nif')
  expect(document.querySelector('.turned .tiles')).toBeNull()
  await shut()
  HTMLCanvasElement.prototype.getContext = getContext
})

test('UBE has its own signs, and its body is no clothing', async () => {
  const builds = [of('3BA', 'Mine'), of('UBE', 'Hers'), of('UBE (men)', 'His')].map((build) => ({
    ...build,
    sizes: { [build.preset]: 5 },
  }))
  const skin = 'meshes\\!UBE\\Body\\'
  const pieces = [
    { set: 'Robe', mesh: 'meshes\\robe', mod: null, body: '3BA' },
    { set: 'UBE Body', mesh: skin + 'femalebody_tangent', mod: null, body: 'UBE' },
    { set: 'UBE Coat', mesh: 'meshes\\!UBE\\coat', mod: null, body: 'UBE' },
    { set: 'UBE Body Male', mesh: skin + 'malebody_tangent', mod: null, body: 'UBE (men)' },
  ]
  const none = { failed: [], causes: [], unknownBodies: [], twice: [], unreadable: [] }
  await show({
    ...PLAN,
    ...none,
    installed: [['3BA'], []],
    automatic: [null, null],
    builds,
    pieces,
  })
  const signs = () =>
    ['.ln[aria-current=true]', '.at-pane .figure'].map(
      (place) => document.querySelector(place + ' svg')!.innerHTML,
    )
  const [woman] = signs()
  for (const [name, title, isWoman] of [
    ['Women', '1 outfit', true],
    ['UBE', '1 outfit', true],
    ['UBE (men)', 'Body only', false],
  ] as const) {
    await go(name)
    expect(text('.at-pane .part')).toContain(title)
    expect(signs().map((sign) => sign === woman)).toEqual([isWoman, isWoman])
  }
  expect(text('.at-pane')).toContain('None of your mods has outfits for UBE (men). ')
  expect(text('.at-pane')).toContain('Up to date.')
  await go('All outfits')
  // With only one group, it is open.
  expect(shelf()).toEqual([
    ['Not from a mod4 outfits', 'Enabled'],
    ['Robe', 'Up to date', 'Enabled'],
    ['UBE Body', 'Body mesh. Up to date'],
    ['UBE Body Male', 'Body mesh. Up to date'],
    ['UBE Coat', 'Up to date', 'Enabled'],
  ])
})

test('a page only says what is true if the clothes are disabled', async () => {
  const pieces = [{ set: '3BA Body', mesh: 'a\\character assets\\b', mod: null, body: '3BA' }]
  const left = [{ mesh: 'coat', sets: ['Coat'], mod: 'Coats', bare: false }]
  const plan = { ...PLAN, needed: true, failed: [], causes: [], pieces, left }
  await show({ ...plan, builds: [of('3BA', 'Mine')] })
  // It cannot tell for which body something changed.
  expect(text('.at-pane .part')).toBe('Body onlyNo other outfits are enabled for 3BA.')
  expect(status()).toBe('The last build is out of date.')
  // Also the body can be disabled, by a list that somebody shared.
  await show({ ...plan, builds: [], pieces: [] }, false)
  expect(text('.at-pane .part')).toBe('Nothing to buildAll outfits for 3BA are disabled.')
})

test('what is left of the last build can go, also without a body', async () => {
  const none = { failed: [], causes: [], unknownBodies: [], twice: [], unreadable: [] }
  await show({ ...PLAN, ...none, needed: true, installed: [[], []], automatic: [], builds: [] })
  expect(status()).toBe('The last build left outfits that are no longer needed.')
  expect(button('Remove old outfits')).toBeDefined()
})

test('nothing is said about others if there are none', async () => {
  const body = 'meshes\\!UBE\\Body\\femalebody_tangent'
  const failed = [{ set: 'UBE Body', why: 'Unable to load input nif' }]
  const pieces = [{ set: 'UBE Body', mesh: body, mod: null, body: 'UBE' }]
  const plan = { ...PLAN, installed: [[], []], automatic: [], choices: [], left: [] }
  const ube = { ...of('UBE', 'Hers'), sets: 1 }
  await show({ ...plan, builds: [ube], failed, pieces } as Outfits)
  expect(text('.at-pane .part')).toContain('races use this body. 1 failed.')
  // An old choice can disable the only body.
  const left = [{ mesh: body, sets: ['UBE Body'], mod: null, bare: false }]
  await show(
    { ...plan, builds: [], failed: [], causes: [], unknownBodies: [], left } as Outfits,
    false,
  )
  expect(text('.at-pane')).toContain('The body mesh is disabled. Enable it,')
  await go('Failed')
  expect(text('.at-pane p')).toBe('These outfits could not be built.')
})

test('choices that the program fails with can be taken back', async () => {
  await show(PLAN)
  await choose('Shape for 3BA', 'Other')
  expect(button('Reset choices')).toBeUndefined()
  const { sent } = await show('It broke.', false)
  expect(status()).toBe('It broke.')
  await press('Reset choices')
  await wait()
  expect(sent.at(-1)!.answers).toEqual({ bodies: [], presets: [] })
  expect(button('Reset choices')).toBeUndefined()
  expect(button('Try again')).toBeDefined()
})

test('one answer is enough for all outfits of a mod with the same versions', async () => {
  const choices = ['Iron', 'Steel'].map((name) => {
    const sets = [name, name + ' (HDT)']
    const from = Object.fromEntries(sets.map((set) => [set, 'Knights']))
    return {
      ...{ mesh: name, chosen: name, automatic: { name, why: null }, sets, from },
      versions: ['', '(HDT)'],
    }
  })
  const { sent } = await show({ ...PLAN, choices })
  await go('Versions')
  expect(text('.ln[aria-current=true] i')).toBe('2')
  const all = 'Versions of Knights'
  await press(`${all}: Automatic`)
  const names = [...labelled(all).querySelectorAll('.name')].map((one) => one.textContent)
  expect(names).toEqual(['Automatic', 'Standard', 'Physics (HDT)'])
  await choose(all, 'Physics (HDT)')
  expect(sent.at(-1)!.answers!.sets).toEqual(['Iron (HDT)', 'Steel (HDT)'])
  await press('Version of Iron: Physics (HDT)')
  await choose('Version of Iron', 'Standard')
  expect(sent.at(-1)!.answers!.sets).toEqual(['Steel (HDT)', 'Iron'])
  // None of them is chosen for all.
  expect(labelled(`${all}: Mixed`)).not.toBeNull()
  expect(chosen(all)).toBeUndefined()
  await choose(all, 'Automatic')
  expect(sent.at(-1)!.answers!.sets).toEqual([])
})

test('two kinds of versions of one mod can be told apart, and those without physics', async () => {
  const kinds = { Iron: ['', '(No Physics)'], Silk: ['', '(HDT) (Short)'] }
  const choices = Object.entries(kinds).flatMap(([kind, versions]) =>
    ['Boots', 'Coat'].map((part) => {
      const sets = versions.map((version) => `${kind} ${part} ${version}`.trim())
      const from = Object.fromEntries(sets.map((set) => [set, 'Knights']))
      const automatic = { name: sets[0]!, why: null }
      return { mesh: kind + part, chosen: sets[0]!, automatic, sets, from, versions }
    }),
  )
  await show({ ...PLAN, choices })
  await go('Versions')
  const short = 'Physics (HDT Short)'
  const all = [...document.querySelectorAll('.at-pane .results li .t-body')]
  expect(all.slice(0, 2).map((one) => one.textContent)).toEqual([
    'Knights: Standard or No Physics',
    `Knights: Standard or ${short}`,
  ])
  expect(labelled(`Versions of Knights: Standard or ${short}: Automatic`)).not.toBeNull()
})

test('what was not built stands with its reason, and what to do', async () => {
  const sets = Array.from({ length: 120 }, (_, i) => `Coat ${i}`)
  const failed = sets.map((set) => ({ set, why: 'Unable to load input nif' }))
  const pieces = sets.map((set) => ({ set, mesh: set, mod: null, body: '3BA' }))
  const why = 'Coats 1.0 is missing BodySlide files.'
  const causes = [{ why, fix: 'Reinstall it.', mod: 'Coats 1.0', sets }]
  await show({ ...PLAN, unknownBodies: [], unreadable: [], failed, causes, pieces })
  expect(text('.at-pane .part')).toContain('120 failed, the rest are up to date.')
  await go('Failed')
  expect(text('.ln[aria-current=true]')).toContain('121')
  expect(text('.at-pane .part header')).toBe(why + 'Reinstall it.')
  expect(labelled(why).querySelectorAll('li')).toHaveLength(100)
  expect(text('.at-pane .part')).toContain('20 more.')
  expect((await lines('Failed')).map(([name]) => name)).toEqual(['Twin'])
})

test('a long list of shapes has a search', async () => {
  const presets = Array.from({ length: 30 }, (_, i) => `Shape ${i}`)
  const pairs = { 'Shape 2': 'Shape 2 (Outfit)' }
  const builds = [{ ...PLAN.builds[0]!, preset: 'Shape 1', presets, pairs }]
  await show({ ...PLAN, builds })
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(24)
  await press('Show more (7)')
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(31)
  expect(button('Show more (7)')).toBeUndefined()
  await type(labelled('Find a shape'), 'shape 2')
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(11)
  await type(labelled('Find a shape'), '(outfit)')
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(1)
  expect(text('[aria-label="Shape for 3BA"]')).toContain('Clothes get Shape 2 (Outfit)')
  await type(labelled('Find a shape'), 'nothing')
  expect(text('.at-pane')).toContain('Nothing has this name.')
})

test.each([
  ['Shapes are applied in the game', []],
  ['No preset fits this body', [{ set: '3BA', why: 'no preset fits this body' }]],
])('without a shape to choose, it says: %s', async (says, guessed) => {
  const builds = [{ ...PLAN.builds[0]!, preset: 'Plain body', presets: ['Plain body'] }]
  await show({ ...PLAN, builds, guessed })
  expect(text('.at-pane')).toContain(says)
  expect(document.querySelector('[aria-label="Shape for 3BA"]')).toBeNull()
})

test('a shape for one person is in NPC looks, one press away', async () => {
  await show(PLAN)
  expect(text('.at-pane')).toContain('Only for your character?')
  await press('Open NPC looks')
  expect(text('.at-bench .t-title')).toBe('NPC looks')
})

test('nothing else changes the game folder during a build, which can be stopped', async () => {
  const { stopped, answer } = await show({ ...PLAN, needed: true })
  await press(build()!.textContent!)
  await until(() => button('Stop'))
  expect(status()).toBe('Building outfits. You can close this window.')
  expect(document.querySelectorAll('.at-bench [role=progressbar]')).toHaveLength(1)
  expect(labelled('Shape for 3BA').querySelectorAll('button:not(:disabled)')).toHaveLength(0)
  expect(build()).toBeUndefined()
  // The second press of a double click on Build lands here.
  await act(async () =>
    button('Stop')!.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 2 })),
  )
  expect(stopped()).toBe(0)
  await press('Stop')
  expect(stopped()).toBe(1)
  await wait()
  expect(document.querySelector('.at-note')).toBeNull()
  expect(build()).toBeDefined()
  await press(build()!.textContent!)
  await until(() => button('Stop'))
  await answer({
    ...PLAN,
    needed: true,
    builds: [{ ...of('3BA', 'Mine'), changed: 1 }],
    bodySlide: 1,
  })
  // The desktop asks now, and nobody gave an answer yet.
  await until(() => status().includes('BodySlide'))
  expect(status()).toBe('Building 1 outfit with BodySlide. You can close this window.')
  await answer({ code: 'OUTFITS', message: 'There is no space left.' })
  await wait()
  expect(text('.at-note')).toContain('Can’t build outfitsThere is no space left.')
})

test('without files for BodySlide, there is nothing to press', async () => {
  await show('No mod of this profile has files for BodySlide, so there is nothing to build.')
  expect(status()).toContain('so there is nothing to build.')
  expect(news()).toBeNull()
  // Asking again would not help, but a mod does.
  expect(button('Try again')).toBeUndefined()
  expect(button('Browse mods')).toBeDefined()
})
