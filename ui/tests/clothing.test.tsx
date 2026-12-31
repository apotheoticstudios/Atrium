import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Clothing, ClothingRules } from '../clothing'
import type { LooksPlayed } from '../looks'
import type { Desk } from '../requests'
import type { NexusSource } from '../types'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
  hold,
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
const status = () => text('.at-bench :is(footer, .none) > [role=status]')
/** What Tools says about it. */
const state = () => text('.at-toollist [data-id]:has([aria-label="Edit NPC clothing"]) .status')
const select = (label: string) => labelled<HTMLSelectElement>(label)
/** What is in the list below this title, or of people. */
const lines = (title?: string) => {
  const parts = [...document.querySelectorAll('.at-pane .part')]
  const part = title && parts.find((part) => part.querySelector('h3')!.textContent === title)
  const all = part ? [...part.querySelectorAll('li')] : document.querySelectorAll('.people > li')
  return [...all].map((li) =>
    [...li.querySelectorAll(':scope > :is(span, .at-link)')].map((child) =>
      child.textContent!.trim(),
    ),
  )
}
/** Opens one of the lines at the left. */
const open = async (name: string) =>
  act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-bench nav .ln')]
      .find((line) => line.querySelector('span')!.textContent === name)!
      .click(),
  )
const choices = (label: string) =>
  [...labelled(label).querySelectorAll('button[role]')].map((tile) => tile.textContent)
const tile = (label: string, name: string) =>
  [...labelled(label).querySelectorAll<HTMLButtonElement>('button[role]')].find(
    (tile) => tile.querySelector('.name')!.textContent === name,
  )!
const choose = async (label: string, name: string) => act(async () => tile(label, name).click())
const chosen = (label: string) =>
  [...labelled(label).querySelectorAll('[aria-checked=true] > .name')].map(
    (name) => name.textContent,
  )
/** The clothes of the mods, on their own page. */
const wardrobe = () =>
  [...labelled('Clothes of your mods').querySelectorAll('li > div')].map((mod) =>
    [...mod.children].map((child) => child.textContent),
  )
/** Says on the page of a mod what its clothes are. */
async function sort(mod: string, kind: string) {
  await open('Your mods')
  await press(mod)
  await choose(`What ${mod} is`, kind)
}
const find = (name: string) => type(labelled('Find somebody'), name)
/** The program has looked at the last change. */
const looked = () => until(() => !status().startsWith('Looking'))

/** A plugin with only its first record, which says that it needs nothing. */
const PLUGIN = [
  ...Buffer.from('TES4'),
  ...[18, 0, 0, 0, 44].flatMap((n) => [n, 0, 0, 0]),
  ...[...Buffer.from('HEDR'), 12, 0, ...Array<number>(12).fill(0)],
]
function mod(fixture: number, name: string, file: string, nexus?: NexusSource) {
  const details = { name, version: '1', category: '', author: '' }
  const files = [[file, PLUGIN]]
  const { variantId } = bridge({ fixture, details, files, nexus }) as { variantId: string }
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
  await until(() => button('Close') && status() !== 'Looking at the clothes')
}
/** A deployed profile with two mods. The program is the stand-in beside the bridge. */
async function start() {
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
  await start()
  expect(status()).toBe('2 mods have clothes that nobody wears yet.')
  expect(state()).toBe('Not used yet')
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  expect(status()).toBe('2 people get new clothes once you save.')
  expect(state()).toBe('Not saved yet')
  expect(document.querySelector('[aria-label="Tools, clothes not saved yet"]')).not.toBeNull()
  expect(lines('Groups')).toEqual([
    ['Guards', 'Same kind as now', '1 of 2 people'],
    ['Farmers', 'Same kind as now', '1 of 2 people'],
  ])
  await find('of the')
  expect(lines()).toEqual([
    ['First of the Guards (Guards)', 'One of these, by your list: Silk.esp, Wool.esp; Robe'],
    ['First of the Farmers (Farmers)', 'One of these, by your list: Silk.esp, Wool.esp; Robe'],
    ['Second of the Guards (Guards)', 'Keeps their clothes: They can follow you.'],
    ['Second of the Farmers (Farmers)', 'Keeps their clothes: They can follow you.'],
  ])
  expect(existsSync(data(INI))).toBe(false)

  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  // The window stays, and says it itself.
  expect(text('.at-bench .at-note')).toContain('The clothes are saved')
  expect(document.querySelectorAll('.at-note')).toHaveLength(1)
  expect(read()).toContain('Guards')
  await until(() => status().endsWith('it is saved.'))
  expect(status()).toBe('2 people get new clothes, and it is saved.')
  expect(button('Save and deploy')).toBeUndefined()
  expect(state()).toBe('In the game')

  // A copy of the profile or another PC has the same list, and so has a restart.
  localStorage.removeItem('atrium.clothing')
  await show()
  await until(() => status().endsWith('it is saved.'))
  await show()
  expect(button('Undo changes')).toBeUndefined()
})

test('each group can have something else, or nothing', async () => {
  await start()
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  await open('Farmers')
  await press('New clothes for Farmers')
  expect(text('.at-pane')).toBe('They wear their own clothes from the game.')
  await open('Guards')
  expect(chosen('Clothes for Guards')).toEqual(['Automatic'])
  expect(chosen('Mods for Guards')).toEqual(['All new clothes'])
  const go = hold('clothing')
  await choose('Clothes for Guards', 'Fine clothes')
  await choose('Mods for Guards', 'Wool')
  // What is on the page is still about the old list.
  expect(status()).toBe('Looking at who gets what')
  expect(document.querySelector('.at-bench > [role=progressbar]')).not.toBeNull()
  expect((button('Save and deploy') as HTMLButtonElement | undefined)?.disabled).not.toBe(false)
  go()
  await until(() => status().startsWith('1 person'))
  expect(status()).toBe('1 person gets new clothes once you save.')
  expect(lines()[0]).toEqual([
    'First of the Guards',
    'One of these, by your list: Wool.esp, fine; Robe',
  ])
  expect(document.querySelectorAll('nav .ln.own')).toHaveLength(1)
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(read()).toContain('Guards')
  expect(read()).not.toContain('Farmers')
  expect((await profile()).rows).toHaveLength(4)
})

