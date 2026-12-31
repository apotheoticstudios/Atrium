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
  expect(status()).toBe('2 outfits have to be built.')
  expect(text('.at-bench nav')).toContain('Women')
  expect(text('.at-bench nav')).toContain('3BA')
  expect(chosen('Shape for 3BA')).toBe('Automatic')
  expect(news()).not.toBeNull()
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('The outfits fit your body2 outfits built.')
  expect([read(IRON), read(SILK)]).toEqual(['Mine: iron', 'Mine: silk'])
  await until(() => status() === '2 outfits are up to date.')
  expect(status()).toBe('2 outfits are up to date.')
  expect(build()).toBeUndefined()
  expect(news()).toBeNull()

  // Another shape builds again, in place of the last mod, and the choice is still there later.
  await choose('Shape for 3BA', 'Other')
  await until(() => build())
  await press(build()!.textContent!)
  await until(() => read(IRON) === 'Other: iron')
  await mount()
  await builder()
  await until(() => !status().startsWith('Looking'))
  expect(chosen('Shape for 3BA')).toBe('Other')
  expect((await profile()).rows).toHaveLength(3)
})

test('changes of the profile are deployed first', async () => {
  await open()
  await choose('Shape for 3BA', 'Mine')
  await until(() => build() && !status().startsWith('Looking'))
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
  await until(() => build() && !status().startsWith('Looking'))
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
  await until(() => status() === '1 outfit has to be built.')
  expect(status()).toBe('1 outfit has to be built.')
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
  await until(() => !status().startsWith('Looking'))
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
  await until(() => build() && !status().startsWith('Looking'))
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
  await until(() => button('Remove them'))
  await press('Remove them')
  await until(() => read(IRON) === 'iron')
  expect(existsSync(data(SILK))).toBe(false)
  await until(() => status() === 'There is nothing to build.')
  expect(status()).toBe('There is nothing to build.')
})

test('a copy of the profile knows the answers', async () => {
  await open()
  await choose('Shape for 3BA', 'Other')
  await until(() => build() && !status().startsWith('Looking'))
  await press(build()!.textContent!)
  await until(() => document.querySelector('.at-note'))
  const { id, revision } = await profile()
  await dispatch({ type: 'create', name: 'Copy', source: { id, revision } })
  await mount()
  await builder()
  await press('Deploy')
  await until(() => status().endsWith('to be built.'))
  expect(chosen('Shape for 3BA')).toBe('Other')
})

