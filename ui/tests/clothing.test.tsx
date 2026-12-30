import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import type { Clothing, ClothingRules } from '../clothing'
import type { Desk } from '../requests'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
  labelled,
  launcher,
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

app.own = true

const DISTRIBUTOR = 'SKSE/Plugins/po3_SpellPerkItemDistributor.dll'
const INI = '~Atrium clothing_DISTR.ini'
const data = (file: string) => join(app.dir, 'test-data', file)
const read = () => readFileSync(data(INI), 'utf8')
const status = () => text('.at-wardrobe > [role=status]')
/** What Tools says about it. */
const state = () => text('.at-toollist [data-id]:has([aria-label="Edit NPC clothing"]) .status')
const select = (label: string) => labelled<HTMLSelectElement>(label)
const lines = (group: string) =>
  [...document.querySelectorAll(`[role=group][aria-label="${group}"] li`)].map((li) =>
    [...li.querySelectorAll(':scope > :is(span, .at-link)')].map((child) =>
      child.textContent!.trim(),
    ),
  )
/** The program has looked at the last change. */
const looked = () => until(() => !status().startsWith('Looking'))

/** A plugin with only its first record, which says that it needs nothing. */
const PLUGIN = [
  ...Buffer.from('TES4'),
  ...[18, 0, 0, 0, 44].flatMap((n) => [n, 0, 0, 0]),
  ...[...Buffer.from('HEDR'), 12, 0, ...Array<number>(12).fill(0)],
]
function mod(fixture: number, name: string, file: string) {
  const details = { name, version: '1', category: '', author: '' }
  const files = [[file, PLUGIN]]
  const { variantId } = bridge({ fixture, details, files }) as { variantId: string }
  return { variantId, enabled: true }
}
/** Puts the profile into the folder of the game, which is chosen before the first time. */
async function deployed(first = true) {
  if (first) bridge({ deployment: { type: 'choose' } })
  const { id, revision } = await profile()
  const plan = bridge({ deployment: { type: 'preview', target: { id, revision } } })
  bridge({ deployment: { type: 'apply', id: (plan as { id: string }).id } })
}
/** Runs the tool, which opens its window. */
const run = () => press('Run NPC clothing')
/** The page Tools of a new Atrium, with this window. */
async function show(props: { desk?: Desk } = {}) {
  await mount(props)
  await visit('tools')
  await until(() => button('Run NPC clothing'))
  await run()
  await until(
    () =>
      button('Dress everyone') ??
      button('Clear the list') ??
      button('Deploy') ??
      button('Try again'),
  )
}
/** A deployed profile with two mods. The program is the stand-in beside the bridge. */
async function open() {
  await dispatch({ type: 'load' })
  const rows = [
    mod(1, 'Distributor', DISTRIBUTOR),
    mod(2, 'Silk', 'Silk.esp'),
    mod(3, 'Wool', 'Wool.esp'),
  ]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  await deployed()
  await show()
}