test('without a list, people get their own clothes back', async () => {
  await start()
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  await run()
  await until(() => status().endsWith('it is saved.'))
  await press('New clothes for everyone')
  await until(() => button('Save and deploy'))
  expect(status()).toBe('Everybody gets their own clothes back once you save.')
  // It can be taken back until then.
  await press('Undo changes')
  await until(() => status().endsWith('it is saved.'))
  await press('New clothes for everyone')
  await until(() => button('Save and deploy'))
  await press('Save and deploy')
  await until(() => !existsSync(data(INI)))
  await run()
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true, true, true, false])
  await until(() => status() === '2 mods have clothes that nobody wears yet.')
  expect(status()).toBe('2 mods have clothes that nobody wears yet.')
})

test('one press leaves somebody alone, in the next deploy too', async () => {
  await start()
  const followers = () => button('New clothes for followers')!.textContent
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  await find('of the')
  await press('First of the Guards (Guards)')
  const go = hold('clothing')
  await press('Never change: First of the Guards')
  await until(() => status().startsWith('Looking'))
  expect(status()).toBe('Looking at who gets what')
  go()
  await until(() => status().startsWith('1 person'))
  // It counts for all records of this person, and nobody else moves to this place.
  expect(lines()).toEqual([
    ['First of the Guards (Guards)', 'Keeps their clothes: You chose it.', 'Never changes'],
    ['Second of the Guards (Guards)', 'Keeps their clothes: You chose it.', 'Never changes'],
    ['First of the Farmers (Farmers)', 'One of these, by your list: Silk.esp, Wool.esp; Robe'],
    ['Second of the Farmers (Farmers)', 'Keeps their clothes: They can follow you.'],
  ])
  await open('Everyone')
  expect(followers()).toBe('Off')
  await press('New clothes for followers')
  await until(() => followers() === 'On')
  await until(() => status().startsWith('2 people'))
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  const list = JSON.parse(readFileSync(data('Atrium clothing.json'), 'utf8')) as { people: object }
  const never = ['0xFirst~Guards.esp', '0xSecond~Guards.esp']
  expect(list.people).toEqual({ never, followers: true })

  await run()
  await until(() => status().endsWith('it is saved.'))
  await open('Guards')
  await press('Second of the Guards')
  await press('Can change again: Second of the Guards')
  await until(() => status() === '4 people get new clothes once you save.')
  await press('First of the Guards')
  expect(button('Never change: First of the Guards')).toBeDefined()
})

test('a group comes to its place, and a mod can be for nobody', async () => {
  await start()
  await open('Farmers')
  await press('New clothes for Farmers')
  await open('Guards')
  await press('New clothes for Guards')
  await until(() => status().startsWith('2 people'))
  // Guards come first, whenever somebody turns them on.
  const kept = JSON.parse(localStorage.getItem('atrium.clothing')!) as Record<string, ClothingRules>
  expect(kept.default!.rules.map(({ name }) => name)).toEqual(['Guards', 'Farmers'])
  expect(tile('Clothes for Guards', 'Robes').disabled).toBe(true)
  expect(tile('Clothes for Guards', 'Robes').dataset.hint).toBe('None of these mods has robes')
  await open('Your mods')
  expect(wardrobe()[0]).toEqual([
    'Silk',
    '2 fine clothes. Not sure about 1: its name says fine and simple.',
  ])
  await press('Clothes of Silk')
  await press('Silk')
  expect(text('.at-pane')).toBe('Nobody gets clothes of this mod.')
  await looked()
  await open('Guards')
  expect(lines()[0]![1]).toBe('One of these, by your list: Wool.esp, Robe')
  expect(tile('Mods for Guards', 'Silk').disabled).toBe(true)
  await open('Your mods')
  await press('Clothes of Wool')
  await looked()
  expect(status()).toBe('Nobody gets new clothes with this list.')
  await open('Everyone')
  expect(text('.at-pane .part li')).toBe('There is no mod with clothes.')
  // The list can be saved all the same, for when these clothes are back.
  expect(button('Save and deploy')).toBeDefined()
  await press('New clothes for everyone')
  await looked()
  expect(status()).toBe('No mod has clothes that nobody wears yet. Install one, then deploy.')
  expect((button('Dress everyone') as HTMLButtonElement).disabled).toBe(true)
  await open('Your mods')
  await press('Clothes of Silk')
  await sort('Silk', 'Robes')
  await open('Guards')
  await press('New clothes for Guards')
  await looked()
  expect(lines()[0]![1]).toBe('One of these, by your list: Silk.esp, Robe')
  // What the user says about a mod counts for all of it.
  expect(tile('Clothes for Guards', 'Robes').textContent).toContain('3 outfits')
  expect(tile('Clothes for Guards', 'Fine clothes').disabled).toBe(true)
  // A list for nobody can be saved, and it does not say that people wear something.
  await open('Your mods')
  await press('Clothes of Silk')
  await looked()
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('Nobody can wear them now. The rules wait.')
})

test('changes of the profile are deployed first', async () => {
  await start()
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
  await open('Guards')
  expect(lines()[0]![1]).toBe('One of these, by your list: Wool.esp, Robe')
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
    {
      name: 'Odd.esp',
      game: false,
      worn: 0,
      kinds: {},
      unsure: { 'its name says fine and simple': 3 },
    },
    { name: 'Sword.esp', game: false, worn: 0, kinds: {}, unsure: {} },
  ],
  plan: {
    problems: [],
    npcs: Array.from({ length: 150 }, (_, i) => ({
      id: `0x${i}`,
      other_records: [],
      name: `Guard ${i}`,
      rule: 'Guards',
      gets: { id: '0x800~Plate.esp', name: 'Plate' },
    })),
    not: [],
  },
  saved: null,
  people: { never: [], followers: false },
}
/** The page with this answer, and the rules that it sent. */
/** What the clothes did in the last game. */
let played: LooksPlayed | null = null