const of = (body: string, ...presets: string[]) => ({
  ...{ body, presets, preset: presets[0]!, automatic: { name: presets[0]!, why: null } },
  ...{ from: {}, sizes: {}, sets: 1, changed: 0 },
})
const PLAN: Outfits = {
  needed: false,
  bodySlide: true,
  installed: [['3BA', 'BHUNP'], ['HIMBO']],
  automatic: [{ name: '3BA', why: null }, null],
  builds: [{ ...of('3BA', 'Mine', 'Other'), sets: 1200 }, of('HIMBO', 'His')],
  choices: [],
  failed: [
    { set: 'Silk 3BA', why: 'Unable to load input nif' },
    { set: 'Wool 3BA', why: null },
  ],
  causes: [
    {
      ...{ why: 'The mod Coats is missing files for BodySlide.', fix: 'Install it again.' },
      ...{ mod: 'Coats', sets: ['Silk 3BA', 'Wool 3BA'] },
    },
  ],
  guessed: [{ set: 'Boots', why: 'does not say for which body it is' }],
  without: [{ mesh: 'meshes\\cape\\cape', sets: ['Cape UNP'] }],
  withoutGame: [],
  left: [],
  pieces: [],
  noFiles: ['meshes\\a\\one', 'meshes\\a\\two', 'meshes\\odd'],
  mods: { 'meshes\\a\\one': 'Old Robes 1.0', 'meshes\\a\\two': 'Old Robes 1.0' },
  saved: null,
  unknownBodies: ['Oak Nude'],
  twice: ['Twin'],
  unreadable: ['Odd'],
}
type Sent = {
  type: string
  answers?: { bodies: string[]; presets: string[]; sets?: string[]; leave?: string[] }
}
/** The page with this plan. A build waits until `answer` is called. */
async function show(plan: Outfits | string, first = true) {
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
  expect(status()).toBe('1,199 outfits are up to date. 2 could not be built.')
  expect(chosen('Body of women')).toBe('Automatic')
  expect(await lines('Not built')).toEqual([
    ['Oak Nude', 'Atrium does not know this body.'],
    ['Twin', 'Another outfit has the same name, and BodySlide only takes one.'],
    ['Odd', 'Its file is damaged.'],
  ])
  expect(await lines('For another body')).toEqual([['Cape', 'cape']])
  expect(await lines('Keep their shape')).toEqual([
    ['Odd', ''],
    ['Old Robes 1.0', '2 pieces'],
  ])
  expect(await lines('Look at them')).toEqual([['Boots', 'Does not say for which body it is']])
  // There is only one body for men, and one shape for it.
  await go('Men')
  expect(document.querySelector('[aria-label="Body of men"]')).toBeNull()
  expect(chosen('Shape for HIMBO')).toBe('Automatic')
  expect(button('Try them again')).toBeDefined()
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
  expect(status()).toBe('There is nothing to build.')
  expect(text('.at-pane')).toContain('No mod with a body is on.')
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
        sizes: { Mine: 0.4, Other: 11.6 },
        automatic: { name: 'Mine', why: 'The last one in BodySlide' },
      },
      { ...PLAN.builds[1]!, automatic: { name: 'His', why: 'The only one for this body' } },
    ],
    choices: [
      {
        ...{ mesh: 'robe', chosen: 'Robe', automatic: { name: 'Robe', why: 'It wins here' } },
        ...{ sets: ['Robe', 'Robe (HDT)'], from: { 'Robe (HDT)': 'Robes 1.0' } },
        versions: ['', '(HDT)'],
      },
      {
        ...{ mesh: 'cape', chosen: 'Cape', automatic: { name: 'Cape', why: null } },
        ...{ sets: ['Cape', 'Cape 2'], from: {}, versions: ['Cape', 'Cape 2'] },
      },
    ],
  }
  const { sent } = await show({ ...plan, withoutGame: ['HIMBO'] })
  expect(text('.at-pane .part')).toContain('12 have to be built.')
  // Only the body that lacks them says so.
  const lacks = 'no mod has files that fit them to HIMBO'
  expect(text('.at-pane')).not.toContain('Skyrim’s own clothes')
  await go('Men')
  expect(text('.at-pane')).toContain(lacks)
  await go('Women')
  const tiles = (label: string) =>
    [...labelled(label).querySelectorAll('button')].map((tile) => tile.textContent)
  expect(tiles('Body of women')).toEqual([
    ...['Automatic3BA. From the mod 3BA, which wins here', '3BA', 'BHUNP'],
  ])
  expect(tiles('Shape for 3BA')).toEqual([
    ...[
      'AutomaticMine. The last one in BodySlide',
      'MineAbout as big as the body itself',
      'Other12% fuller. From Shapes 2.0',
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
  await go('Several versions')
  const versions = () =>
    [...document.querySelectorAll('.at-pane li')].map((line) =>
      [...line.querySelectorAll('span:not(.picture), option')].map((one) => one.textContent),
    )
  expect(versions()).toEqual([
    ['Cape', 'Atrium takes: Cape. Both fit', 'Automatic: Cape', 'Cape', 'Cape 2'],
    ['Robe', 'It wins here', 'Automatic: Plain', 'Plain', 'Moving cloth (HDT) (Robes 1.0)'],
  ])
  await type(labelled('Version of Robe'), 'Robe (HDT)')
  await wait()
  expect(sent.at(-1)!.answers!.sets).toEqual(['Robe (HDT)'])
  expect(versions()[1]![1]).toBe('Your own choice')
  await type(labelled('Version of Robe'), '')
  await wait()
  expect(sent.at(-1)!.answers!.sets).toEqual([])
})

test('an outfit can be left out, and comes back', async () => {
  const names = ['Coat', 'Cape', 'Robe', ...Array.from({ length: 30 }, (_, i) => `Boots ${i}`)]
  const pieces = names.map((set, i) => ({
    ...{ set, mesh: 'm\\' + set, mod: i < 3 ? 'Robes' : null, body: '3BA' },
  }))
  const plan: Outfits = { ...PLAN, needed: true, pieces }
  const { sent } = await show(plan)
  const all = async (name: string) => (await lines(name)).map(([set]) => set)
  expect(await all('All outfits')).toHaveLength(33)
  await act(async () => labelled('Leave out Coat').click())
  await wait()
  expect(sent.at(-1)!.answers!.leave).toEqual(['m\\Coat'])
  expect(await all('All outfits')).not.toContain('Coat')
  // All of one mod at once.
  expect(button('Leave out all 2')).toBeUndefined()
  await type(labelled('Find clothes'), 'robes')
  await press('Leave out all 2')
  await wait()
  expect(sent.at(-1)!.answers!.leave).toEqual(['m\\Coat', 'm\\Cape', 'm\\Robe'])
  // They stay in their place, so that one press takes it back.
  await act(async () => labelled('Bring back Robe').click())
  await wait()
  expect(sent.at(-1)!.answers!.leave).toEqual(['m\\Coat', 'm\\Cape'])
  await act(async () => labelled('Leave out Robe').click())
  await wait()

  // The search stays as long as there is something in it.
  await type(labelled('Find clothes'), '')
  expect(await lines('Left out')).toEqual([
    ['Cape', 'Robes', 'Bring back'],
    ['Coat', 'Robes', 'Bring back'],
    ['Robe', 'Robes', 'Bring back'],
  ])
  // The program can write the same file in another way.
  const left = [{ mesh: 'M\\COAT', sets: ['Coat 3BA', 'Coat BHUNP'], mod: null, bare: false }]
  await show({ ...plan, pieces: pieces.slice(3), left }, false)
  expect(await all('Left out')).toEqual(['Coat 3BA'])
  const coat = labelled('Bring back Coat 3BA')
  // A double click is only one.
  await act(async () => coat.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 2 })))
  expect(await all('Left out')).toEqual(['Coat 3BA'])
  await act(async () => labelled('Bring back Coat 3BA').click())
  await wait()
  expect(sent.length).toBeGreaterThan(0)
  expect(labelled('Leave out Coat 3BA')).toBeDefined()
  await go('Women')
  expect(document.querySelector('.at-bench nav')!.textContent).not.toContain('Left out')
  expect(await all('All outfits')).toHaveLength(31)
})