test('one press dresses everyone, and nothing changes before the second one', async () => {
  await open()
  expect(status()).toBe('2 mods have clothes that nobody wears yet.')
  expect(state()).toBe('Ready')
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  expect(status()).toBe('2 people get new clothes once you save.')
  expect(state()).toBe('Not saved yet')
  expect(document.querySelector('[aria-label="Tools, clothes not saved yet"]')).not.toBeNull()
  expect(lines('Who gets what')).toEqual([['Guards 1 person'], ['Farmers 1 person']])
  expect(lines('Everybody')).toEqual([
    ['First of the Guards (Guards)', 'Silk.esp, Wool.esp'],
    ['First of the Farmers (Farmers)', 'Silk.esp, Wool.esp'],
    ['Second of the Guards (Guards)', 'Keeps: They can follow you.'],
    ['Second of the Farmers (Farmers)', 'Keeps: They can follow you.'],
  ])
  expect(existsSync(data(INI))).toBe(false)

  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('The clothes are saved')
  expect(read()).toContain('Guards')
  // Notes are behind a window, so it went away before.
  expect(document.querySelector('.at-wardrobe')).toBeNull()
  await run()
  await until(() => status().endsWith('it is saved.'))
  expect(status()).toBe('2 people get new clothes, and it is saved.')
  expect(button('Save and deploy')).toBeUndefined()
  expect(state()).toBe('Ready')

  // A copy of the profile or another PC has the same list, and so has a restart.
  localStorage.removeItem('atrium.clothing')
  await show()
  await until(() => status().endsWith('it is saved.'))
  await show()
  expect(lines('Who gets what').map(([name]) => name!.split(' ')[0])).toEqual(['Guards', 'Farmers'])
  // Each line can be changed or removed.
  await press('Remove Farmers')
  await type(select('Clothes for Guards'), 'heavy,light')
  await type(select('Mod for Guards'), 'Wool.esp')
  // What is on the page is still about the old list.
  expect(status()).toBe('Looking at who gets what')
  expect((button('Save and deploy') as HTMLButtonElement | undefined)?.disabled).not.toBe(false)
  await until(() => status().startsWith('1 person'))
  expect(status()).toBe('1 person gets new clothes once you save.')
  expect(lines('Everybody')[0]).toEqual(['First of the Guards (Guards)', 'Wool.esp, heavy, light'])
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(read()).not.toContain('Farmers')
  expect((await profile()).rows).toHaveLength(4)

  // Without a list, people get their own clothes back.
  await run()
  await until(() => status().endsWith('it is saved.'))
  await press('Clear the list')
  await until(() => button('Save and deploy'))
  expect(status()).toBe('The list is empty, so everybody gets their own clothes back.')
  await press('Save and deploy')
  await until(() => !existsSync(data(INI)))
  await run()
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true, true, true, false])
  await until(() => status() === '2 mods have clothes that nobody wears yet.')
  expect(status()).toBe('2 mods have clothes that nobody wears yet.')
})

test('one press leaves somebody alone, in the next deploy too', async () => {
  await open()
  const followers = () => select('Followers').selectedOptions[0]!.text
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  await press('Never change: First of the Guards')
  await until(() => status().startsWith('Looking'))
  expect(status()).toBe('Looking at who gets what')
  await until(() => status().startsWith('1 person'))
  // It counts for all records of this person, and nobody else moves to this place.
  expect(lines('Everybody')).toEqual([
    ['First of the Guards (Guards)', 'Keeps: You chose it.'],
    ['Second of the Guards (Guards)', 'Keeps: You chose it.'],
    ['First of the Farmers (Farmers)', 'Silk.esp, Wool.esp'],
    ['Second of the Farmers (Farmers)', 'Keeps: They can follow you.'],
  ])
  expect(followers()).toBe('Followers keep their gear')
  await type(select('Followers'), 'too')
  await until(() => followers() === 'Followers get clothes too')
  await until(() => status().startsWith('2 people'))
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  const list = JSON.parse(readFileSync(data('Atrium clothing.json'), 'utf8')) as { people: object }
  const never = ['0xFirst~Guards.esp', '0xSecond~Guards.esp']
  expect(list.people).toEqual({ never, followers: true })

  await run()
  await until(() => status().endsWith('it is saved.'))
  await press('Can change again: Second of the Guards')
  await until(() => status() === '4 people get new clothes once you save.')
  expect(button('Never change: First of the Guards')).toBeDefined()
})

test('a group comes to its place, and a mod can be for nobody', async () => {
  await open()
  await type(select('Add a group'), 'Farmers')
  await type(select('Add a group'), 'Guards')
  await until(() => status().startsWith('2 people'))
  // Guards come first, whenever somebody adds them.
  expect(lines('Who gets what').map(([name]) => name)).toEqual([
    'Guards 1 person',
    'Farmers 1 person',
  ])
  expect(document.querySelector('[aria-label="Add a group"]')).toBeNull()
  await type(select('Clothes for Guards'), 'light')
  expect(select('Clothes for Farmers').value).not.toBe('light')
  expect(lines('Clothes of your mods')[0]).toEqual([
    'Silk',
    '2 fine clothes. Not sure about 1: its name says fine and simple.',
  ])
  await type(select('What Silk is'), 'nobody')
  await looked()
  expect(lines('Everybody')[0]![1]).toBe('Wool.esp, light')
  await type(select('What Wool is'), 'nobody')
  await looked()
  expect(status()).toBe('Nobody gets new clothes with this list.')
  expect(lines('Good to know')).toEqual([['There is no mod with clothes.', '']])
  // Nothing was saved, so there is nothing to take back.
  expect(button('Save and deploy')).toBeUndefined()
  await press('Clear the list')
  await looked()
  expect(status()).toBe('No mod has clothes that nobody wears yet. Install one, then deploy.')
  expect((button('Dress everyone') as HTMLButtonElement).disabled).toBe(true)
  await type(select('What Silk is'), '')
  await type(select('Add a group'), 'Guards')
  await looked()
  expect(lines('Everybody')[0]![1]).toBe('Silk.esp')
})