async function made(
  plan: (rules: ClothingRules) => Clothing | string,
  draw: (things: string[]) => object[] | Promise<object[]> = (things) =>
    things.map((id) => ({
      ...{ id, women: 'women ' + id, why: id === '0x1~Shop.esp' ? 'has no mesh for men' : null },
      men: id === '0x1~Shop.esp' ? null : 'men ' + id,
    })),
  model?: (of: object) => object,
) {
  const sent: ClothingRules[] = []
  const ask = (async (type: string, body: { rules: ClothingRules }) => {
    if (type === 'clothing') {
      sent.push(body.rules)
      const is = plan(body.rules)
      if (typeof is === 'string') throw { code: 'CLOTHING', message: is }
      return body.rules.rules.length ? is : { ...is, plan: null, needed: !!is.saved }
    }
    if (type === 'clothingPictures') return draw((body as unknown as { things: string[] }).things)
    if (type === 'clothingModel') return model!(body)
    if (type === 'clothingPlayed') return played
    if (type === 'keepClothing') throw { code: 'CLOTHING', message: 'The disk is full.' }
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await dispatch({ type: 'load' })
  await deployed()
  await show({ desk: { ...desk, ask } })
  return sent
}

test('a choice about a mod alone is nothing that is in the game', async () => {
  await made(() => PLAN)
  await open('Your mods')
  await press('New')
  await act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-logbar button')].at(-1)!.click(),
  )
  await looked()
  expect(JSON.parse(localStorage.getItem('atrium.clothing')!)).not.toEqual({})
  await press('Close')
  expect(state()).toBe('Not used yet')
})

test('it says who came near in the last game, and what went wrong there', async () => {
  const last = () =>
    [...document.querySelectorAll('.at-pane .part')].find((part) =>
      part.textContent!.startsWith('In your last game'),
    )?.textContent
  const saved = { rules: [PLAN.everyone[1]!], clothes: {} }
  const old = 'The mods have changed since you saved the clothes'
  played = { at: Date.now(), people: 0, such_as: [], problems: [old], notes: [] }
  await made(() => ({ ...PLAN, saved, needed: false }))
  await until(() => !!last())
  expect(last()).toContain(old + '.')
  await press('Close')
  // Somebody has seen it.
  await until(() => state() === 'In the game')
  played = { ...played, people: 12, such_as: ['Hulda', 'Guard: Riften'], problems: [] }
  await press('Run NPC clothing')
  await until(() => !!last()?.includes('12'))
  expect(last()).toContain('12 people near you had new clothes, such as Hulda and Guard: Riften')
  played = null
})

test('it only offers groups that are in the game, and finds somebody in a long list', async () => {
  const sent = await made(() => PLAN)
  expect(status()).toBe('1 mod has clothes that nobody wears yet.')
  await open('Your mods')
  expect(wardrobe()).toEqual([
    ['New', '1 strong armour, 2 robes'],
    ['Worn', '1,200 heavy armour. 1 person may wear it already.'],
    ['Odd', 'Not sure about 3: its name says fine and simple.'],
  ])
  await press('Dress everyone')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Guards'])
  expect(status()).toBe('150 people get new clothes once you save.')
  await open('Guards')
  expect(lines()).toHaveLength(100)
  expect(text('.at-pane')).toContain('And 50 more.')
  expect(text('.at-pane')).not.toContain('Who keeps their own clothes')
  await find('guard 149')
  expect(lines()).toEqual([['Guard 149 (Guards)', 'Plate']])
  expect(text('.at-pane')).not.toContain('more. Search')
  await find('Lydia')
  expect(text('.at-pane')).toBe('No adult in the groups that are on has this name.')
  await sort('Odd', 'Fine clothes')
  await sort('Odd', 'Automatic')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({})
  await press('Save and deploy')
  expect(text('.at-note')).toContain('Can’t save the clothesThe disk is full.')
  await run()
  expect((button('Save and deploy') as HTMLButtonElement).disabled).toBe(false)
})

test('without the mod that dresses people, nothing can be saved', async () => {
  await made(() => ({ ...PLAN, distributor: false }))
  expect(status()).toContain('Spell Perk Item Distributor')
  await press('Dress everyone')
  await looked()
  expect(button('Save and deploy')).toBeUndefined()
  expect(button('Install SPID')).toBeDefined()
})

test('that mod comes into the game from this window', async () => {
  await dispatch({ type: 'load' })
  const source = { modId: 36869, fileId: 1 }
  const rows = [mod(1, 'Distributor', DISTRIBUTOR, source), mod(2, 'Silk', 'Silk.esp')]
  const save = async (enabled: boolean) => {
    const { id, revision } = await profile()
    const now = [{ ...rows[0]!, enabled }, rows[1]!]
    await dispatch({ type: 'save', target: { id, revision }, rows: now })
  }
  await save(false)
  await deployed()
  await show()
  expect(status()).toContain('is missing')
  expect(button('Enable SPID')).toBeDefined()
  await save(true)
  await show()
  await press('Deploy SPID')
  await until(() => status() === '1 mod has clothes that nobody wears yet.')
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  await press('Save and deploy')
  await until(() => status().endsWith('it is saved.'))
})

test('without that mod, people still get their own clothes back', async () => {
  const saved = { rules: PLAN.everyone, clothes: {} }
  await made(() => ({
    ...PLAN,
    distributor: false,
    saved,
    needed: false,
  }))
  await until(() => labelled('New clothes for everyone').textContent === 'On')
  expect(button('Install SPID')).toBeDefined()
  await press('New clothes for everyone')
  await looked()
  expect(status()).toBe('Everybody gets their own clothes back once you save.')
  expect((button('Save and deploy') as HTMLButtonElement).disabled).toBe(false)
})

test('what is turned off and on again is as it was, and the others can follow', async () => {
  const groups = ['Jarls', 'Guards'].map((name) => ({ name, npcs: 150 }))
  const sent = await made(() => ({ ...PLAN, groups }))
  const rules = async () => {
    await looked()
    return sent.at(-1)!.rules.map(({ name, kinds }) => [name, ...kinds])
  }
  await open('Guards')
  await press('New clothes for Guards')
  await choose('Clothes for Guards', 'Robes')
  await press('New clothes for Guards')
  expect(await rules()).toEqual([])
  await press('New clothes for Guards')
  expect(await rules()).toEqual([['Guards', 'robes']])
  await open('Everyone')
  await press('New clothes for everyone')
  expect(await rules()).toEqual([])
  await press('Dress everyone')
  expect(await rules()).toEqual([['Jarls'], ['Guards', 'robes']])
  await open('Jarls')
  await press('New clothes for Jarls')
  await open('Everyone')
  await press('New clothes for everyone')
  await press('New clothes for everyone')
  expect(await rules()).toEqual([['Guards', 'robes']])
  await press('Dress the others too')
  expect(await rules()).toEqual([['Jarls'], ['Guards', 'robes']])
  expect(button('Dress the others too')).toBeUndefined()

  // A mod that Atrium is not sure about can be chosen as soon as somebody says what it is.
  await sort('Odd', 'Fine clothes')
  await press('Clothes of Odd')
  await press('Clothes of Odd')
  expect(chosen('What Odd is')).toEqual(['Fine clothes'])
  await open('Guards')
  expect(tile('Mods for Guards', 'Odd').textContent).toContain('3 fine clothes')
})

/** One mod with clothes that have pictures, and three people. */
const SHOP: Clothing = {
  ...PLAN,
  everyone: PLAN.everyone.slice(1).map((one) => ({ ...one, uniform: true })),
  mods: [
    {
      ...{ name: 'Shop.esp', game: false, worn: 0, kinds: { fine: 3 } },
      ...{ unsure: { 'nothing says if it is fine or simple': 1, 'it is a hat': 1 } },
      clothes: {
        fine: [
          { id: '0x1~Shop.esp', name: 'SilkDressOutfit' },
          { id: '0x2~Shop.esp', name: 'Silk Dress Set' },
          { id: '0x3~Shop.esp', name: 'Velvet Coat' },
        ],
      },
      unsorted: {
        'nothing says if it is fine or simple': [{ id: '0x4~Shop.esp', name: 'Coat' }],
        'it is a hat': [{ id: '0x5~Shop.esp', name: 'Hat' }],
      },
    },
  ],
  plan: {
    problems: [],
    npcs: [
      { ...{ id: '1', other_records: ['2'], name: 'Hilde', woman: true }, rule: 'Guards' },
      { ...{ id: '3', other_records: [], name: 'Olaf', woman: false }, rule: 'Guards' },
    ].map((one) => ({ ...one, gets: { id: '0x3~Shop.esp', name: 'VelvetCoatSet' } })),
    not: [
      {
        ...{ id: '4', other_records: [], name: 'Lydia', rule: 'Guards' },
        why: 'can follow you, and keeps the gear that you give',
      },
    ],
  },
}
const pictured = (name: string) =>
  [...document.querySelectorAll('.at-pane :is(li, button):has(> .picture)')]
    .find((tile) => tile.querySelector('.name')?.textContent === name)
    ?.querySelector('img')
    ?.getAttribute('src')

test('clothes can be turned around in 3D, and without it the picture stays', async () => {
  const asked: object[] = []
  let answer: object = { why: 'has a mesh that this cannot read' }
  await made(
    () => SHOP,
    undefined,
    (of) => (asked.push(of), answer),
  )
  await press('Dress everyone')
  await open('Guards')
  await choose('Clothes for Guards', 'Your pick')
  await until(() => pictured('Velvet Coat'))
  await press('Turn Velvet Coat around')
  const id = '0x3~Shop.esp'
  await until(() => text('.turned [role=status]').startsWith('It has a mesh'))
  expect(asked).toMatchObject([{ thing: id, woman: true }])
  expect(text('.turned h2')).toBe('Velvet Coat')
  expect(document.querySelector('.turned .picture > img')!.getAttribute('src')).toBe('women ' + id)
  // This is not a choice.
  expect(chosen('Outfits for Guards')).toEqual([])
  // There is no 3D in this test, like on an old computer.
  answer = { shapes: [], textures: [] }
  const { getContext } = HTMLCanvasElement.prototype
  HTMLCanvasElement.prototype.getContext = () => null
  await choose('Who wears it', 'On men')
  await until(() => text('.turned [role=status]').startsWith('This computer cannot'))
  expect(asked[1]).toMatchObject({ thing: id, woman: false })
  await act(async () => document.querySelector<HTMLElement>('.turned footer button')!.click())
  expect(document.querySelector('.turned')).toBeNull()
  HTMLCanvasElement.prototype.getContext = getContext
})

test('the keyboard stays on clothes when their picture arrives', async () => {
  let arrive = () => {}
  const wait = new Promise<void>((done) => (arrive = done))
  const views = (id: string) => ({ id, women: 'women ' + id, men: null, why: null })
  await made(
    () => SHOP,
    (things) => wait.then(() => things.map(views)),
  )
  await press('Dress everyone')
  await open('Guards')
  await choose('Clothes for Guards', 'Your pick')
  const coat = tile('Outfits for Guards', 'Velvet Coat')
  await act(async () => coat.focus())
  await act(async () => arrive())
  await until(() => pictured('Velvet Coat'))
  expect(button('Turn Velvet Coat around')).toBeDefined()
  expect(document.activeElement).toBe(coat)
})

test('a group says who keeps their own clothes, and why', async () => {
  const plan = PLAN.plan!
  const why = 'can follow you, and keeps the gear that you give'
  const not = [{ id: '0x900', other_records: [], name: 'Lydia', rule: 'Guards', why }]
  const coat = { id: '0x3~Shop.esp', name: 'Velvet Coat' }
  await made(({ rules }) => {
    const npcs = plan.npcs.slice(0, 100).flatMap((one) => {
      const own = rules.find(({ who }) => who.npcs?.includes(one.id))
      const rule = own?.name ?? 'Guards'
      return own || rules.some(({ name }) => name === rule)
        ? [{ ...one, rule, group: 'Guards', or: own?.outfits?.[0] === coat.id ? [coat] : [] }]
        : []
    })
    return { ...SHOP, groups: PLAN.groups, plan: { ...plan, npcs, not } }
  })
  await press('Dress everyone')
  await looked()
  await open('Guards')
  const kind = 'These mods have nothing of the kind that they wear now'
  expect(text('.at-pane .part')).toContain(
    `Who keeps their own clothesCan follow you, and keeps the gear that you give: 1 person. ${kind}: 49 people.`,
  )
  expect(lines()[0]).toEqual(['Guard 0', 'Plate'])
  // Somebody with clothes of their own is still one of the group, and first in its list.
  await press('Guard 3')
  await press('Choose clothes: Guard 3')
  await choose('Clothes for Guard 3', 'Silk Dress')
  await looked()
  await open('Guards')
  expect(text('.at-pane .part')).toContain(`${kind}: 49 people.`)
  expect(text('.at-pane')).toContain('People100 of 150 people')
  expect(lines()[0]).toEqual(['Guard 3', 'Own choice: Plate'])
  await act(async () => document.querySelector<HTMLElement>('.people button')!.click())
  await until(() => document.querySelector('.card .gets'))
  expect(text('.card .gets')).toBe('Plate')
  await find('guard 3')
  expect(lines()[0]).toEqual(['Guard 3 (Guards)', 'Own choice: Plate'])
  // They keep it if all others get their own clothes back.
  await open('Guards')
  await press('New clothes for Guards')
  const left = 'They wear their own clothes from the game. Those below have a choice of their own.'
  expect(text('.at-pane')).toContain(left)
  await looked()
  expect(lines()).toEqual([['Guard 3', 'Own choice: Plate']])
  expect(text('.at-pane')).toContain(left)
  await press('New clothes for Guards')
  await open('Guard 3')
  await choose('Clothes for Guard 3', 'Velvet Coat')
  await looked()
  await open('Guards')
  expect(lines()[0]![1]).toBe('Own choice, one of these: Plate, Velvet Coat')
  // With a kind of their own they all get it, or the program says why not.
  await choose('Clothes for Guards', 'Fine clothes')
  await looked()
  expect(text('.at-pane .part')).not.toContain(kind)
})

test('a crowd with a choice of its own gets each outfit once, and whoever it is made from counts', async () => {
  const coat = { id: '0x3~Shop.esp', name: 'Velvet Coat' }
  const dress = { id: '0x1~Shop.esp', name: 'Silk Dress' }
  const shield = { id: '0x9~Skyrim.esm', name: 'Shield' }
  await made(({ rules }) => {
    const own = rules.find(({ who }) => who.npcs)?.name
    const one = { name: 'Bandit', other_records: [], rule: own ?? 'Guards', group: 'Guards' }
    const npcs = [
      { ...one, id: '1', gets: coat, or: [dress] },
      { ...one, id: '2', gets: dress, or: [coat] },
      // Only one of her records is in a group.
      { ...one, id: '3', other_records: ['4'], name: 'Ulfa', gets: coat, keeps: [shield] },
      { ...one, id: '4', other_records: ['3'], name: 'Ulfa', group: undefined, gets: coat },
    ]
    const groups = [{ name: 'Guards', npcs: 9 }]
    const plan = { problems: [], npcs, not: [], as_picked: { Guards: 2 } }
    return { ...SHOP, groups, plan }
  })
  await press('Dress everyone')
  await looked()
  await open('Guards')
  // Two more change with those who are there, so only three do not.
  expect(text('.at-pane .part')).toContain('that they wear now: 3 people.')
  expect(text('.at-pane')).toContain('People6 of 9 people')
  await press('Bandit')
  await press('Choose clothes: Bandit')
  await choose('Clothes for Bandit', 'Velvet Coat')
  await looked()
  await open('Guards')
  const both = 'Own choice: Velvet Coat and Own choice: Silk Dress'
  expect(lines()[0]!.slice(0, 2)).toEqual(['Bandit', both])
  await press('Bandit')
  await until(() => document.querySelector('.card .gets'))
  expect(text('.gets')).toBe('Own choice: Velvet Coat1 personOwn choice: Silk Dress1 person')
  await find('ulfa')
  expect(lines()).toHaveLength(1)
  expect(lines()[0]![0]).toBe('Ulfa (Guards)')
  await press('Ulfa (Guards)')
  await until(() => document.querySelector('.card .gets'))
  // The picture is of the coat alone.
  expect(labelled('Turn Velvet Coat around')).toBeTruthy()
})

test('one person can get exactly one outfit, by its picture', async () => {
  const sent = await made(() => SHOP)
  await press('Dress everyone')
  await looked()
  await open('Guards')
  expect(lines()[0]).toEqual(['Hilde', 'Velvet Coat'])
  await press('Hilde')
  await press('Choose clothes: Hilde')
  expect(text('.at-logbar h2')).toBe('Hilde')
  const all = () => [...labelled('Clothes for Hilde').querySelectorAll('.name')]
  // A coat that is there as a piece and as an outfit is one, and a hat alone is no outfit.
  expect(all().map((name) => name.textContent)).toEqual([
    ...['Automatic', 'Silk Dress', 'Velvet Coat', 'Coat'],
  ])
  await until(() => pictured('Silk Dress'))
  expect(pictured('Silk Dress')).toBe('women 0x1~Shop.esp')
  await choose('Clothes for Hilde', 'Silk Dress')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([
    { name: 'Hilde', who: { npcs: ['1', '2'] }, mods: [], kinds: [], outfits: ['0x1~Shop.esp'] },
    SHOP.everyone[0],
  ])
  // It is in the list at the left, and stays when all others get their own clothes back.
  await open('Everyone')
  await press('New clothes for everyone')
  expect(text('.at-pane')).toContain('Hilde keeps what you chose')
  // One more press, and nobody has anything. It comes back with all others.
  await press('Turn off too')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
  await press('Dress everyone')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Hilde', 'Guards'])
  await press('New clothes for everyone')
  await open('Hilde')
  expect(chosen('Clothes for Hilde')).toEqual(['Silk Dress'])
  await choose('Clothes for Hilde', 'Automatic')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])

  // What is only made for women is not for men, and who can follow is not dressed yet.
  await press('Dress everyone')
  await looked()
  await open('Guards')
  await press('Olaf')
  await press('Choose clothes: Olaf')
  await until(() => tile('Clothes for Olaf', 'Silk Dress').disabled)
  expect(tile('Clothes for Olaf', 'Silk Dress').dataset.hint).toBe('It is only made for women')
  await open('Guards')
  await press('Lydia')
  await press('Choose clothes: Lydia')
  expect(text('.at-pane')).toContain('Can follow you, and keeps the gear that you give.')
  expect(button('Dress followers too')).toBeDefined()
})