test('after "Leave out" the keyboard stays there, and the body itself has no such button', async () => {
  const body = 'meshes\\actors\\character\\character assets\\femalebody'
  const pieces = ['One', 'Two', '3BA Body'].map((set, i) => ({
    ...{ set, mesh: i < 2 ? set : body, mod: null, body: '3BA' },
  }))
  await show({ ...PLAN, pieces })
  expect(await lines('All outfits')).toEqual([
    ['3BA Body', 'The body itself'],
    ['One', '', 'Leave out'],
    ['Two', '', 'Leave out'],
  ])
  labelled('Leave out One').focus()
  await act(async () => labelled('Leave out One').click())
  expect(document.activeElement!.getAttribute('aria-label')).toBe('Bring back One')
  // Back to the last build, which had nothing left out.
  await press('Undo changes')
  expect(labelled('Leave out One')).toBeDefined()
  expect(button('Undo changes')).toBeUndefined()
})

test('without BodySlide it says what to install', async () => {
  await show({ ...PLAN, needed: true, bodySlide: false })
  expect(status()).toContain('BodySlide is missing.')
  expect(button('Build outfits')).toBeUndefined()
  expect(button('Browse mods')).toBeDefined()
  // Without anything to do, nobody needs it.
  await show({ ...PLAN, failed: [], causes: [], bodySlide: false }, false)
  expect(status()).toBe('1,201 outfits are up to date.')
  expect(button('Browse mods')).toBeUndefined()
})