test('changes of the profile are deployed first', async () => {
  await open()
  const turn = async (enabled: boolean) => {
    const { id, revision, rows } = await profile()
    const now = rows.map((row, i) => (i === 1 ? { ...row, enabled } : row))
    await dispatch({ type: 'save', target: { id, revision }, rows: now })
  }
  await turn(false)
  await deployed(false)
  await show()
  await press('Dress everyone')
  await looked()
  expect(lines('Everybody')[0]![1]).toBe('Wool.esp')
  await turn(true)
  await show()
  await until(() => button('Save and deploy'))
  expect(existsSync(data('Silk.esp'))).toBe(false)
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(read()).toContain('Silk.esp, Wool.esp')
})

const PLAN: Clothing = {
  needed: true,
  distributor: true,
  everyone: ['Jarls', 'Guards'].map((name) => ({
    name,
    who: { groups: [name] },
    mods: ['*'],
    kinds: [],
  })),
  groups: [{ name: 'Guards', npcs: 150 }],
  mods: [
    { name: 'Skyrim.esm', game: true, worn: 900, kinds: { fine: 90 }, unsure: {} },
    { name: 'Worn.esp', game: false, worn: 1, kinds: { heavy: 1200 }, unsure: {} },
    { name: 'New.esp', game: false, worn: 0, kinds: { strong: 1, robes: 2 }, unsure: {} },
    { name: 'Odd.esp', game: false, worn: 0, kinds: {}, unsure: { 'it is a hat': 3 } },
    { name: 'Sword.esp', game: false, worn: 0, kinds: {}, unsure: {} },
  ],
  plan: {
    problems: [],
    npcs: Array.from({ length: 150 }, (_, i) => ({
      id: `0x${i}`,
      other_records: [],
      name: `Guard ${i}`,
      rule: 'Guards',
      gets: { name: 'Plate' },
    })),
    not: [],
  },
  saved: null,
  people: { never: [], followers: false },
}
/** The page with this answer, and the rules that it sent. */
async function made(plan: (rules: ClothingRules) => Clothing | string) {
  const sent: ClothingRules[] = []
  const ask = (async (type: string, body: { rules: ClothingRules }) => {
    if (type === 'clothing') {
      sent.push(body.rules)
      const is = plan(body.rules)
      if (typeof is === 'string') throw { code: 'CLOTHING', message: is }
      return body.rules.rules.length ? is : { ...is, plan: null, needed: false }
    }
    if (type === 'keepClothing') throw { code: 'CLOTHING', message: 'The disk is full.' }
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await dispatch({ type: 'load' })
  await deployed()
  await show({ desk: { ...desk, ask } })
  return sent
}

test('it only offers groups that are in the game, and finds somebody in a long list', async () => {
  const sent = await made(() => PLAN)
  expect(status()).toBe('1 mod has clothes that nobody wears yet.')
  expect(lines('Clothes of your mods')).toEqual([
    ['New', '1 strong armour, 2 robes.'],
    ['Worn', '1,200 heavy armour. 1 person may wear it already.'],
    ['Odd', 'Not sure about 3: it is a hat.'],
  ])
  await press('Dress everyone')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Guards'])
  expect(status()).toBe('150 people get new clothes once you save.')
  expect(lines('Everybody')).toHaveLength(100)
  expect(text('.at-clothing')).toContain('And 50 more.')
  await type(labelled('Find somebody'), 'guard 149')
  expect(lines('Everybody')).toEqual([['Guard 149 (Guards)', 'Plate']])
  expect(text('.at-clothing')).not.toContain('more. Search')
  await type(labelled('Find somebody'), 'Lydia')
  expect(text('.at-clothing')).toContain('Nobody has this name.')
  await type(select('What Odd is'), 'fine')
  await type(select('What Odd is'), '')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({})
  await press('Save and deploy')
  expect(text('.at-note')).toContain('Can’t save the clothesThe disk is full.')
  await run()
  expect((button('Save and deploy') as HTMLButtonElement).disabled).toBe(false)
})

test('without the mod that dresses people, nothing can be saved', async () => {
  await made(() => ({ ...PLAN, distributor: false }))
  expect(text('.at-clothing')).toContain('Spell Perk Item Distributor')
  await press('Dress everyone')
  await looked()
  expect((button('Save and deploy') as HTMLButtonElement).disabled).toBe(true)
})

test('a failure is in the window, and can be tried again', async () => {
  await made(() => 'Data is damaged.')
  expect(status()).toBe('Data is damaged.')
  expect(button('Try again')).toBeDefined()
  expect(state()).toBe('Ready')
})

test('a list that the program refuses can be cleared', async () => {
  const sent = await made(({ rules }) => (rules.length ? 'Kind "fine" is unknown.' : PLAN))
  await type(select('What Odd is'), 'fine')
  await press('Dress everyone')
  await until(() => status() === 'Kind "fine" is unknown.')
  await press('Clear the list')
  await until(() => button('Dress everyone'))
  // What it refuses can also be what is said about a mod.
  expect(sent.at(-1)).toEqual({ rules: [], clothes: {} })
})

test('it does not look at a folder without the profile', async () => {
  const asked: string[] = []
  const ask = (async (type: string, body: unknown) => {
    asked.push(type)
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await dispatch({ type: 'load' })
  await show({ desk: { ...desk, ask } })
  // Longer than the page waits before it asks.
  await wait(400)
  expect(status()).toBe('Deploy Default to dress its people here.')
  expect(asked).not.toContain('clothing')
})

test('Deploy in the window opens it again with an answer', async () => {
  await dispatch({ type: 'load' })
  const rows = [mod(1, 'Distributor', DISTRIBUTOR), mod(2, 'Silk', 'Silk.esp')]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  bridge({ deployment: { type: 'choose' } })
  await show()
  expect(status()).toBe('Deploy Default to dress its people here.')
  await press('Deploy')
  await until(() => button('Dress everyone'))
  expect(status()).toBe('1 mod has clothes that nobody wears yet.')
  expect(existsSync(data('Silk.esp'))).toBe(true)
})

test('it is a tool like the others, and stays away once it is removed', async () => {
  await open()
  await press('Close')
  expect(document.querySelector('.at-wardrobe')).toBeNull()
  // A pinned one opens the same window from every page.
  await press('Pin NPC clothing')
  await visit('mods')
  await press('Run NPC clothing')
  expect(status()).toBe('2 mods have clothes that nobody wears yet.')
  await press('Close')
  await visit('tools')
  expect(text('.at-toollist [data-id]:has([aria-label="Edit NPC clothing"])')).toMatch(/\d:\d\d/)
  await press('Edit NPC clothing')
  expect(document.querySelector('.at-tooledit [aria-label="Program"]')).toBeNull()
  await press('Remove')
  await until(() => !button('Run NPC clothing'))
  await mount()
  await visit('tools')
  await wait(100)
  expect(button('Run NPC clothing')).toBeUndefined()
  expect(document.querySelector('.at-note')).toBeNull()
  // Atrium can move after that. The program is beside it all the same.
  const old = join(app.dir, 'atrium-clothing.exe')
  writeFileSync(old, '')
  writeFileSync(join(app.dir, 'tool'), old)
  await launcher(null, { type: 'addTool' })
  await show()
  expect(state()).toBe('Ready')
})

test('a press on a name says who decides what somebody wears', async () => {
  await open()
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  const card = () => text('[aria-label="About First of the Guards"]')
  const name = 'First of the Guards (Guards)'
  await press(name)
  await until(() => card().startsWith('Clothes'))
  const later = 'What you changed in this list is not in here before you save.'
  expect(card()).toBe('ClothesRags, their own' + later)
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))

  await run()
  await until(() => status().endsWith('it is saved.'))
  await press(name)
  await until(() => card().startsWith('Clothes'))
  const own = 'Silk.esp, Wool.esp, by your list, with a chance of 49%'
  expect(card()).toBe(`Clothes${own}. Else Rags, their own`)
  await press(name)
  expect(document.querySelector('.card')).toBeNull()
})