test('what somebody takes back does not come again with the others', async () => {
  const hilde = {
    ...{ name: 'Hilde', who: { npcs: ['0x1~Skyrim.esm'] }, mods: [], kinds: [] },
    outfits: ['0x2~Shop.esp'],
  }
  const saved = { rules: [hilde], clothes: {} }
  const sent = await made(() => ({ ...SHOP, saved, needed: false }))
  const names = async () => {
    await looked()
    return sent.at(-1)!.rules.map(({ name }) => name)
  }
  await until(() => text('.at-pane').includes('Hilde keeps what you chose'))
  await press('Turn off too')
  expect(await names()).toEqual([])
  await press('Undo changes')
  expect(await names()).toEqual(['Hilde'])
  await open('Hilde')
  await choose('Clothes for Hilde', 'Automatic')
  expect(await names()).toEqual([])
  await open('Everyone')
  await press('New clothes for everyone')
  expect(await names()).toEqual(['Guards'])
})

test('a group can wear what was picked for it, and single clothes can be for nobody', async () => {
  const sent = await made(() => SHOP)
  const rule = async () => {
    await looked()
    return sent.at(-1)!.rules[0]
  }
  await press('Dress everyone')
  await open('Guards')
  await choose('Clothes for Guards', 'Your pick')
  expect(text('.at-pane')).toContain('Nothing changes before that.')
  expect(await rule()).toEqual(SHOP.everyone[0])
  await choose('Outfits for Guards', 'Velvet Coat')
  await choose('Outfits for Guards', 'Coat')
  const own = { ...SHOP.everyone[0], mods: [] }
  expect(await rule()).toEqual({ ...own, outfits: ['0x3~Shop.esp', '0x4~Shop.esp'] })
  expect(text('.at-pane')).toContain('so each hold gets one of these.')
  await choose('Outfits for Guards', 'Coat')
  await open('Everyone')
  await looked()
  expect(lines('Groups')).toEqual([['Guards', 'Your pick, 1 outfit', '2 of 150 people']])
  // Back and forth, nothing is lost.
  await open('Guards')
  await choose('Clothes for Guards', 'Fine clothes')
  expect(await rule()).toEqual({ ...SHOP.everyone[0], kinds: ['fine'] })
  await choose('Clothes for Guards', 'Your pick')
  expect(await rule()).toEqual({ ...own, kinds: [], outfits: ['0x3~Shop.esp'] })
  await choose('Outfits for Guards', 'Velvet Coat')
  expect(await rule()).toEqual({ ...SHOP.everyone[0], kinds: ['fine'] })

  await open('Your mods')
  await press('Shop')
  expect(tile('Fine clothes of Shop', 'Velvet Coat').textContent).toContain('For 2 people')
  await choose('Fine clothes of Shop', 'Silk Dress')
  expect(tile('Fine clothes of Shop', 'Silk Dress').textContent).toContain('Nobody wears it')
  await type(select('What Hat is'), 'simple')
  await looked()
  const clothes = { '0x1~Shop.esp': null, '0x2~Shop.esp': null, '0x5~Shop.esp': 'simple' }
  expect(sent.at(-1)!.clothes).toEqual(clothes)
  await open('Guards')
  expect(tile('Clothes for Guards', 'Fine clothes').textContent).toContain('1 outfit')
  expect(tile('Clothes for Guards', 'Simple clothes').textContent).toContain('1 outfit')
  await open('Your mods')
  await press('Shop')
  await choose('Fine clothes of Shop', 'Silk Dress')
  await type(select('What Hat is'), '')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({})
})