test('what was left out before can come back, and a body that is gone cannot', async () => {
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
  expect(await lines('Left out')).toEqual([
    ['3BA Body', 'The body itself', 'Bring back'],
    ['Boots', 'Shoes. Invisible in the game until you bring it back', 'Bring back'],
  ])
  // The choices are those of the last build, without the body that no mod brings any more.
  await wait()
  expect(button('Undo changes')).toBeUndefined()
  // What the program says about something stays beside it.
  await go('Look at them')
  await act(async () => labelled('Leave out Cape').click())
  await wait()
  expect(text('.at-pane li')).toBe('CapeIts name is oddBring back')
  // What is back is not invisible any more.
  await go('Left out')
  await act(async () => labelled('Bring back Boots').click())
  await wait()
  const boots = [...document.querySelectorAll('.at-pane li')].find((one) =>
    one.textContent!.startsWith('Boots'),
  )
  expect(boots!.textContent).toBe('BootsShoesLeave out')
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
  expect(text('.at-pane .part')).toContain('Only the people of its own races have this body.')
  expect(chosen('Shape for UBE')).toBe('Automatic')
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
    ['UBE (men)', 'Only the body itself', false],
  ] as const) {
    await go(name)
    expect(text('.at-pane .part')).toContain(title)
    expect(signs().map((sign) => sign === woman)).toEqual([isWoman, isWoman])
  }
  expect(text('.at-pane')).toContain('None of your mods has clothes for UBE (men). ')
  expect(text('.at-pane')).toContain('It is up to date.')
  expect(await lines('All outfits')).toEqual([
    ['Robe', '', 'Leave out'],
    ['UBE Body', 'The body itself'],
    ['UBE Body Male', 'The body itself'],
    ['UBE Coat', '', 'Leave out'],
  ])
})

test('a page only says what is true if the clothes were left out', async () => {
  const pieces = [{ set: '3BA Body', mesh: 'a\\character assets\\b', mod: null, body: '3BA' }]
  const left = [{ mesh: 'coat', sets: ['Coat'], mod: 'Coats', bare: false }]
  const plan = { ...PLAN, needed: true, failed: [], causes: [], pieces, left }
  await show({ ...plan, builds: [of('3BA', 'Mine')] })
  // It cannot tell for which body something changed.
  expect(text('.at-pane .part')).toBe('Only the body itselfAtrium builds nothing else for 3BA.')
  expect(status()).toBe('Something changed since the last build.')
  // Also the body can be left out, by a list that somebody shared.
  await show({ ...plan, builds: [], pieces: [] }, false)
  expect(text('.at-pane .part')).toBe('Nothing to buildYou left out everything for 3BA.')
})

test('what is left of the last build can go, also without a body', async () => {
  const none = { failed: [], causes: [], unknownBodies: [], twice: [], unreadable: [] }
  await show({ ...PLAN, ...none, needed: true, installed: [[], []], automatic: [], builds: [] })
  expect(status()).toBe('The outfits of the last build are not needed any more.')
  expect(button('Remove them')).toBeDefined()
  // Atrium starts BodySlide for that too.
  const gone = { needed: true, bodySlide: false, installed: [[], []], automatic: [], builds: [] }
  await show({ ...PLAN, ...none, ...(gone as Partial<Outfits>) }, false)
  expect(status()).toContain('BodySlide is missing.')
  expect(button('Remove them')).toBeUndefined()
  expect(button('Browse mods')).toBeDefined()
})

test('nothing is said about others if there are none', async () => {
  const body = 'meshes\\!UBE\\Body\\femalebody_tangent'
  const failed = [{ set: 'UBE Body', why: 'Unable to load input nif' }]
  const pieces = [{ set: 'UBE Body', mesh: body, mod: null, body: 'UBE' }]
  const plan = { ...PLAN, installed: [[], []], automatic: [], choices: [], left: [] }
  const ube = { ...of('UBE', 'Hers'), sets: 1 }
  await show({ ...plan, builds: [ube], failed, pieces } as Outfits)
  expect(text('.at-pane .part')).toContain('races have this body. It could not be built.')
  // An old choice can leave out the only body.
  const left = [{ mesh: body, sets: ['UBE Body'], mod: null, bare: false }]
  await show(
    { ...plan, builds: [], failed: [], causes: [], unknownBodies: [], left } as Outfits,
    false,
  )
  expect(text('.at-pane')).toContain('You left out the body itself. Bring it back,')
  await go('Not built')
  expect(text('.at-pane p')).toBe('Something is wrong with these.')
})