test('a cloak goes over what was picked, or over their own clothes', async () => {
  const shop = SHOP.mods.at(-1)!
  const cloak = { id: '0x6~Shop.esp', name: 'Fur Cloak' }
  const cape = { id: '0x7~Shop.esp', name: 'Red Cape' }
  const why = 'nothing says if it is fine or simple'
  const unsorted = { ...shop.unsorted, [why]: [...shop.unsorted![why]!, cloak, cape] }
  const mods = [
    ...SHOP.mods.slice(0, -1),
    { ...shop, title: 'The Shop', unsorted, cloaks: [cloak, cape] },
  ]
  const sent = await made(() => ({ ...SHOP, mods }))
  const picked = async () => {
    await looked()
    return sent.at(-1)!.rules[0]!.outfits
  }
  await press('Dress everyone')
  await looked()
  await open('Guards')
  await choose('Clothes for Guards', 'Your pick')
  // It is no outfit of its own.
  expect(choices('Outfits for Guards').join()).not.toContain('Cloak')
  expect(choices('Cloak for Guards')).toEqual(['None', 'Fur CloakThe Shop', 'Red CapeThe Shop'])
  await choose('Cloak for Guards', 'Fur Cloak')
  expect(await picked()).toEqual([cloak.id])
  expect(text('.at-pane')).toContain('with the cloak over them')
  await choose('Outfits for Guards', 'Velvet Coat')
  await choose('Cloak for Guards', 'Red Cape')
  expect(await picked()).toEqual(['0x3~Shop.esp', cloak.id, cape.id])
  expect(tile('Clothes for Guards', 'Your pick').textContent).toContain('1 outfit, 2 cloaks')
  await choose('Cloak for Guards', 'None')
  expect(await picked()).toEqual(['0x3~Shop.esp'])
  // One person has one cloak at most.
  await press('Hilde')
  await press('Choose clothes: Hilde')
  await choose('Cloak for Hilde', 'Red Cape')
  await choose('Cloak for Hilde', 'Fur Cloak')
  expect(await picked()).toEqual([cloak.id])
  expect(chosen('Clothes for Hilde')).toEqual(['Their own clothes'])
  await choose('Cloak for Hilde', 'None')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Guards'])
  await open('Your mods')
  await press('The Shop')
  expect(text('.at-pane')).toContain('Nobody gets one by itself.')
})

test('revealing clothes can stay away, and one of them can come back', async () => {
  const [shop] = SHOP.mods
  const dress = shop!.clothes!.fine!.slice(0, 2)
  const sent = await made((rules) => {
    const left = dress.filter(({ id }) => rules.covered && !rules.clothes[id])
    const bare = left.map((one) => ({ ...one, men: false, women: true }))
    const keeps = [{ id: '0x8~Shop.esp', name: 'Shield' }]
    const npcs = SHOP.plan!.npcs.map((one) => ({ ...one, keeps }))
    return { ...SHOP, plan: { ...SHOP.plan!, bare, npcs } }
  })
  await press('Dress everyone')
  await looked()
  await press('No revealing clothes')
  await looked()
  expect(sent.at(-1)!.covered).toBe(true)
  await open('Guards')
  expect(lines()[0]).toEqual(['Hilde', 'Velvet Coat. Keeps Shield'])
  expect(tile('Clothes for Guards', 'Fine clothes').textContent).toContain('1 outfit')
  await choose('Clothes for Guards', 'Your pick')
  expect(tile('Outfits for Guards', 'Silk Dress').textContent).toContain('Covers too little')
  expect(tile('Outfits for Guards', 'Velvet Coat').textContent).not.toContain('Covers')
  await open('Everyone')
  await press('1 outfit stays away')
  const label = 'Clothes that cover too little'
  expect(text('.at-logbar h2')).toBe(label)
  expect(tile(label, 'Silk Dress').textContent).toContain('Only on women')
  expect(chosen(label)).toEqual([])
  await choose(label, 'Silk Dress')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({ '0x1~Shop.esp': 'fine', '0x2~Shop.esp': 'fine' })
  expect(chosen(label)).toEqual(['Silk Dress'])
  await choose(label, 'Silk Dress')
  await looked()
  expect(sent.at(-1)).toMatchObject({ clothes: {}, covered: true })

  // The page of its mod says it too, and can bring it back.
  await open('Your mods')
  await press('Shop')
  expect(chosen('Fine clothes of Shop')).toEqual(['Velvet Coat'])
  expect(tile('Fine clothes of Shop', 'Silk Dress').textContent).toContain('Covers too little')
  await choose('Fine clothes of Shop', 'Silk Dress')
  await looked()
  expect(chosen('Fine clothes of Shop')).toEqual(['Silk Dress', 'Velvet Coat'])
  await open('Everyone')
  await press('New clothes for everyone')
  await looked()
  expect(button('Undo changes')).toBeUndefined()
  await press('No revealing clothes')
  await looked()
  expect(sent.at(-1)!.covered).toBeUndefined()
})