test('choices that the program fails with can be taken back', async () => {
  await show(PLAN)
  await choose('Shape for 3BA', 'Other')
  expect(button('Clear your choices')).toBeUndefined()
  const { sent } = await show('It broke.', false)
  expect(status()).toBe('It broke.')
  await press('Clear your choices')
  await wait()
  expect(sent.at(-1)!.answers).toEqual({ bodies: [], presets: [] })
  expect(button('Clear your choices')).toBeUndefined()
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
  await go('Several versions')
  expect(text('.ln[aria-current=true] i')).toBe('2')
  const all = () => labelled('Versions of Knights') as HTMLSelectElement
  const names = () => [...all().options].map((one) => one.textContent)
  expect(names()).toEqual(['Automatic', 'Plain', 'Moving cloth (HDT)'])
  await type(all(), '1')
  await wait()
  expect(sent.at(-1)!.answers!.sets).toEqual(['Iron (HDT)', 'Steel (HDT)'])
  await type(labelled('Version of Iron'), 'Iron')
  await wait()
  expect(sent.at(-1)!.answers!.sets).toEqual(['Steel (HDT)', 'Iron'])
  expect(all().selectedOptions[0]!.textContent).toBe('Not the same for all')
  await type(all(), '-1')
  await wait()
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
  await go('Several versions')
  const short = 'Moving cloth (HDT Short)'
  const all = [...document.querySelectorAll('.at-pane .results li .t-body')]
  expect(all.slice(0, 2).map((one) => one.textContent)).toEqual([
    'Knights: Plain or No Physics',
    `Knights: Plain or ${short}`,
  ])
  expect(labelled(`Versions of Knights: Plain or ${short}`)).not.toBeNull()
})

test('what was not built stands with its reason, and what to do', async () => {
  const sets = Array.from({ length: 120 }, (_, i) => `Coat ${i}`)
  const failed = sets.map((set) => ({ set, why: 'Unable to load input nif' }))
  const pieces = sets.map((set) => ({ set, mesh: set, mod: null, body: '3BA' }))
  const why = 'The mod Coats 1.0 is missing files for BodySlide.'
  const causes = [{ why, fix: 'Install it again.', mod: 'Coats 1.0', sets }]
  await show({ ...PLAN, unknownBodies: [], unreadable: [], failed, causes, pieces })
  expect(text('.at-pane .part')).toContain('120 could not be built. All others are up to date.')
  await go('Not built')
  expect(text('.ln[aria-current=true]')).toContain('121')
  expect(text('.at-pane .part header')).toBe(why + 'Install it again.')
  expect(labelled(why).querySelectorAll('li')).toHaveLength(100)
  expect(text('.at-pane .part')).toContain('And 20 more.')
  expect((await lines('Not built')).map(([name]) => name)).toEqual(['Twin'])
})

test('a long list of shapes has a search', async () => {
  const presets = Array.from({ length: 30 }, (_, i) => `Shape ${i}`)
  const builds = [{ ...PLAN.builds[0]!, preset: 'Shape 1', presets }]
  await show({ ...PLAN, builds })
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(24)
  await press('Show more (7)')
  expect(labelled('Shape for 3BA').querySelectorAll('button')).toHaveLength(31)
  expect(button('Show more (7)')).toBeUndefined()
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
  expect(document.querySelectorAll('.at-bench [role=progressbar]')).toHaveLength(1)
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
  // Asking again would not help, but a mod does.
  expect(button('Try again')).toBeUndefined()
  expect(button('Browse mods')).toBeDefined()
})