test('what comes back stays what the user said of its mod, and each mod has its own', async () => {
  const [shop] = SHOP.mods
  const other = { id: '0x1~Other.esp', name: 'SilkDress' }
  const mods = [shop!, { ...shop!, name: 'Other.esp', clothes: { fine: [other] }, unsorted: {} }]
  const coat = { id: '0x4~Shop.esp', name: 'Coat' }
  const sent = await made((rules) => {
    const all = [...shop!.clothes!.fine!.slice(0, 2), coat, other]
    const left = all.filter(({ id }) => rules.covered && !rules.clothes[id])
    const bare = left.map((one) => ({ ...one, men: true, women: true }))
    return { ...SHOP, mods, plan: { ...SHOP.plan!, bare } }
  })
  await press('Dress everyone')
  await looked()
  await open('Your mods')
  await press('Shop')
  await choose('What Shop is', 'Robes')
  await looked()
  await open('Everyone')
  await press('No revealing clothes')
  await looked()
  await press('3 outfits stay away')
  const label = 'Clothes that cover too little'
  await choose(label, 'Coat')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({ 'Shop.esp': 'robes', [coat.id]: 'robes' })
  expect(chosen(label)).toEqual(['Coat'])
  await open('Everyone')
  expect(button('2 outfits stay away')).toBeTruthy()
  // Without anybody to dress, nothing is known about it.
  await press('New clothes for everyone')
  await looked()
  expect(text('.at-pane')).not.toMatch(/stay away$|may be worn/)
})

test('what is for nobody is for nobody, also if somebody has it already', async () => {
  const gets = { id: '0x3~Shop.esp', name: 'Velvet Coat' }
  const bandit = (id: string, woman: boolean) => ({
    ...{ id, other_records: [], name: 'Bandit', woman, rule: 'Guards', gets },
  })
  const [shop] = SHOP.mods
  const lace = 'it looks like something for the night, for swimming or below clothes'
  const both = {
    'nothing says if it is fine or simple': [
      { id: '0x4~Shop.esp', name: 'Coat' },
      { id: '0x9~Shop.esp', name: 'CoatOutfit' },
    ],
  }
  const furs = ['0x6~Shop.esp', '0x7~Shop.esp'].map((id) => ({ id, name: 'Fur Armor' }))
  const mods = [
    {
      ...shop!,
      unsure: { ...shop!.unsure, [lace]: 1 },
      clothes: { ...shop!.clothes, light: furs },
      unsorted: {
        ...shop!.unsorted,
        [lace]: [{ id: '0x8~Shop.esp', name: 'Lace' }],
        ...both,
      },
    },
  ]
  const problem = 'Rule "Bandit": You said that Velvet Coat is for nobody.'
  const npcs = [bandit('1', false), bandit('2', true)]
  const plan = { problems: [problem], npcs, not: [] }
  const sent = await made(() => ({ ...SHOP, mods, plan }))
  await press('Dress everyone')
  await looked()
  await open('Guards')
  await press('Bandit')
  await press('Choose clothes: Bandit')
  // They are men and women, so nothing is only for the others.
  await until(() => pictured('Silk Dress'))
  expect(tile('Clothes for Bandit', 'Silk Dress').disabled).toBe(false)
  // Two with one name are two, and several people can have several outfits.
  const names = [...labelled('Clothes for Bandit').querySelectorAll('.name')]
  expect(names.filter(({ textContent }) => textContent === 'Fur Armor')).toHaveLength(2)
  await choose('Clothes for Bandit', 'Silk Dress')
  await choose('Clothes for Bandit', 'Velvet Coat')
  await choose('Clothes for Bandit', 'Silk Dress')
  await looked()
  expect(sent.at(-1)!.rules[0]!.outfits).toEqual(['0x3~Shop.esp'])

  await open('Your mods')
  await press('Shop')
  await choose('Fine clothes of Shop', 'Velvet Coat')
  await looked()
  await open('Bandit')
  expect(tile('Clothes for Bandit', 'Velvet Coat').textContent).toContain('You left it out')
  expect(text('.at-pane .part li')).toBe('You said that Velvet Coat is for nobody.')

  // A word about the whole mod is also about what nobody was sure of, but not about underwear.
  await open('Your mods')
  await press('Shop')
  await type(select('What Coat is'), 'heavy')
  await sort('Shop', 'Robes')
  // What was said about it is still there after it was for nobody, for the piece and the outfit.
  const coats = () => ['0x4~Shop.esp', '0x9~Shop.esp'].map((id) => sent.at(-1)!.clothes[id])
  await choose('Heavy armour of Shop', 'Coat')
  await looked()
  expect(coats()).toEqual([null, null])
  await choose('Heavy armour of Shop', 'Coat')
  await looked()
  expect(coats()).toEqual(['heavy', 'heavy'])
  expect(chosen('Robes of Shop')).toEqual(['Fur Armor', 'Fur Armor', 'Silk Dress'])
  expect(tile('Robes of Shop', 'Velvet Coat').textContent).toContain('Nobody wears it')
  expect(select('What Lace is').value).toBe('')
  await open('Your mods')
  expect(wardrobe()[0]).toEqual([
    'Shop',
    `1 heavy armour, 3 robes. Not sure about 1: it is a hat. Not sure about 1: ${lace}.`,
  ])
})

test('the card of a bandit shows what each of those wears that the game makes of it', async () => {
  const coat = { id: '0x3~Shop.esp', name: 'VelvetCoatSet' }
  const others = [{ id: '0x2~Shop.esp', name: 'Silk Dress' }]
  const bandit = (id: string, name: string, or: { id: string; name: string }[]) => ({
    ...{ id, other_records: [], name, rule: 'Guards', gets: coat, or },
  })
  const npcs = [
    bandit('1', 'Bandit', others),
    bandit('2', 'Bandit', []),
    bandit('3', 'Orc', others),
  ]
  await made(() => ({ ...SHOP, plan: { problems: [], npcs, not: [] } }))
  await press('Dress everyone')
  await looked()
  await open('Guards')
  expect(lines()[0]).toEqual(['Bandit', 'Velvet Coat and Silk Dress', '2 people'])
  await press('Bandit')
  expect(text('.gets')).toBe('Velvet Coat2 peopleSilk DressSome of them')
  await press('Orc')
  expect(text('.gets')).toBe('Velvet CoatMany of themSilk DressSome of them')
  expect(document.querySelectorAll('.card .picture')).toHaveLength(2)
})

test('a picture that cannot be drawn now is drawn later', async () => {
  let ready = false
  const draw = (things: string[]) => {
    if (!ready) throw { code: 'BUSY', message: 'Wait.' }
    return things.map((id) => ({ id, women: 'one ' + id, men: 'one ' + id, why: null }))
  }
  await made(() => SHOP, draw)
  await open('Your mods')
  await wait()
  expect(pictured('Shop')).toBeUndefined()
  ready = true
  await press('Shop')
  await until(() => pictured('Velvet Coat'))
  expect(pictured('Silk Dress')).toBe('one 0x1~Shop.esp')
})

test('the arrow keys go through the tiles, and the Tab key stops once', async () => {
  await made(() => SHOP)
  await press('Dress everyone')
  await looked()
  await open('Guards')
  const stops = () =>
    [...labelled('Clothes for Guards').querySelectorAll<HTMLElement>('[tabindex="0"]')].map(
      (tile) => tile.querySelector('.name')!.textContent,
    )
  expect(stops()).toEqual(['Automatic'])
  tile('Clothes for Guards', 'Automatic').focus()
  const key = (key: string) =>
    act(async () => {
      document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
    })
  await key('ArrowRight')
  // What cannot be chosen is no stop.
  expect(stops()).toEqual(['Fine clothes'])
  await key('ArrowLeft')
  await key('ArrowLeft')
  expect(stops()).toEqual(['Your pick'])
})

test('a failure is in the window, and can be tried again', async () => {
  await made(() => 'Data is damaged.')
  expect(status()).toBe('Data is damaged.')
  expect(button('Try again')).toBeDefined()
  expect(state()).toBe('Ready')
})

test('a list that the program refuses can be cleared', async () => {
  const sent = await made(({ rules }) => (rules.length ? 'Kind "fine" is unknown.' : PLAN))
  await sort('Odd', 'Fine clothes')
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
  expect(status()).toBe('This profile has no mods.')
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
  await start()
  await press('Close')
  expect(document.querySelector('.at-bench')).toBeNull()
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
  expect(state()).toBe('Not used yet')
})

test('a press on a name says who decides what somebody wears', async () => {
  await start()
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  const card = () => text('[aria-label="About First of the Guards"]')
  const name = 'First of the Guards'
  await open('Guards')
  await press(name)
  await until(() => card().startsWith('Clothes'))
  const later = 'This is how it is now. After you save:'
  const gets = 'Silk.esp, Wool.esp. Keeps ShieldMany of themRobeSome of them'
  expect(card()).toBe('ClothesRags, their own' + 'Choose clothesNever change' + later + gets)
  await press('Save and deploy')
  await until(() => status().endsWith('it is saved.'))
  await press(name)
  await press(name)
  await until(() => card().startsWith('Clothes'))
  const own = 'Silk.esp, Wool.esp, from NPC clothing, with a chance of 49%'
  expect(card()).toBe(`Clothes${own}. Else Rags, their ownChoose clothesNever change${gets}`)
  await press(name)
  expect(document.querySelector('.card')).toBeNull()
})
