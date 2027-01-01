import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { AppProps } from '../App'
import type { Clothing, ClothingRules, ClothingTypes, Garment } from '../clothing'
import type { LooksPlayed } from '../looks'
import type { TagNames } from '../people'
import type { Desk } from '../requests'
import type { NexusSource } from '../types'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
  hold,
  isOff,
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
import { takes } from '../features/Kinds'
import { nexus } from './site'

app.own = true

const DISTRIBUTOR = 'SKSE/Plugins/po3_SpellPerkItemDistributor.dll'
const INI = '~Atrium clothing_DISTR.ini'
const data = (file: string) => join(app.dir, 'test-data', file)
const read = () => readFileSync(data(INI), 'utf8')
const status = () => text('.at-bench :is(footer, .none) > [role=status]')
/** What Tools says about it. */
const state = () => text('.at-toollist [data-id]:has([aria-label="Edit NPC clothing"]) .status')
const select = (label: string) => labelled<HTMLSelectElement>(label)
/** What is in the list below this title, or of all people, apart from their tags. */
const lines = (title?: string) => {
  const parts = [...document.querySelectorAll('.at-pane .part')]
  const part = title && parts.find((part) => part.querySelector('h3')!.textContent === title)
  const all = part ? [...part.querySelectorAll('li')] : document.querySelectorAll('.people > li')
  return [...all].map((li) =>
    [...li.querySelectorAll(':scope > :is(span, .at-link):not(.tags)')].map((child) =>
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
    [...mod.querySelectorAll('button, .muted > span')].map((one) => one.textContent),
  )
/** Says on the page of a mod what its clothes are. */
async function sort(mod: string, kind: string) {
  await open('Your mods')
  await press(mod)
  await type(select(`Type of ${mod}`), kind)
}
async function find(name: string) {
  await open('People')
  await type(labelled('Find people or clothes'), name)
}
/** Moves a slider, and lets it go. */
const slide = (label: string, to: number) =>
  act(async () => {
    const input = labelled<HTMLInputElement>(label)
    const { set } = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!
    set!.call(input, String(to))
    for (const type of ['input', 'change']) input.dispatchEvent(new Event(type, { bubbles: true }))
  })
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
  await open('People')
  expect(lines('Factions and groups')).toEqual([
    ['Guards', 'As in General', '1 of 2 people'],
    ['Farmers', 'As in General', '1 of 2 people'],
  ])
  await find('of the')
  expect(lines()).toEqual([
    ['First of the Guards (Guards)', 'One of these, by your list: Silk.esp and Wool.esp, Robe'],
    ['First of the Farmers (Farmers)', 'One of these, by your list: Silk.esp and Wool.esp, Robe'],
    ['Second of the Farmers (Farmers)', 'Keeps their clothes: They can follow you.'],
    ['Second of the Guards (Guards)', 'Keeps their clothes: They can follow you.'],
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
  expect(text('.at-pane')).toContain('They wear their own clothes from the game.')
  await open('Guards')
  expect(chosen('Clothes for Guards')).toEqual(['As in General'])
  const go = hold('clothing')
  await choose('Clothes for Guards', 'Fine clothes')
  expect(chosen('Mods for Guards')).toEqual(['All new clothes'])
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
    'One of these, by your list: Wool.esp and fine, Robe',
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
    ['First of the Farmers (Farmers)', 'One of these, by your list: Silk.esp and Wool.esp, Robe'],
    ['Second of the Farmers (Farmers)', 'Keeps their clothes: They can follow you.'],
  ])
  await open('General')
  expect(followers()).toBe('Off')
  await press('New clothes for followers')
  await until(() => followers() === 'On')
  await until(() => status().startsWith('2 people'))
  // Both go back too, and to nothing as long as nothing is saved.
  await press('Undo changes')
  await until(() => status() === '2 mods have clothes that nobody wears yet.')
  await press('Dress everyone')
  await until(() => status().startsWith('2 people'))
  expect(followers()).toBe('Off')
  await open('Guards')
  expect(lines().map(([, , never]) => never)).toEqual([undefined, undefined])
  await press('First of the Guards')
  await press('Never change: First of the Guards')
  await until(() => status().startsWith('1 person'))
  await open('General')
  // The way to somebody whom only the player knows.
  await press('Married? Find your spouse and press Never change')
  expect(lines()).toHaveLength(4)
  await open('General')
  await press('New clothes for followers')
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
  await press('Undo changes')
  await until(() => status().endsWith('it is saved.'))
  expect(button('Can change again: First of the Guards')).toBeDefined()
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
  expect(isOff(tile('Clothes for Guards', 'Robes'))).toBe(true)
  // The keyboard gets there too, and learns why. A press changes nothing.
  tile('Clothes for Guards', 'Robes').focus()
  expect(document.activeElement).toBe(tile('Clothes for Guards', 'Robes'))
  await choose('Clothes for Guards', 'Robes')
  expect(chosen('Clothes for Guards')).not.toContain('Robes')
  expect(tile('Clothes for Guards', 'Robes').dataset.hint).toBe('These mods have no robes')
  await open('Your mods')
  const about = ['For 2 people', 'Fine clothes: 2', '1 without a type']
  expect(wardrobe()[0]).toEqual(['Silk', ...about])
  await press('Clothes of Silk')
  await press('Silk')
  expect(text('.at-pane')).toBe('Nobody gets clothes of this mod.')
  await looked()
  await open('Guards')
  expect(lines()[0]![1]).toBe('One of these, by your list: Wool.esp, Robe')
  expect(isOff(tile('Mods for Guards', 'Silk'))).toBe(true)
  await open('Your mods')
  await press('Clothes of Wool')
  await looked()
  expect(status()).toBe('Nobody gets new clothes with this list.')
  await open('General')
  expect(text('.at-pane .part li')).toBe('There is no mod with clothes.')
  // The list can be saved all the same, for when these clothes are back.
  expect(button('Save and deploy')).toBeDefined()
  await press('New clothes for everyone')
  await looked()
  expect(status()).toBe('No mod has clothes that nobody wears yet. Install one first.')
  expect((button('Dress everyone') as HTMLButtonElement).disabled).toBe(true)
  await open('Your mods')
  await press('Clothes of Silk')
  await sort('Silk', 'robes')
  await open('Guards')
  await press('New clothes for Guards')
  await looked()
  expect(lines()[0]![1]).toBe('One of these, by your list: Silk.esp, Robe')
  // What the user says about a mod counts for all of it.
  expect(tile('Clothes for Guards', 'Robes').textContent).toContain('3 outfits')
  expect(isOff(tile('Clothes for Guards', 'Fine clothes'))).toBe(true)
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

const TYPES: ClothingTypes = {
  mains: [
    ...['heavy Heavy armor', 'light Light armor', 'strong Strong armor', 'robes Robes'],
    ...['fine Fine clothes', 'simple Simple clothes', 'hats Hats and hoods', 'cloaks Cloaks'],
    'under Underwear and nightwear',
  ].map((one) => {
    const [id, ...name] = one.split(' ')
    return { id: id!, name: name.join(' '), top: ['hats', 'cloaks'].includes(id!) }
  }),
  styles: [
    { id: 'elven', name: 'Elven', of: ['heavy', 'light'] },
    { id: 'mage', name: 'Mage', of: ['robes'] },
    { id: 'mask', name: 'Mask', of: ['hats'] },
  ],
}
/** This many things of a mod. */
const some = (n: number, mod: string, name: string): Garment[] =>
  Array.from({ length: n }, (_, i) => ({ id: `0x9${name}${i}~${mod}`, name: `${name} ${i}` }))
const things = { clothes: {}, unsorted: {}, left_out: 0 }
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
  types: TYPES,
  mods: [
    {
      ...{ ...things, name: 'Skyrim.esm', game: true, worn: 900 },
      clothes: { fine: some(9, 'Skyrim.esm', 'Fine') },
    },
    {
      ...{ ...things, name: 'Worn.esp', game: false, worn: 1 },
      clothes: { heavy: some(1200, 'Worn.esp', 'Plate') },
    },
    {
      ...{ ...things, name: 'New.esp', game: false, worn: 0 },
      clothes: { strong: some(1, 'New.esp', 'Glass'), robes: some(2, 'New.esp', 'Robe') },
    },
    {
      ...{ ...things, name: 'Odd.esp', game: false, worn: 0 },
      unsorted: { 'nothing in its name says what it is': some(3, 'Odd.esp', 'Odd') },
    },
    { ...things, name: 'Sword.esp', game: false, worn: 0 },
  ],
  npcs: [],
  plan: {
    problems: [],
    npcs: Array.from({ length: 150 }, (_, i) => ({
      id: `0x${i}`,
      other_records: [],
      name: `Guard ${i}`,
      rule: 'General',
      group: 'Guards',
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
  more: Partial<AppProps> = {},
) {
  const sent: ClothingRules[] = []
  const ask = (async (type: string, body: { rules: ClothingRules }) => {
    if (type === 'clothing') {
      sent.push(body.rules)
      const is = plan(body.rules)
      if (typeof is === 'string') throw { code: 'CLOTHING', message: is }
      return body.rules.rules.length || body.rules.general
        ? is
        : { ...is, plan: null, needed: !!is.saved }
    }
    if (type === 'clothingPictures') return draw((body as unknown as { things: string[] }).things)
    if (type === 'clothingModel') return model!(body)
    if (type === 'clothingPlayed') return played
    if (type === 'keepClothing') throw { code: 'CLOTHING', message: 'The disk is full.' }
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await dispatch({ type: 'load' })
  await deployed()
  await show({ desk: { ...desk, ask }, ...more })
  return sent
}

test('whoever has no mod with clothes is led to the clothes on Nexus Mods', async () => {
  const site = nexus()
  await made(() => ({ ...PLAN, mods: [] }), undefined, undefined, { nexus: site.api })
  expect(status()).toBe('No mod in this profile has clothes. Install one first.')
  expect(text('.at-pane')).toContain('Install a mod with clothes first.')
  expect(button('Dress everyone')).toBeUndefined()
  await press('Browse mods')
  await wait(420)
  const categories = ['Armour', 'Clothing and Accessories']
  expect(site.asked.at(-1)).toMatchObject({ categories, since: null, text: '' })
  expect(text('nav [aria-current]')).toContain('Browse')
})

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
  await press('Close')
  played = { ...played, people: 1, such_as: ['Hulda'] }
  await press('Run NPC clothing')
  await until(() => !!last()?.includes('Hulda near you had new clothes.'))
  await press('Close')
  // The log can also name a child, and nothing here ever does.
  played = {
    ...played,
    naked: [
      { file: 'Bath House_DISTR.ini', names: ['Dorthe', 'Guard 3'] },
      { file: 'Kids_DISTR.ini', names: ['Dorthe'] },
    ],
    refused: ['Guard 5'],
    near: ['Guard 7', 'Dorthe', 'Guard 3'],
  }
  await press('Run NPC clothing')
  await until(() => !!last()?.includes('nothing on'))
  const wins = 'had nothing on, because of an empty outfit from Bath House. '
  expect(last()).toContain(wins + 'Press a name')
  expect(last()).toContain('not made for their race')
  expect(last()).not.toMatch(/Dorthe|Kids/)
  await press('Guard 5')
  await press('Choose clothes: Guard 5')
  expect(labelled('Clothes for Guard 5')).toBeTruthy()
  await open('People')
  expect(text('.at-pane h3')).toBe('Near you in your last game')
  const near = [...document.querySelector('.at-pane .people')!.querySelectorAll('.at-link')]
  expect(near.map((one) => one.textContent)).toEqual(['Guard 7', 'Guard 3'])
  played = null
})

test('it says when a fault of the last game is repaired already', async () => {
  const at = Date.now()
  const naked = [{ file: 'Bath House_DISTR.ini', names: ['Guard 3'] }]
  played = { at, people: 0, such_as: [], problems: [], notes: [], naked }
  const saved = { rules: [PLAN.everyone[1]!], clothes: {} }
  let is: Clothing = { ...PLAN, saved }
  await made(() => is)
  const says = (words: string) =>
    until(() => !!document.querySelector('.at-pane')?.textContent!.includes(words))
  await says('have clothes again once you save')
  for (const [next, words] of [
    // Saved after that game, or before it.
    [{ needed: false, earlier: [{ at: at + 1, rules: saved }] }, 'from the next start of Skyrim'],
    [{ needed: false, earlier: [{ at: at - 1, rules: saved }] }, 'choose clothes that win'],
  ] as const) {
    await press('Close')
    is = { ...PLAN, saved, ...next, earlier: [...next.earlier] }
    await press('Run NPC clothing')
    await says(words)
  }
  played = null
})

test('the search in Tools finds people, and opens them in the window for their clothes', async () => {
  const names = ['Farmer 10', 'Farmer 2', 'Olaf', 'Old Farmer']
  const npcs = names.map((name, id) => ({
    ...{ id: `${id}`, other_records: [], name, woman: false },
    tags: name.includes('Farmer') ? ['farmer', 'nord'] : ['nord'],
  }))
  const tags: TagNames = { work: [['farmer', 'Farmers']], origin: [['nord', 'Nords']] }
  await made(() => ({ ...PLAN, npcs, types: { ...PLAN.types, tags } }))
  await press('Close')
  const rows = () =>
    [...document.querySelectorAll<HTMLElement>('.at-toollist .at-mod')].map((row) =>
      ['name', 'status', 'acts'].map((part) => row.querySelector('.' + part)!.textContent),
    )
  const tools = rows().length
  // One letter is in nearly every name.
  await type(query<HTMLInputElement>('[type=search]')!, 'o')
  expect(rows().some(([, status]) => status!.includes('person'))).toBe(false)
  await type(query<HTMLInputElement>('[type=search]')!, 'olaf')
  expect(rows()).toEqual([['Olaf', '1 person', 'ClothesLooks']])
  await type(query<HTMLInputElement>('[type=search]')!, 'farmer')
  expect(rows().map(([name]) => name)).toEqual(['Farmers', 'Farmer 2', 'Farmer 10', 'Old Farmer'])
  await type(query<HTMLInputElement>('[type=search]')!, 'nobody at all')
  expect(text('.at-toollist .at-none')).toBe('No tools or people match.')
  await type(query<HTMLInputElement>('[type=search]')!, 'olaf')
  await press('Clothes of Olaf')
  await until(() => labelled('Clothes for Olaf'))
  await press('Close')
  // A tag opens the list of all who have it.
  await type(query<HTMLInputElement>('[type=search]')!, 'farmers')
  expect(rows()).toEqual([['Farmers', 'Tag, 3 people', 'ClothesLooks']])
  await press('Clothes of Farmers')
  await until(() => text('.at-logbar h2') === 'People')
  expect(select('Which people').selectedOptions[0]!.text).toBe('Farmers')
  expect(lines('Individual people').map(([name]) => name)).toEqual([
    ...['Farmer 2', 'Farmer 10', 'Old Farmer'],
  ])
  await press('Close')
  await type(query<HTMLInputElement>('[type=search]')!, '')
  expect(rows()).toHaveLength(tools)
})

const GAME = { at: 2000, people: 1200, such_as: [], problems: [], notes: [] }
test.each<[string, number, Partial<LooksPlayed>, string]>([
  [
    'says once that it worked',
    1000,
    {},
    'Your changes workIn your last game, 1,200 people near you had new clothes.',
  ],
  ['says what went wrong', 1000, { people: 0, problems: ['SPID is off'] }, 'SPID is off.'],
  ['says nothing about a save after it', 3000, {}, ''],
])('the first game after a save %s', async (_, since, now, said) => {
  localStorage.setItem('atrium.clothingSince', String(since))
  played = { ...GAME, ...now }
  const saved = { rules: [PLAN.everyone[1]!], clothes: {} }
  await made(() => ({ ...PLAN, saved, needed: false }))
  // The window says it itself.
  expect(text('.at-note')).toBe('')
  await press('Close')
  await wait(100)
  expect(text('.at-note')).toContain(said)
  if (now.problems) await press('Open NPC clothing')
  else if (said) await press('Close')
  expect(text('.at-note')).toBe('')
  expect(!!document.querySelector('.at-bench')).toBe(!!now.problems)
  expect(localStorage.getItem('atrium.clothingSince')).toBe(said ? '0' : '3000')
  played = null
})

/** What the first press on the main button says. */
const ALL = { women: {}, men: {}, others: true }

test('it only offers groups that are in the game, and finds somebody in a long list', async () => {
  const sent = await made(() => PLAN)
  expect(status()).toBe('1 mod has clothes that nobody wears yet.')
  await open('Your mods')
  expect(wardrobe()).toEqual([
    ['New', 'Robes: 2', 'Strong armor: 1'],
    ['Worn', 'Heavy armor: 1,200', '1 person may wear it already'],
    ['Odd', '3 without a type'],
  ])
  await press('Dress everyone')
  await looked()
  expect(sent.at(-1)).toEqual({ rules: [], clothes: {}, general: ALL })
  expect(status()).toBe('150 people get new clothes once you save.')
  await open('Your mods')
  // No "Nobody gets it", because somebody does.
  const only = 'Only 1 person may wear it, because of the mod itself'
  expect(wardrobe()[1]).toEqual(['Worn', only, 'Heavy armor: 1,200'])
  await open('Guards')
  expect(lines()).toHaveLength(100)
  expect(text('.at-pane')).not.toContain('Who keeps their own clothes')
  await press('Show more (50)')
  expect(lines()).toHaveLength(150)
  expect(text('.at-pane')).not.toContain('Show more')
  await find('guard 149')
  expect(lines()).toEqual([['Guard 149 (Guards)', 'Plate']])
  // Another search starts at the top again.
  await find('guard')
  expect(lines()).toHaveLength(100)
  await find('Lydia')
  expect(text('.at-pane')).toBe('No adult has this name.')
  await sort('Odd', 'fine')
  await sort('Odd', '')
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
  // Saving deploys it too, so nobody has to do that first.
  await save(true)
  await show()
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

test('it says who changes with the next save, and one person can get something else', async () => {
  const sent = await made(({ turns }) => {
    const npcs = PLAN.plan!.npcs.map((one, i) =>
      i ? one : { ...one, other_records: ['0xBattle'], more: true },
    )
    const changes: Record<string, string | null> = turns
      ? { '0xBattle': 'IronArmor', '0x7': null }
      : {}
    return { ...PLAN, plan: { ...PLAN.plan!, npcs, changes } }
  })
  await press('Dress everyone')
  await looked()
  expect(status()).toBe('150 people get new clothes. Nobody changes once you save.')
  await open('Guards')
  await press('Guard 1')
  await until(() => button('Choose clothes: Guard 1'))
  expect(button('Not this one: Guard 1')).toBeUndefined()
  await press('Guard 0')
  await until(() => button('Not this one: Guard 0'))
  await press('Not this one: Guard 0')
  await looked()
  await press('Not this one: Guard 0')
  await looked()
  expect(sent.at(-1)!.turns).toEqual({ '0x0': 2, '0xBattle': 2 })
  expect(status()).toBe('150 people get new clothes. 2 people change once you save.')
  await press('2 people change')
  expect(text('.at-logbar h2')).toBe('What changes')
  expect(lines()).toEqual([
    ['Guard 0', 'Plate. Until now: Iron Armor'],
    ['Guard 7', 'Plate'],
  ])
  await press('Undo changes')
  await looked()
  expect(sent.at(-1)!.turns).toBeUndefined()
})

test('a list that was saved before comes back with one press', async () => {
  const list = (women: Record<string, number>) => ({
    ...{ rules: [], clothes: {} },
    general: { women, men: {}, others: true },
  })
  const guards = { name: 'Guards', who: { groups: ['Guards'] }, mods: ['*'], kinds: [] }
  const saved = list({})
  const earlier = [
    { at: 3e12, rules: saved },
    { at: 2e12, rules: { ...list({ fine: 40 }), rules: [guards] } },
  ]
  const asked: unknown[] = []
  await made((rules) => {
    asked.push(rules)
    return { ...PLAN, saved, earlier }
  })
  await looked()
  const all = () => [...document.querySelectorAll('.earlier li')].map((one) => one.textContent)
  // The one that is saved now is no earlier one.
  expect(all()).toHaveLength(1)
  expect(all()[0]).toContain('Your own sliders and 1 group')
  await press(document.querySelector('.earlier button')!.getAttribute('aria-label')!)
  await looked()
  expect(asked.at(-1)).toEqual(earlier[1]!.rules)
  expect(all()).toEqual([])
  await press('Undo changes')
  await looked()
  expect(asked.at(-1)).toEqual(saved)
})

test('people who share a choice count one by one', async () => {
  const both = { name: 'Hilde and Olaf', who: { npcs: ['1', '2', '3'] }, mods: ['*'], kinds: [] }
  const saved = { ...PLAN.saved, rules: [both], clothes: {} }
  const earlier = [{ at: 2e12, rules: { ...saved, clothes: { 'Shop.esp': null } } }]
  await made(() => ({ ...SHOP, saved, earlier }))
  await looked()
  expect(text('.earlier li')).toContain('2 people')
  expect(text('.at-pane')).toContain('Hilde and Olaf keep what you chose')
})

test('a mod whose list has none of its clothes says what is missing', async () => {
  const idle = [
    { name: 'Coats_DISTR.ini', title: 'Coats for Farmers', needs: ['Warm Coats.esp'] },
    { name: 'Old_DISTR.ini', needs: [] },
    {
      name: 'Hats_DISTR.ini',
      needs: ['Caps.esp', 'Hats.esp', 'Hoods.esp'],
      found: [
        { name: 'Warm Hats', on: true },
        { name: 'Hats', on: false },
        { name: 'Hoods', on: null },
      ],
    },
  ]
  const strange = { ...SHOP.mods[0]!, name: 'Kläder.esp', clothes: {}, unreadable: true }
  await made(() => ({ ...SHOP, mods: [...SHOP.mods, strange], idle }))
  await open('Your mods')
  const [other, part] = [...document.querySelectorAll('.at-pane .part')].map((e) => e.textContent)
  expect(other).toMatch(/^Mods that NPC clothing cannot use.*Kläder$/)
  expect(part).toContain('Mods that dress nobody')
  expect(part).toContain(
    'Coats for FarmersIts clothes are in Warm Coats.esp, which is in none of your mods',
  )
  expect(part).toContain(
    'Its clothes are in Caps.esp, Hats.esp and Hoods.esp. To get them, turn on Caps.esp in Plugins, turn on Hats in Mods and add Hoods to this profile',
  )
  expect(part).toContain('Old_DISTR.iniNo mod that is on has them')
})

test('a few people show what they wear, and a press opens the page of one', async () => {
  const [first, ...others] = PLAN.plan!.npcs
  let npcs = PLAN.plan!.npcs
  await made(() => ({ ...PLAN, plan: { ...PLAN.plan!, npcs } }))
  await press('Dress everyone')
  await looked()
  // All of them wear the same.
  expect(document.querySelector('.crowd')).toBeNull()
  npcs = [{ ...first!, gets: { id: '0x9~Silk.esp', name: 'Silk' } }, ...others]
  await press('New clothes for everyone else')
  await looked()
  const names = () =>
    [...document.querySelectorAll('.crowd button')].map((one) => one.getAttribute('aria-label')!)
  const some = names()
  expect(some).toHaveLength(8)
  await press('Show others')
  expect(names()).not.toEqual(some)
  await open('Guards')
  expect(names()).toEqual(some)
  // The list below has the same name.
  await act(async () => query<HTMLButtonElement>('.crowd button').click())
  await wait()
  expect(text('.at-logbar h2')).toBe(some[0])
})

test('the switch for followers moves before the program has looked again', async () => {
  await made(() => PLAN)
  await press('Dress everyone')
  await looked()
  const isOn = () => labelled('New clothes for followers').getAttribute('aria-checked')
  expect(isOn()).toBe('false')
  await press('New clothes for followers')
  expect(isOn()).toBe('true')
  // This program says that it is still off.
  await looked()
  expect(isOn()).toBe('false')
})

test('three ready starts only move the sliders that there are clothes for', async () => {
  const [game, ...mods] = PLAN.mods
  const all = [{ ...game!, common: { fine: 9 } }, ...mods]
  const sent = await made(() => ({ ...PLAN, mods: all }))
  expect(document.querySelector('[aria-label="How people dress"]')).toBeNull()
  await press('Dress everyone')
  await looked()
  expect(chosen('How people dress')).toEqual(['Close to the game'])
  expect(choices('How people dress')).toHaveLength(2)
  await choose('How people dress', 'Well dressed')
  await looked()
  // No mod has jewelry here, and nothing that goes on top.
  expect(sent.at(-1)!.general).toEqual({ women: { fine: 30 }, men: { fine: 30 }, others: true })
  expect(chosen('How people dress')).toEqual(['Well dressed'])
  await slide('Women: Fine clothes', 40)
  await looked()
  expect(chosen('How people dress')).toEqual([])
  await choose('How people dress', 'Close to the game')
  await looked()
  expect(sent.at(-1)!.general).toEqual(ALL)
})

test('a town has a page of its own, behind the work of its people', async () => {
  const usual = (name: string, except?: string[]) => ({
    ...{ name, who: { groups: [name] }, mods: ['*'], kinds: [] },
    except: except && { groups: except },
  })
  const names = ['Guards', 'Farmers', 'Townspeople']
  const towns = ['Solitude', 'Riften'].map((name) => ({ npcs: 2, rule: usual(name, ['Guards']) }))
  const npcs = PLAN.plan!.npcs.map((one, i) => ({
    ...one,
    ...(i < 2 && { group: 'Farmers', town: 'Solitude' }),
  }))
  const sent = await made(() => ({
    ...PLAN,
    towns,
    everyone: names.map((name) => usual(name)),
    groups: names.map((name) => ({ name, npcs: 50 })),
    plan: { ...PLAN.plan!, npcs },
  }))
  const now = async () => {
    await looked()
    const { rules, general } = sent.at(-1)!
    return [rules.map(({ name, kinds }) => [name, ...kinds]), general?.keeps]
  }
  const rail = () =>
    [...document.querySelectorAll('.at-bench nav .ln > span:first-of-type')].map(
      (one) => one.textContent,
    )
  await press('Dress everyone')
  await looked()
  expect(rail()).not.toContain('Solitude')
  await press('Towns and holds')
  expect(rail().slice(-2)).toEqual(['Solitude', 'Riften'])
  await open('Solitude')
  expect(lines()).toHaveLength(2)
  expect(chosen('Clothes for Solitude')).toEqual(['As everywhere'])
  await choose('Clothes for Solitude', 'Robes')
  await open('Townspeople')
  await choose('Clothes for Townspeople', 'Robes')
  await open('Farmers')
  await choose('Clothes for Farmers', 'Robes')
  // The first one counts.
  const all = [
    ['Farmers', 'robes'],
    ['Solitude', 'robes'],
    ['Townspeople', 'robes'],
  ]
  expect(await now()).toEqual([all, undefined])
  expect(sent.at(-1)!.rules[1]!.except).toEqual({ groups: ['Guards'] })
  // What is not as everywhere can always be seen.
  await press('Towns and holds')
  expect(rail()).toContain('Solitude')
  expect(rail()).not.toContain('Riften')
  await open('Solitude')
  await press('New clothes for Solitude')
  expect(await now()).toEqual([[all[0], all[2]], ['Solitude']])
  expect(text('.at-pane')).toContain('They wear their own clothes from the game.')

  // A list with only rules for groups.
  await open('General')
  await press('New clothes for everyone')
  await open('Townspeople')
  await press('New clothes for Townspeople')
  await press('Towns and holds')
  await open('Riften')
  expect(chosen('Clothes for Riften')).toEqual(['As everywhere'])
  await press('New clothes for Riften')
  expect(await now()).toEqual([[all[2]], ['Riften']])
  expect(sent.at(-1)!.general!.others).toBe(false)
  await press('New clothes for Riften')
  expect(await now()).toEqual([[all[2]], undefined])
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
  await open('General')
  await press('New clothes for everyone')
  expect(await rules()).toEqual([])
  await press('Dress everyone')
  expect(await rules()).toEqual([['Guards', 'robes']])
  expect(sent.at(-1)!.general).toEqual(ALL)
  await open('Jarls')
  await press('New clothes for Jarls')
  await open('General')
  await looked()
  await press('New clothes for everyone')
  await press('New clothes for everyone')
  expect(await rules()).toEqual([['Guards', 'robes']])
  expect(sent.at(-1)!.general).toEqual({ ...ALL, keeps: ['Jarls'] })
  await open('People')
  await press('Dress the others too')
  expect(await rules()).toEqual([['Guards', 'robes']])
  expect(sent.at(-1)!.general).toEqual(ALL)
  expect(button('Dress the others too')).toBeUndefined()

  // A mod that Atrium is not sure about can be chosen as soon as somebody says what it is.
  await sort('Odd', 'fine')
  await press('Clothes of Odd')
  await press('Clothes of Odd')
  expect(select('Type of Odd').value).toBe('fine')
  await open('Guards')
  expect(tile('Mods for Guards', 'Odd').textContent).toContain('Fine clothes: 3')
})

/** One mod with clothes that have pictures, and three people. */
const SHOP: Clothing = {
  ...PLAN,
  everyone: PLAN.everyone.slice(1).map((one) => ({ ...one, uniform: true })),
  mods: [
    {
      ...{ name: 'Shop.esp', game: false, worn: 0, left_out: 0 },
      clothes: {
        fine: [
          { id: '0x1~Shop.esp', name: 'SilkDressOutfit' },
          { id: '0x2~Shop.esp', name: 'Silk Dress Set' },
          { id: '0x3~Shop.esp', name: 'Velvet Coat' },
        ],
      },
      unsorted: {
        'it has pieces of several types': [{ id: '0x4~Shop.esp', name: 'Coat' }],
        'it is one of a kind': [{ id: '0x5~Shop.esp', name: 'Hat', place: 'head' }],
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
  await choose('Clothes for Guards', 'Specific outfits')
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

test('the Creation Club has the names of the game and not of its files', async () => {
  const [shop] = SHOP.mods
  const files = ['ccbgssse053-ba_leather.esl', 'ccxyzsse009-NewHats.esl', 'ccHats.esp']
  await made(() => ({ ...SHOP, mods: files.map((name) => ({ ...shop!, name })) }))
  await open('Your mods')
  expect(wardrobe().map(([name]) => name)).toEqual([
    'Alternative Armors - Leather',
    'ccHats',
    'Creation Club: New Hats',
  ])
})

test('clothes that some people wear already can be for all others too', async () => {
  const [shop] = SHOP.mods
  // What a child wears is never for others.
  const small = { ...shop!, name: 'Small.esp', worn: 1, not_for_adults: true }
  // What only a follower wears is theirs.
  const own = { simple: [{ id: '0x1~Hilde.esp', name: 'Star Dress', for: 'Hilde' }] }
  const hilde = { ...shop!, name: 'Hilde.esp', worn: 1, clothes: own }
  const mods = [{ ...shop!, worn: 2 }, small, hilde]
  const npcs = [{ id: '9', name: 'Hilde', woman: true, other_records: [] }]
  const sent = await made(() => ({ ...SHOP, mods, npcs }))
  expect(text('.at-bench')).toContain('All others can too.')
  await press('Dress everyone')
  await looked()
  expect(sent.at(-1)!.also).toEqual(['Shop.esp'])
  await open('Your mods')
  const [ofChild, ofOne] = ['Small', 'Hilde'].map((name) =>
    wardrobe().find(([mod]) => mod === name),
  )
  expect(ofChild).toContain(
    'Nobody else gets it by itself: a child or a very small person wears some of it',
  )
  expect(ofOne).toContain('Made for Hilde')
  await press('Shop')
  expect(text('.at-pane')).toContain('The mod itself gives its clothes to 2 people.')
  await press('For all others too')
  await looked()
  expect(sent.at(-1)!.also).toBeUndefined()
  await open('General')
  expect(text('.at-pane')).toContain('1 mod dresses only some people.')
  await press('Clothes that only some people have')
  await looked()
  expect(sent.at(-1)!.also).toEqual(['Shop.esp'])
})

test('what suits them comes first, and last what is made for others', async () => {
  const [shop] = SHOP.mods
  const light = [
    { id: '0xA~Shop.esp', name: 'Elven Armor', for: 'Hilde' },
    { id: '0xB~Shop.esp', name: 'Fur Armor' },
    { id: '0xC~Shop.esp', name: 'Hold Armor', for: 'guards of Whiterun' },
    { id: '0xD~Shop.esp', name: 'Thalmor Armor', for: 'the Thalmor' },
  ]
  const mods = [{ ...shop!, clothes: { light, fine: shop!.clothes.fine! }, unsorted: {} }]
  const groups = SHOP.groups.map((one) => ({ ...one, own: ['guards of Whiterun'], wears: 'fine' }))
  await made(() => ({ ...SHOP, mods, groups }))
  await press('Dress everyone')
  await open('Guards')
  await choose('Clothes for Guards', 'Specific outfits')
  const names = (label: string) =>
    [...labelled(label).querySelectorAll('.name')].map(({ textContent }) => textContent)
  const fine = ['Silk Dress', 'Velvet Coat', 'Silk Dress Set']
  const all = names('Outfits for Guards')
  expect(all[0]).toBe('Hold Armor')
  expect(all.slice(1, -3).every((name) => fine.includes(name!))).toBe(true)
  expect(all.slice(-3)).toEqual(['Fur Armor', 'Elven Armor', 'Thalmor Armor'])
  // What is made for one person is first for that person.
  await looked()
  await press('Hilde')
  await press('Choose clothes: Hilde')
  expect(names('Clothes for Hilde')[1]).toBe('Elven Armor')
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
  await choose('Clothes for Guards', 'Specific outfits')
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
  await made(({ rules, general }) => {
    const npcs = plan.npcs.slice(0, 100).flatMap((one) => {
      const own = rules.find(({ who }) => who.npcs?.includes(one.id))
      const rule = own?.name ?? 'Guards'
      return own || !general?.keeps?.length
        ? [{ ...one, rule, group: 'Guards', or: own?.outfits?.[0] === coat.id ? [coat] : [] }]
        : []
    })
    const all = plan.npcs
      .slice(0, 149)
      .map(({ gets: _, rule: __, ...one }) => ({ ...one, wears: 'Rags' }))
    return { ...SHOP, groups: PLAN.groups, npcs: all, plan: { ...plan, npcs, not } }
  })
  await press('Dress everyone')
  await looked()
  await open('Guards')
  const kind = 'These mods have nothing for them of the type that they wear now'
  expect(text('.at-pane .part')).toContain(
    `Who keeps their own clothesCan follow you, and keeps the gear that you give: 1 person. ${kind}: 49 people.`,
  )
  expect(lines()[0]).toEqual(['Guard 0', 'Plate'])
  // The same if that type was chosen here.
  await choose('Clothes for Guards', 'Fine clothes')
  await looked()
  expect(text('.at-pane .part')).toContain(
    'These mods have nothing for them of the type that you chose: 49 people. Choose another type',
  )
  await press('Undo changes')
  await looked()
  await press('Dress everyone')
  await looked()
  await open('Guards')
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
  await looked()
  expect(text('.at-pane')).toContain('They wear their own clothes from the game.')
  expect(lines()[0]).toEqual(['Guard 3', 'Own choice: Plate'])
  expect(lines()).toContainEqual(['Guard 0', 'Their own clothes: Rags'])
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
    const why = 'no mod has new ones of this type'
    const rest = { name: 'Thug', group: 'Guards', other_records: [], rule: 'General' }
    const not = [{ ...rest, id: '8', why }]
    const plan = { problems: [], npcs, not, as_picked: { Guards: 2 } }
    // The game makes two more of the first of these. Nobody meets it.
    const more = ['5', '6', '7', '8'].map((id) => ({
      ...{ id, other_records: [], name: 'Thug', group: 'Guards', placeholder: id === '5' },
    }))
    return { ...SHOP, groups, npcs: more, plan }
  })
  await press('Dress everyone')
  await looked()
  await open('Guards')
  // Two more change with those who are there, so only three do not.
  // The program gives the reason for one of them, which is the same.
  expect(text('.at-pane')).toContain('that they wear now: 3 people.')
  expect(text('.at-pane')).not.toContain('No mod has new ones')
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
  expect(text('.at-pane')).toContain('What their group gets: Velvet Coat')
  await until(() => pictured('Silk Dress'))
  expect(pictured('Silk Dress')).toBe('women 0x1~Shop.esp')
  await choose('Clothes for Hilde', 'Silk Dress')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([
    { name: 'Hilde', who: { npcs: ['1', '2'] }, mods: [], kinds: [], outfits: ['0x1~Shop.esp'] },
  ])
  // It is in the list at the left, and stays when all others get their own clothes back.
  await open('General')
  await press('New clothes for everyone')
  expect(text('.at-pane')).toContain('Hilde keeps what you chose')
  // One more press, and nobody has anything. It comes back with all others.
  await press('Turn off too')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
  await press('Dress everyone')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Hilde'])
  expect(sent.at(-1)!.general).toEqual(ALL)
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
  await until(() => isOff(tile('Clothes for Olaf', 'Silk Dress')))
  expect(tile('Clothes for Olaf', 'Silk Dress').dataset.hint).toBe('It is only made for women')
  expect(tile('Clothes for Olaf', 'Silk Dress').textContent).toContain('Only for women. ')
  await open('Guards')
  await press('Lydia')
  await press('Choose clothes: Lydia')
  expect(text('.at-pane')).toContain('Can follow you, and keeps the gear that you give.')
  expect(button('Dress followers too')).toBeDefined()
})

test('what one person wears can go to others too, and away again', async () => {
  const own = (name: string, npcs: string[], outfit: string) => ({
    ...{ name, who: { npcs }, mods: [], kinds: [] },
    outfits: [outfit],
  })
  const lydia = own('Lydia', ['4'], '0x4~Shop.esp')
  const sent = await made(() => ({ ...SHOP, saved: { rules: [lydia], clothes: {} } }))
  const rules = async () => {
    await looked()
    return sent.at(-1)!.rules
  }
  await open('People')
  await press('Hilde')
  await press('Choose clothes: Hilde')
  // There is nothing to share yet.
  expect(text('.at-pane')).not.toContain('The same for others')
  await choose('Clothes for Hilde', 'Velvet Coat')
  await type(labelled('Add a person'), 'nobody')
  expect(text('.at-pane')).toContain('Nobody else has this name.')
  // She has a choice of her own, and this one takes its place.
  await type(labelled('Add a person'), 'lyd')
  await press('Add: Lydia')
  expect(await rules()).toEqual([own('Hilde and Lydia', ['1', '2', '4'], '0x3~Shop.esp')])
  expect(text('.at-pane')).toContain('Nothing changes for Lydia')
  expect(text('.at-logbar h2')).toBe('Hilde and Lydia')
  await type(labelled('Add a person'), 'olaf')
  await press('Add: Olaf')
  // The next one can be typed at once.
  expect(document.activeElement).toBe(labelled('Add a person'))
  expect((await rules()).map(({ name }) => name)).toEqual(['Hilde and 2 others'])
  // The page stays, also without the one that it began with.
  await press('Take out: Hilde')
  await press('Take out: Olaf')
  expect(await rules()).toEqual([own('Lydia', ['4'], '0x3~Shop.esp')])
  expect(text('.at-logbar h2')).toBe('Lydia')
  expect(text('.at-pane')).not.toContain('Take out')
  await press('Undo changes')
  expect(await rules()).toEqual([lydia])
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
  await open('General')
  await press('New clothes for everyone')
  expect(await names()).toEqual([])
  expect(sent.at(-1)!.general).toEqual(ALL)
})

test('a group can wear what was picked for it, and single clothes can be for nobody', async () => {
  const sent = await made(() => SHOP)
  const rule = async () => {
    await looked()
    return sent.at(-1)!.rules[0]
  }
  await press('Dress everyone')
  await open('Guards')
  // The pictures come into sight with this press, and with nothing else.
  let sought = 0
  Element.prototype.scrollIntoView = () => void sought++
  await choose('Clothes for Guards', 'Specific outfits')
  expect(sought).toBe(1)
  expect(text('.at-pane')).toContain('Nothing changes before that.')
  expect(await rule()).toBeUndefined()
  await choose('Outfits for Guards', 'Velvet Coat')
  await choose('Outfits for Guards', 'Coat')
  await open('General')
  await open('Guards')
  expect(sought).toBe(1)
  delete (Element.prototype as Partial<Element>).scrollIntoView
  const own = { ...SHOP.everyone[0], mods: [] }
  expect(await rule()).toEqual({ ...own, outfits: ['0x3~Shop.esp', '0x4~Shop.esp'] })
  expect(text('.at-pane')).toContain('so each hold gets one of these.')
  await choose('Outfits for Guards', 'Coat')
  await open('People')
  await looked()
  expect(lines('Factions and groups')).toEqual([
    ['Guards', 'Your choice: 1 outfit', '2 of 150 people'],
  ])
  // Back and forth, nothing is lost.
  await open('Guards')
  await choose('Clothes for Guards', 'Fine clothes')
  expect(await rule()).toEqual({ ...SHOP.everyone[0], kinds: ['fine'] })
  await choose('Clothes for Guards', 'Specific outfits')
  expect(await rule()).toEqual({ ...own, kinds: [], outfits: ['0x3~Shop.esp'] })
  await choose('Outfits for Guards', 'Velvet Coat')
  expect(await rule()).toEqual({ ...SHOP.everyone[0], kinds: ['fine'] })

  await open('Your mods')
  await press('Shop')
  expect(tile('Fine clothes of Shop', 'Velvet Coat').textContent).toContain('For 2 people')
  await choose('Fine clothes of Shop', 'Silk Dress')
  expect(tile('Fine clothes of Shop', 'Silk Dress').textContent).toContain('Nobody wears it')
  await type(select('Type of Coat'), 'simple')
  await looked()
  const clothes = { '0x1~Shop.esp': null, '0x2~Shop.esp': null, '0x4~Shop.esp': 'simple' }
  expect(sent.at(-1)!.clothes).toEqual(clothes)
  await open('Guards')
  expect(tile('Clothes for Guards', 'Fine clothes').textContent).toContain('1 outfit')
  expect(tile('Clothes for Guards', 'Simple clothes').textContent).toContain('1 outfit')
  await open('Your mods')
  await press('Shop')
  await choose('Fine clothes of Shop', 'Silk Dress')
  await type(select('Type of Coat'), '')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({})
})

test('hats and gloves go with what was picked, or with their own clothes', async () => {
  const [shop] = SHOP.mods
  const cloak = { id: '0x6~Shop.esp', name: 'Fur Cloak', place: 'back' }
  const cape = { id: '0x7~Shop.esp', name: 'Red Cape', place: 'back' }
  const gloves = { id: '0x8~Shop.esp', name: 'Velvet Gloves', place: 'hands' }
  const clothes = { fine: [...shop!.clothes.fine!, gloves], cloaks: [cloak, cape] }
  const wing = { id: '0x9~Shop.esp', name: 'Harpy Wing', place: 'body' }
  const mods = [{ ...shop!, title: 'The Shop', clothes, creatures: [wing], left_out: 4 }]
  const sent = await made(() => ({ ...SHOP, mods }))
  const picked = async () => {
    await looked()
    return sent.at(-1)!.rules[0]!.outfits
  }
  await press('Dress everyone')
  await looked()
  await open('Guards')
  expect(tile('Clothes for Guards', 'Fine clothes').textContent).toContain('2 outfits')
  await choose('Clothes for Guards', 'Specific outfits')
  // They are no outfits of their own.
  expect(choices('Outfits for Guards').join()).not.toMatch(/Cloak|Gloves/)
  expect(choices('More for Guards')).toEqual([
    ...['None', 'Velvet GlovesThe Shop', 'Fur CloakThe Shop', 'Red CapeThe Shop', 'HatThe Shop'],
  ])
  await choose('More for Guards', 'Fur Cloak')
  expect(await picked()).toEqual([cloak.id])
  expect(text('.at-pane')).toContain('They keep the clothes of the game, with these on top.')
  await choose('Outfits for Guards', 'Velvet Coat')
  await choose('More for Guards', 'Red Cape')
  expect(await picked()).toEqual(['0x3~Shop.esp', cloak.id, cape.id])
  expect(tile('Clothes for Guards', 'Specific outfits').textContent).toContain('1 outfit, 2 items')
  await choose('More for Guards', 'None')
  expect(await picked()).toEqual(['0x3~Shop.esp'])
  // One person has one thing for each place.
  await press('Hilde')
  await press('Choose clothes: Hilde')
  await choose('More for Hilde', 'Red Cape')
  await choose('More for Hilde', 'Velvet Gloves')
  await choose('More for Hilde', 'Fur Cloak')
  expect(await picked()).toEqual([gloves.id, cloak.id])
  expect(chosen('Clothes for Hilde')).toEqual(['Their own clothes'])
  expect(choices('Where it is worn')).toEqual([
    ...['All4', 'Hats and helmets1', 'Gloves1', 'Cloaks and bags2'],
  ])
  await choose('Where it is worn', 'Gloves')
  // What is chosen is always there.
  expect(choices('More for Hilde').join()).not.toContain('Red Cape')
  expect(chosen('More for Hilde')).toEqual(['Velvet Gloves', 'Fur Cloak'])
  await choose('More for Hilde', 'None')
  // What is made for creatures says so.
  expect(tile('Clothes for Hilde', 'Harpy Wing').textContent).toContain('Made for creatures')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Guards'])
  await open('Your mods')
  await press('The Shop')
  expect(text('.at-pane')).toContain('they can look broken on people.Harpy Wing')
  expect(text('.at-pane')).toContain('4 things of this mod are not here')
  // Below the name of the category, the subtypes are enough.
  const names = [...select('Type of Velvet Coat').options].map(({ text }) => text)
  expect(names).toEqual(expect.arrayContaining(['Fine clothes', 'Skimpy', 'Light armor · Skimpy']))
  // The search finds what is in a mod, too.
  await open('Your mods')
})

test('revealing clothes can stay away, and one of them can come back', async () => {
  const [shop] = SHOP.mods
  const dress = shop!.clothes.fine!.slice(0, 2)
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
  await choose('Clothes for Guards', 'Specific outfits')
  expect(tile('Outfits for Guards', 'Silk Dress').textContent).toContain('Too revealing')
  expect(tile('Outfits for Guards', 'Velvet Coat').textContent).not.toContain('Too')
  await open('General')
  await press('1 outfit stays away')
  const label = 'Revealing clothes'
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
  expect(tile('Fine clothes of Shop', 'Silk Dress').textContent).toContain('Too revealing')
  await choose('Fine clothes of Shop', 'Silk Dress')
  await looked()
  expect(chosen('Fine clothes of Shop')).toEqual(['Silk Dress', 'Velvet Coat'])
  await open('General')
  await press('New clothes for everyone')
  await looked()
  expect(button('Undo changes')).toBeUndefined()
  await press('No revealing clothes')
  await looked()
  expect(sent.at(-1)!.covered).toBeUndefined()
})

test('merchants sell what people wear, if SkyPatcher is there', async () => {
  let patcher = false
  const sent = await made((rules) => {
    const plan = { ...SHOP.plan!, ...(rules.sold && { shops: 14 }) }
    return { ...SHOP, patcher, plan }
  })
  const label = 'Merchants sell them'
  await press('Dress everyone')
  await looked()
  expect(button(label)).toBeUndefined()
  patcher = true
  await press('New clothes for everyone else')
  await looked()
  await press(label)
  await looked()
  expect(sent.at(-1)!.sold).toBe(true)
  expect(text('.at-pane')).toContain('14 shops sell some of them')
  // It stays there to be turned off when SkyPatcher is gone.
  patcher = false
  await press('New clothes for everyone else')
  await looked()
  expect(text('.at-pane')).toContain('SkyPatcher is missing')
  await press(label)
  await looked()
  expect(sent.at(-1)!.sold).toBeUndefined()
  expect(button(label)).toBeUndefined()
})

test('a mod with many types names the three that it has the most of', async () => {
  const sizes = { heavy: 2, light: 5, robes: 3, fine: 4, simple: 1, hats: 1 }
  const all = Object.entries(sizes).map(([kind, n]) => [kind, some(n, 'Big.esp', kind)])
  const mod = {
    ...{ name: 'Big.esp', game: false, worn: 0, left_out: 0, unsorted: {} },
    clothes: Object.fromEntries(all) as Record<string, Garment[]>,
  }
  await made(() => ({ ...SHOP, mods: [mod, ...SHOP.mods] }))
  await open('Your mods')
  expect(text('.at-pane .mods')).toContain('Light armor: 5Fine clothes: 4Robes: 3Other things: 4')
})

test('modern clothes are only for those that they are chosen for', async () => {
  const styles = [...SHOP.types.styles, { id: 'modern', name: 'Modern', of: ['simple', 'fine'] }]
  // An outfit and its only piece are one thing.
  const shirt = [
    { id: '0x91~Street.esp', name: 'WhiteTShirtOutfit' },
    { id: '0x92~Street.esp', name: 'White T-Shirt', place: 'body' },
    { id: '0x93~Street.esp', name: 'ПальтоOutfit' },
    { id: '0x94~Street.esp', name: 'Пальто', place: 'body' },
  ]
  const clothes = { 'simple/modern': [...some(3, 'Street.esp', 'Jeans'), ...shirt] }
  const mod = {
    ...{ name: 'Street.esp', game: false, worn: 0, left_out: 0, unsorted: {} },
    clothes,
  }
  const types = { ...SHOP.types, styles }
  await made(() => ({ ...SHOP, types, mods: [mod, ...SHOP.mods] }))
  await press('Dress everyone')
  await looked()
  await open('Your mods')
  expect(text('.at-pane')).toContain('Nobody gets it until you choose itSimple clothes: 55 modern')
  await open('Guards')
  const label = 'Clothes for Guards'
  expect(tile(label, 'Simple clothes').textContent).toContain('Only modern ones, 5 outfits')
  await choose(label, 'Simple clothes')
  await looked()
  expect(chosen('Simple clothes: ' + label)).toEqual(['Modern'])
})

test('an older type also has what is a type of its own now', () => {
  const styles = [
    { id: 'tavern', name: 'Tavern', of: ['simple'] },
    { id: 'cook', name: 'Cook', of: ['simple'], in: 'tavern' },
  ]
  const types = { ...SHOP.types, styles }
  expect(takes(types, 'simple/tavern', 'simple/cook')).toBe(true)
  expect(takes(types, 'simple/cook', 'simple/tavern')).toBe(false)
})

test('a type that is the same as Automatic still shows its subtypes', async () => {
  const styles = [...SHOP.types.styles, { id: 'modern', name: 'Modern', of: ['simple'] }]
  const clothes = {
    simple: some(2, 'Street.esp', 'Smock'),
    'simple/modern': some(3, 'Street.esp', 'Jeans'),
  }
  const mod = {
    ...{ name: 'Street.esp', game: false, worn: 0, left_out: 0, unsorted: {} },
    clothes,
  }
  const everyone = SHOP.everyone.map((rule) =>
    rule.name === 'Guards' ? { ...rule, kinds: ['simple'] } : rule,
  )
  const types = { ...SHOP.types, styles }
  await made(() => ({ ...SHOP, types, everyone, mods: [mod, ...SHOP.mods] }))
  await press('Dress everyone')
  await looked()
  await open('Guards')
  const label = 'Clothes for Guards'
  await choose(label, 'Simple clothes')
  await looked()
  expect(chosen(label)).toEqual(['Simple clothes'])
  await choose('Simple clothes: ' + label, 'Modern')
  await looked()
  expect(chosen('Simple clothes: ' + label)).toEqual(['Modern'])
})

test('what comes back stays what the user said of its mod, and each mod has its own', async () => {
  const [shop] = SHOP.mods
  const other = { id: '0x1~Other.esp', name: 'SilkDress' }
  const mods = [shop!, { ...shop!, name: 'Other.esp', clothes: { fine: [other] }, unsorted: {} }]
  const coat = { id: '0x4~Shop.esp', name: 'Coat' }
  const sent = await made((rules) => {
    const all = [...shop!.clothes.fine!.slice(0, 2), coat, other]
    const left = all.filter(({ id }) => rules.covered && !rules.clothes[id])
    const bare = left.map((one) => ({ ...one, men: true, women: true }))
    return { ...SHOP, mods, plan: { ...SHOP.plan!, bare } }
  })
  await press('Dress everyone')
  await looked()
  await open('Your mods')
  await press('Shop')
  await type(select('Type of Shop'), 'robes')
  await looked()
  await open('General')
  await press('No revealing clothes')
  await looked()
  await press('3 outfits stay away')
  const label = 'Revealing clothes'
  await choose(label, 'Coat')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({ 'Shop.esp': 'robes', [coat.id]: 'robes' })
  expect(chosen(label)).toEqual(['Coat'])
  await open('General')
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
  const both = {
    'it has pieces of several types': [
      { id: '0x4~Shop.esp', name: 'Coat' },
      { id: '0x9~Shop.esp', name: 'CoatOutfit' },
    ],
  }
  const furs = ['0x6~Shop.esp', '0x7~Shop.esp'].map((id) => ({ id, name: 'Fur Armor' }))
  const mods = [
    {
      ...shop!,
      clothes: { light: furs, ...shop!.clothes, under: [{ id: '0x8~Shop.esp', name: 'Lace' }] },
      unsorted: { ...shop!.unsorted, ...both },
    },
  ]
  const problem = 'Rule "Bandit": You said that Velvet Coat is for nobody.'
  const npcs = [bandit('1', false), bandit('2', true)]
  // Each mod that is away is there once, and not each thing of it.
  const gone = [
    { needs: ['Silk.esp'], rules: ['Bandit', 'Guards'], found: [{ name: 'Silk', on: false }] },
    { needs: ['Old.esp'], rules: ['Jarls'], found: [null] },
  ]
  const plan = { problems: [problem], gone, npcs, not: [] }
  const sent = await made(() => ({ ...SHOP, mods, plan }))
  await press('Dress everyone')
  await looked()
  const know = () =>
    [...document.querySelectorAll('.at-pane .at-facts li')].map((one) => one.textContent)
  expect(know().slice(0, 3)).toEqual([
    'Silk is turned off. What you chose from it for Bandit and Guards comes back with it.',
    'Old.esp is in none of your mods. What you chose from it for Jarls comes back with it.',
    'Bandit: You said that Velvet Coat is for nobody.',
  ])
  await open('Guards')
  await press('Bandit')
  await press('Choose clothes: Bandit')
  // They are men and women, so nothing is only for the others.
  await until(() => pictured('Silk Dress'))
  expect(isOff(tile('Clothes for Bandit', 'Silk Dress'))).toBe(false)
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
  expect(know().slice(0, 2)).toEqual([
    'Silk is turned off. What you chose from it comes back with it.',
    'You said that Velvet Coat is for nobody.',
  ])

  // A word about the whole mod is also about what nobody was sure of, but not about underwear.
  await open('Your mods')
  await press('Shop')
  await type(select('Type of Coat'), 'heavy')
  await sort('Shop', 'robes')
  // What was said about it is still there after it was for nobody, for the piece and the outfit.
  const coats = () => ['0x4~Shop.esp', '0x9~Shop.esp'].map((id) => sent.at(-1)!.clothes[id])
  await choose('Heavy armor of Shop', 'Coat')
  await looked()
  expect(coats()).toEqual([null, null])
  await choose('Heavy armor of Shop', 'Coat')
  await looked()
  expect(coats()).toEqual(['heavy', 'heavy'])
  expect(chosen('Robes of Shop')).toEqual(['Fur Armor', 'Fur Armor', 'Silk Dress'])
  expect(tile('Robes of Shop', 'Velvet Coat').textContent).toContain('Nobody wears it')
  expect(select('Type of Lace').value).toBe('under')
  expect(select('Type of Hat').value).toBe('')
  await open('Your mods')
  expect(wardrobe()[0]).toEqual([
    ...['Shop', 'For 2 people'],
    ...['Robes: 4', 'Heavy armor: 1', 'Underwear and nightwear: 1', '1 without a type'],
  ])
})

test('a mod says for how many people it is, or why nobody gets it', async () => {
  const heavy = [{ id: '0x1~Watch.esp', name: 'Plate', place: 'body', for: 'guards' }]
  const hats = [{ id: '0x2~Watch.esp', name: 'Hat', place: 'head' }]
  const watch = { ...{ name: 'Watch.esp', game: false, worn: 0, left_out: 0 }, unsorted: {} }
  const both = {
    ...watch,
    name: 'Both.esp',
    clothes: { heavy, robes: [{ id: '0x3~Both.esp', name: 'Robe' }] },
  }
  const mods = [...SHOP.mods, { ...watch, clothes: { heavy, hats } }, both]
  const gets = { id: '0x9~Atrium clothing.esp', name: 'Silk', pieces: ['0x2~Shop.esp'] }
  // Two records of one person.
  const npcs = ['1', '2'].map((id) => ({
    ...{ id, other_records: [id === '1' ? '2' : '1'], name: 'Lydia', rule: 'General', gets },
  }))
  const plan = { problems: [], npcs, not: [] }
  await made(() => ({ ...SHOP, mods, plan }) as Clothing)
  await press('Dress everyone')
  await looked()
  await open('Your mods')
  expect(wardrobe().map((all) => all.slice(0, 2))).toEqual([
    ['Both', 'Nobody gets it'],
    ['Shop', 'For 1 person'],
    ['Watch', 'Made for guards, who wear something else'],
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
  const kept = { id: '4', other_records: [], name: 'Bandit', rule: 'Guards', why: 'one of a kind' }
  let not: object[] = []
  await made(() => ({ ...SHOP, plan: { problems: [], npcs, not } }) as Clothing)
  await press('Dress everyone')
  await looked()
  await open('Guards')
  expect(lines()[0]).toEqual(['Bandit', 'Velvet Coat and Silk Dress', '2 people'])
  // Why one of them gets nothing would look like the name of clothes there.
  not = [kept]
  await press('New clothes for Guards')
  await press('New clothes for Guards')
  await looked()
  const both = 'Velvet Coat and Silk Dress. 1 person keeps their clothes'
  expect(lines()[0]).toEqual(['Bandit', both, '3 people'])
  not = []
  await press('New clothes for Guards')
  await press('New clothes for Guards')
  await looked()
  await press('Bandit')
  expect(text('.gets')).toBe('Velvet Coat2 peopleSilk DressSome of them')
  await press('Orc')
  expect(text('.gets')).toBe('Velvet CoatMany of themSilk DressSome of them')
  expect(document.querySelectorAll('.card .picture')).toHaveLength(2)
  // From somebody who looks wrong to what nobody should wear.
  await act(async () => document.querySelector<HTMLElement>('.gets .at-link')!.click())
  expect(text('.at-logbar h2')).toBe('All clothes')
  expect(labelled<HTMLInputElement>('Find clothes or a mod').value).toBe('Velvet Coat')
  expect(choices('Fine clothes')).toHaveLength(1)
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

test('a picture comes by itself once the program can answer', async () => {
  let asked = 0
  const draw = (things: string[]) => {
    if (!asked++) throw { code: 'BUSY', message: 'Wait.' }
    return things.map((id) => ({ id, women: 'one ' + id, men: 'one ' + id, why: null }))
  }
  await made(() => SHOP, draw)
  await open('Your mods')
  // Until then its place looks like waiting, and not like something without a picture.
  await until(() => asked)
  expect(document.querySelectorAll('.picture.waits').length).toBeGreaterThan(0)
  await until(() => document.querySelector('.at-pane .picture > img'))
  expect(asked).toBeGreaterThan(1)
  expect(document.querySelectorAll('.at-pane .picture > img').length).toBeGreaterThan(0)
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
  expect(stops()).toEqual(['As in General'])
  tile('Clothes for Guards', 'Specific outfits').focus()
  const key = (key: string) =>
    act(async () => {
      document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }))
    })
  await key('ArrowRight')
  // What cannot be chosen is a stop too, because it says why.
  expect(stops()).toEqual(['Heavy armor'])
  const heavy = tile('Clothes for Guards', 'Heavy armor')
  expect(document.activeElement).toBe(heavy)
  expect([isOff(heavy), heavy.dataset.hint]).toEqual([true, 'These mods have no heavy armor'])
  await key('ArrowLeft')
  expect(stops()).toEqual(['Specific outfits'])
})

test('a failure is in the window, and can be tried again', async () => {
  await made(() => 'Data is damaged.')
  expect(status()).toBe('Data is damaged.')
  expect(button('Try again')).toBeDefined()
  expect(state()).toBe('Ready')
})

test('a list that the program refuses can be cleared', async () => {
  const said = 'Atrium cannot read your choices. Clear the list.'
  const sent = await made(({ rules, general }) => (rules.length || general ? said : PLAN))
  await sort('Odd', 'fine')
  await press('Dress everyone')
  await until(() => status() === said)
  await press('Clear the list')
  await until(() => button('Dress everyone'))
  // What it refuses can also be what is said about a mod.
  expect(sent.at(-1)).toEqual({ rules: [], clothes: {} })
})

test('a failure that is not because of the list keeps the list', async () => {
  let said = ''
  const sent = await made(() => said || PLAN)
  said = 'The game folder is not there.'
  await press('Dress everyone')
  await until(() => status() === said)
  expect(button('Clear the list')).toBeUndefined()
  const chosen = sent.at(-1)!
  expect(chosen.rules.length || chosen.general).toBeTruthy()
  said = ''
  await press('Try again')
  await until(() => button('Save'))
  expect(sent.at(-1)).toEqual(chosen)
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
  /** Apart from what they are. */
  const card = () => {
    const parts = document.querySelectorAll('[aria-label="About First of the Guards"] > *')
    return [...parts].map((one) => (one.matches('.known') ? '' : one.textContent)).join('')
  }
  const name = 'First of the Guards'
  await open('Guards')
  await press(name)
  await until(() => card().startsWith('Clothes'))
  const later = 'This is how it is now. After you save:'
  const gets = 'Silk.esp and Wool.espBody: GownMany of themRobeSome of them'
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

test('somebody shows what they are and why, and the user can say it better', async () => {
  await start()
  await open('People')
  const first = () => document.querySelector('.at-pane .people > li .tags')?.textContent
  await find('guards')
  await until(() => first() === 'Guard · Nord')
  await press('First of the Guards (Guards)')
  const known = () =>
    [...document.querySelectorAll('.card .known dd')].map((one) => one.lastChild!.textContent)
  await until(() => known().length)
  expect(known()).toEqual([
    'Wears "Rags"',
    'Has no sign of anything else',
    'Nord, has the race "NordRace"',
  ])
  const work = () => select('Work of First of the Guards')
  expect(work().selectedOptions[0]!.text).toBe('Automatic: Guard')
  await type(work(), 'smith')
  await until(() => first() === 'Smith · Nord')
  expect(work().value).toBe('smith')
  expect(known()[0]).toMatch(/^You chose it/)
  // It is in the profile, for each record of this person.
  await type(select('Standing of First of the Guards'), 'rich')
  await until(() => first() === 'Smith · Rich · Nord')
  await type(work(), '')
  await until(() => first() === 'Guard · Rich · Nord')
  await press('Dress everyone')
  await press('Undo changes')
  await until(() => first() === 'Guard · Nord')
})

test('the list of people can be of one tag, and all of them can get a choice', async () => {
  await start()
  await open('People')
  const who = () => select('Which people')
  await until(() => who())
  expect([...who().options].map((one) => one.text)).toEqual([
    ...['Everybody', 'Cooks (1)', 'Guards (1)', 'Nords (2)'],
  ])
  await type(who(), 'cook')
  expect(lines('Individual people').map(([name]) => name)).toEqual([
    ...['First of the Farmers (Farmers)', 'Second of the Farmers (Farmers)'],
  ])
  await press('Choose clothes for all of them')
  expect(text('.at-logbar h2')).toBe('Cooks')
  // They are no group of General, so nothing can turn them off there.
  expect(document.querySelector('.at-logbar [role=switch]')).toBeNull()
  expect(chosen('Clothes for Cooks')).toEqual(['As everywhere'])
  await choose('Clothes for Cooks', 'Fine clothes')
  await until(() => status().startsWith('1 person'))
  const rule = { name: 'Cooks', who: { tags: ['cook'] }, mods: ['*'], kinds: ['fine'] }
  await press('Save and deploy')
  await until(() => status().endsWith('it is saved.'))
  const list = JSON.parse(readFileSync(data('Atrium clothing.json'), 'utf8')) as { rules: object }
  expect(list.rules).toEqual([rule])
  await run()
  await until(() => status().endsWith('it is saved.'))
  await open('Cooks')
  await choose('Clothes for Cooks', 'As everywhere')
  await until(() => status().startsWith('Everybody gets their own'))
})

test('tags of several kinds go together, and a choice is for exactly these people', async () => {
  const tags: TagNames = {
    work: [
      ['guard', 'Guards'],
      ['smith', 'Smiths'],
    ],
    place: [['whiterun', 'Whiterun']],
    origin: [['nord', 'Nords']],
  }
  const person = (name: string, ...tags: string[]) => ({
    ...{ id: `${name}~Skyrim.esm`, other_records: [], name, woman: false, tags },
  })
  const npcs = [
    person('Anna', 'guard', 'whiterun', 'nord'),
    person('Bo', 'guard', 'whiterun'),
    person('Carl', 'guard', 'nord'),
    person('Dora', 'smith', 'whiterun', 'nord'),
  ]
  const types = { ...SHOP.types, tags }
  const saved: ClothingRules = { rules: [PLAN.everyone[1]!], clothes: {} }
  const sent = await made(() => ({
    ...SHOP,
    npcs,
    types,
    saved,
    plan: { ...PLAN.plan!, npcs: [] },
  }))
  await open('People')
  const who = () => select('Which people')
  const options = () => [...who().options].map(({ text }) => text)
  const here = () => lines('Individual people').map(([name]) => name)
  expect(options()).toEqual(['Everybody', 'Guards (3)', 'Smiths (1)', 'Whiterun (3)', 'Nords (3)'])
  await type(who(), 'guard')
  await type(who(), 'nord')
  // Another one of the same kind takes the place of this one, so its number is as without it.
  expect(options()).toEqual([
    ...['Nord guards', 'Everybody', '✓ Guards (2)', 'Smiths (1)', 'Whiterun (1)', '✓ Nords (2)'],
  ])
  expect(here()).toEqual(['Anna', 'Carl'])
  await type(who(), 'whiterun')
  expect(here()).toEqual(['Anna'])
  expect(text('.at-pane')).toMatch(/^Nord guards in Whiterun.*1 person\. /)
  await press('Choose clothes for all of them')
  expect(text('.at-logbar h2')).toBe('Nord guards in Whiterun')
  await choose('Clothes for Nord guards in Whiterun', 'Fine clothes')
  await looked()
  // Fewer people are meant, so it comes before the rule for all guards.
  expect(sent.at(-1)!.rules.map(({ name, who }) => [name, who])).toEqual([
    ['Nord guards in Whiterun', { tags: ['guard', 'nord', 'whiterun'] }],
    ['Guards', PLAN.everyone[1]!.who],
  ])
  // The same press again takes one back.
  await open('People')
  await type(who(), 'guard')
  expect(here()).toEqual(['Anna', 'Dora'])
  await type(who(), '')
  expect(here()).toHaveLength(4)
  // The search knows them as one and as many.
  await find('smiths')
  expect(here()).toEqual(['Dora'])
  await find('smith')
  expect(here()).toEqual(['Dora'])
})

/** A mod with clothes of several types, for the sliders. */
const RACK: Clothing = {
  ...SHOP,
  mods: [
    {
      ...{ name: 'Shop.esp', game: false, worn: 0, left_out: 0, unsorted: {} },
      clothes: {
        light: some(2, 'Shop.esp', 'Leather'),
        'light/elven': some(3, 'Shop.esp', 'Leaf'),
        'light/skimpy/elven': some(1, 'Shop.esp', 'Vine'),
        'robes/skimpy': some(4, 'Shop.esp', 'Veil'),
        fine: some(5, 'Shop.esp', 'Silk'),
        hats: some(6, 'Shop.esp', 'Hat').map((one) => ({ ...one, place: 'head' })),
        'hats/mask': some(1, 'Shop.esp', 'Mask').map((one) => ({ ...one, place: 'head' })),
      },
    },
    {
      ...{ ...things, name: 'Skyrim.esm', game: true, worn: 900 },
      clothes: { heavy: some(9, 'Skyrim.esm', 'Iron'), simple: some(2, 'Skyrim.esm', 'Smock') },
      common: { simple: 2 },
    },
  ],
}

test('the sliders say how many wear each type, and never more than all', async () => {
  const wear = { 'light/elven': 60, light: 40, simple: 80, 'heavy/elven': 20 }
  const share = (types: Record<string, number>) => ({
    ...{ people: 200, all: 210, types, others: 3, wear },
  })
  const sent = await made(({ general }) => {
    const men = { ...share({}), nothing: { Argonian: 1200, Khajiit: 3 }, lacks: { robes: 9 } }
    const women = {
      ...share({ light: 31, skimpy: 42 }),
      nothing: { Argonian: 4 },
      short: {
        skimpy: {
          who: { bards: 1, farmers: 30, miners: 20, 'people without a job': 2 },
          now: { robes: 4, simple: 49 },
        },
      },
      lacks: { robes: 5, heavy: 1 },
    }
    const plan = general && { women, men }
    return { ...RACK, plan: { ...RACK.plan!, general: plan } }
  })
  const general = async () => {
    await looked()
    return sent.at(-1)!.general
  }
  const names = (title: string) =>
    [...labelled(title).querySelectorAll('li > :first-child')].map((name) => name.textContent)
  const row = (label: string) => labelled(label).parentElement!.textContent
  expect(names('Clothing types')).toEqual([
    // Many wear the simple clothes of the game, so these are there without a mod.
    ...['', 'Light armor', 'Robes', 'Fine clothes', 'Simple clothes', 'Skimpy clothes'],
  ])
  expect(names('On top of their clothes')).toEqual(['', 'Hats and hoods'])
  expect(row('Women: Light armor')).toBe('0%')
  // A slider alone changes nobody else.
  await slide('Women: Light armor', 30)
  expect(await general()).toEqual({ women: { light: 30 }, men: {}, others: false })
  expect(row('Women: Light armor')).toBe('30%31 people')
  expect(text('.at-pane')).toContain(
    'They have no robes for 14 people and heavy armor for 1 person, and no clothes at all for 1,207 people: Argonian and Khajiit men. These people keep their own.',
  )
  // All others say what people really wear, and how to get back to that.
  expect(row('Men: Light armor')).toBe('50%Automatic')
  expect(row('Women: Simple clothes')).toBe('40%Automatic')
  // What no mod has is there too, without a slider, so that all of it is 100.
  const heavy = labelled('Clothing types').querySelectorAll('li')[1]!
  expect(heavy.textContent).toBe('Heavy armor' + '10%No new ones'.repeat(2))
  expect(heavy.querySelector('input')).toBeNull()
  expect(row('Men: Hats and hoods')).toBe('0%')
  await slide('Men: Light armor', 0)
  expect(row('Men: Light armor')).toBe('50%Automatic')
  expect(labelled<HTMLInputElement>('Men: Light armor').value).toBe('50')
  await press('New clothes for everyone else')
  expect((await general())!.others).toBe(true)
  // Skimpy is one like all others.
  await slide('Women: Skimpy clothes', 50)
  await looked()
  // With fewer than the user wants, it says so, for whom, and what would help.
  expect(row('Women: Skimpy clothes')).toBe('50%Reaches 21%')
  expect(text('.at-pane')).toContain(
    '21 of 100 women: your mods have no skimpy clothes for farmers, miners and 2 more. Most need skimpy simple clothes.',
  )
  await slide('Men: Skimpy clothes', 5)
  // The subtypes are below their type, and stay there as long as they are used.
  await press('Light armor')
  expect(names('Clothing types').slice(2, 5)).toEqual(['Light armor', 'Elven', 'Skimpy'])
  await slide('Women: Light armor · Elven', 90)
  const women = { light: 30, skimpy: 50, 'light/elven': 20 }
  expect(await general()).toEqual({ women, men: { skimpy: 5 }, others: true })
  expect(row('Women: Light armor · Elven')).toBe('20%Others have the rest')
  expect(labelled('Women: Light armor · Elven').getAttribute('aria-valuetext')).toBe(
    '20%, Others have the rest',
  )
  // Masks are a subtype that has to be asked for.
  await press('Hats and hoods')
  expect(names('On top of their clothes')).toEqual(['', 'Hats and hoods', 'Mask'])
  // What goes on top has its own share.
  await slide('Women: Hats and hoods', 100)
  await slide('Women: Light armor', 0)
  expect((await general())!.women).toEqual({ skimpy: 50, 'light/elven': 20, hats: 100 })
  // The mods have robes, but only skimpy ones.
  expect(document.querySelector('[aria-label="Women: Robes"]')).toBeNull()
  await press('Robes')
  expect(labelled('Women: Robes · Skimpy')).toBeTruthy()
  // Whoever has a rule of their own does not follow the sliders any more, until they do again.
  await open('Guards')
  await choose('Clothes for Guards', 'Fine clothes')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([{ ...RACK.everyone[0], kinds: ['fine'] }])
  await choose('Clothes for Guards', 'As in General')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
})

test('somebody with new clothes and a hat counts once, and a hat alone leaves the clothes', async () => {
  const [guard] = PLAN.plan!.npcs
  const hat = { id: '0x5~Shop.esp', name: 'Fur Hat' }
  const npcs = [
    { ...guard!, what: 'piece', gets: hat },
    { ...guard!, what: 'outfit' },
    { ...guard!, id: '8', name: 'Olaf', what: 'piece', gets: hat },
  ]
  const looks = {
    [guard!.gets.id]: [{ id: 'a', name: 'Plate', place: 'body' }],
    [hat.id]: [{ ...hat, place: 'head' }],
  }
  const not = [{ ...guard!, why: 'keeps the clothes of their own group' }]
  await made(() => ({ ...SHOP, plan: { problems: [], npcs, not, looks } }))
  await press('Dress everyone')
  await until(() => status() === '2 people get new clothes once you save.')
  await open('Guards')
  expect(lines()).toEqual([
    [guard!.name, 'Plate with Fur Hat'],
    ['Olaf', 'Their own clothes with Fur Hat'],
  ])
  expect(text('.at-pane')).toContain('2 of 150 people')
  expect(text('.at-pane')).toContain('Keeps the clothes of their own group: 1 person.')
  await press(guard!.name)
  await until(() => document.querySelector('.card .gets'))
  const parts = [...document.querySelectorAll('.card .gets .muted > span')]
  expect(parts.map((part) => part.textContent)).toEqual(['Body: Plate', 'Head: Fur Hat'])
})

test('a type has its subtypes below it, and a search finds each of them', async () => {
  const sent = await made(() => RACK)
  await press('Dress everyone')
  await open('Guards')
  const kinds = async () => {
    await looked()
    return sent.at(-1)!.rules[0]?.kinds
  }
  const label = 'Clothes for Guards'
  expect(tile(label, 'Light armor').textContent).toContain('5 outfits')
  // Without plain ones, it says what there is.
  expect(tile(label, 'Robes').textContent).toContain('Only skimpy ones, 4 outfits')
  expect(isOff(tile(label, 'Heavy armor'))).toBe(true)
  await choose(label, 'Light armor')
  expect(await kinds()).toEqual(['light'])
  const below = 'Light armor: ' + label
  expect(chosen(below)).toEqual(['Any light armor'])
  await choose(below, 'Elven')
  expect(await kinds()).toEqual(['light/elven'])
  expect(chosen(label)).toEqual(['Light armor'])
  await choose(below, 'Skimpy')
  expect(chosen('Skimpy light armor: ' + label)).toEqual(['Any skimpy light armor'])
  await type(labelled('Find a type'), 'elven light')
  expect(choices(label)).toEqual([
    'Light armor · Elven3 outfits',
    'Light armor · Skimpy · Elven1 outfit',
  ])
  await choose(label, 'Light armor · Skimpy · Elven')
  expect(await kinds()).toEqual(['light/skimpy/elven'])
  await type(labelled('Find a type'), 'dwarven')
  expect(text('.at-pane')).toContain('These mods have no such type.')
  await type(labelled('Find a type'), '')
  await choose(label, 'Match what they wear now')
  expect(await kinds()).toEqual([])
  await open('People')
  expect(lines('Factions and groups')[0]![1]).toBe('Match what they wear now')
  // The same search is there for what the mods have.
  await open('Your mods')
  await type(labelled('Find a mod or an item'), 'vine')
  expect(wardrobe()).toHaveLength(1)
  // Its name, its type and its mod, in any order.
  await type(labelled('Find a mod or an item'), 'elven shop vine')
  expect(wardrobe()).toHaveLength(1)
  await type(labelled('Find a mod or an item'), 'vine daedric')
  expect(text('.at-pane')).toBe('No mod and no item has this name.')
})

test('all clothes stand by their types, to find one and to say what it is', async () => {
  const odds = {
    ...{ name: 'Odds.esp', title: 'Odds and Ends', game: false, worn: 0, left_out: 0 },
    clothes: {
      light: [
        { id: '0x4~Odds.esp', name: 'Bark Gloves', place: 'hands' },
        { id: '0x1~Odds.esp', name: 'Bark' },
      ],
      strong: some(12, 'Odds.esp', 'Plate'),
    },
    unsorted: { 'it is one of a kind': [{ id: '0x2~Odds.esp', name: 'Thing' }] },
    creatures: [{ id: '0x3~Odds.esp', name: 'Wing' }],
  }
  const styles = TYPES.styles.map((one) => ({
    ...one,
    for: one.id === 'elven' ? 'Only for cooks' : undefined,
  }))
  const types = { ...TYPES, styles }
  const sent = await made(() => ({ ...RACK, types, mods: [...RACK.mods, odds] }))
  const label = 'Types to see'
  const heads = () =>
    [...document.querySelectorAll('.at-pane h3')].slice(1).map(({ textContent }) => textContent)
  await open('All clothes')
  expect(choices(label)).toEqual([
    ...['All38', 'Light armor8', 'Strong armor12', 'Robes4', 'Fine clothes5', 'Hats and hoods7'],
    ...['Skimpy clothes5', 'Without a type1', 'Made for creatures1'],
  ])
  expect(heads()).toEqual([
    ...['Light armor', 'Strong armor', 'Robes', 'Fine clothes', 'Hats and hoods'],
    ...['Without a type', 'Made for creatures'],
  ])
  // Gloves come after the armor. Of many there are a few, until somebody wants to see that type.
  expect(choices('Light armor').at(-1)).toBe('Bark GlovesOdds and Ends')
  expect(choices('Strong armor')).toHaveLength(10)
  await choose(label, 'Strong armor')
  expect(choices('Strong armor')).toHaveLength(12)

  await choose(label, 'Light armor')
  const below = 'Light armor: ' + label
  expect(choices(below)).toEqual(['All light armor8', 'Elven3', 'Skimpy1'])
  expect(heads()).toEqual([
    ...['Light armor · Elven', 'Light armor · Skimpy', 'Light armor, without a subtype'],
  ])
  await choose(below, 'Skimpy')
  expect(choices('Skimpy light armor: ' + label)).toEqual(['All skimpy light armor1', 'Elven1'])
  await choose(below, 'Elven')
  expect(heads()).toEqual(['Light armor · Elven'])
  expect(chosen(label)).toEqual(['Light armor'])
  // It says who gets this type by itself.
  expect(text('.at-pane .part:last-child > header')).toContain('Only for cooks')
  expect(choices('Light armor · Elven')[0]).toContain('Only for cooks')
  // What somebody says that it is moves it there.
  await type(select('Type of Leaf 1'), 'light')
  expect(choices(below)).toEqual(['All light armor8', 'Elven2', 'Skimpy1'])
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({ '0x9Leaf1~Shop.esp': 'light' })

  // All that are together can become another type at once, but what is for nobody stays so.
  await choose('Light armor · Elven', 'Leaf 0')
  await choose(below, 'All light armor')
  await type(select('Type of all: Light armor, without a subtype'), 'robes')
  await choose(below, 'Elven')
  expect(document.querySelector('[aria-label^="Type of all"]')).toBeNull()
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({
    ...{ '0x9Leaf0~Shop.esp': null, '0x9Leaf1~Shop.esp': 'robes', '0x1~Odds.esp': 'robes' },
    ...{ '0x4~Odds.esp': 'robes', '0x9Leather0~Shop.esp': 'robes' },
    ...{ '0x9Leather1~Shop.esp': 'robes' },
  })
  expect(choices(below)).toEqual(['All light armor3', 'Elven2', 'Skimpy1'])
  await choose(label, 'Robes')
  await type(select('Type of all: Robes, without a subtype'), '*automatic')
  await looked()
  expect(sent.at(-1)!.clothes).toEqual({ '0x9Leaf0~Shop.esp': null })
  await choose(label, 'Light armor')
  await choose(below, 'Elven')
  expect(choices(below)).toEqual(['All light armor8', 'Elven3', 'Skimpy1'])
  await choose('Light armor · Elven', 'Leaf 0')

  // The search goes through all types if the chosen one has nothing of it.
  await type(labelled('Find clothes or a mod'), 'veil')
  expect(choices(label)).toEqual(['All4', 'Robes4', 'Skimpy clothes4'])
  expect(chosen(label)).toEqual(['All'])
  await type(labelled('Find clothes or a mod'), 'odds and')
  expect(choices(label)[0]).toBe('All16')
  await type(labelled('Find clothes or a mod'), 'daedric')
  expect(text('.at-pane')).toContain('Nothing has this name.')
  await type(labelled('Find clothes or a mod'), '')
  await choose(label, 'Skimpy clothes')
  expect(heads()).toEqual(['Light armor · Skimpy', 'Robes · Skimpy'])

  await choose(label, 'Without a type')
  expect(heads()).toEqual(['Without a type'])
  await type(select('Type of Thing'), 'fine')
  expect(choices(label)).toContain('Fine clothes6')
  expect(choices(label).join()).not.toContain('Without a type')
  await type(select('Type of Thing'), '')
  expect(choices(label)).toContain('Without a type1')
  await open('Your mods')
  await press('Clothes of Odds and Ends')
  await open('All clothes')
  expect(choices(label)[0]).toBe('All22')
})

test('a list from before says the same, until a slider takes its place', async () => {
  const names = ['Jarls', 'Guards', 'Bards', 'Mages']
  const everyone = names.map((name) => ({ ...PLAN.everyone[0]!, name, who: { groups: [name] } }))
  const groups = names.map((name) => ({ name, npcs: 9 }))
  // Everybody was dressed, then the bards were turned off, and the guards got robes.
  const rules = [everyone[0]!, { ...everyone[1]!, kinds: ['robes'] }, everyone[3]!]
  const saved = { rules, clothes: {} }
  const sent = await made(() => ({ ...RACK, everyone, groups, saved, needed: false }))
  await until(() => status().endsWith('it is saved.'))
  expect(sent.at(-1)!.rules).toEqual(rules)
  expect(labelled('New clothes for everyone').textContent).toBe('On')
  await open('Jarls')
  expect(chosen('Clothes for Jarls')).toEqual(['Match what they wear now'])
  await open('General')
  await slide('Men: Fine clothes', 10)
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Guards'])
  expect(sent.at(-1)!.general).toEqual({
    women: {},
    men: { fine: 10 },
    others: true,
    keeps: ['Bards'],
  })
  await open('Bards')
  expect(text('.at-pane')).toContain('They wear their own clothes from the game.')
  await press('Undo changes')
  await looked()
  expect(sent.at(-1)).toEqual(saved)
})

test('the list of people has all adults, and each piece of what they wear', async () => {
  const one = { other_records: [], woman: null }
  const npcs = [
    { ...one, id: '3', name: 'Olaf' },
    { ...one, id: '7', name: 'Ulfric', group: 'Jarls', wears: 'JarlClothes' },
    { ...one, id: '8', name: 'Bandit', wears: null },
    { ...one, id: '9', name: 'Bandit' },
    { ...one, id: '10', name: 'Nobody', placeholder: true },
  ]
  const pieces = [
    ['Velvet Coat', 'body'],
    ['Velvet Shoes', 'feet'],
    ['Fur Hat', 'head'],
    ['Felt Hat', 'head'],
  ].map(([name, place], i) => ({ id: `0x${i}~Shop.esp`, name: name!, place: place! }))
  const plan = { ...SHOP.plan!, looks: { '0x3~Shop.esp': pieces } }
  await made(() => ({ ...SHOP, npcs, plan }))
  // Without any rules, everybody is there too.
  await open('People')
  expect(lines('Individual people')).toEqual([
    ['Olaf', 'Their own clothes'],
    ['Ulfric (Jarls)', 'Their own clothes: Jarl Clothes'],
  ])
  expect(lines('Several people with one name')).toEqual([
    ['Bandit', 'Their own clothes', '2 people'],
  ])
  await press('Dress everyone')
  await looked()
  await find('felt hat')
  expect(lines().map(([name]) => name)).toEqual(['Hilde', 'Olaf'])
  // Also who wears what.
  await find('coat hilde')
  expect(lines().map(([name]) => name)).toEqual(['Hilde'])
  await press('Hilde')
  await until(() => document.querySelector('.card .gets'))
  const all = [...document.querySelectorAll('.card .gets .muted > span')]
  expect(all.map((part) => part.textContent)).toEqual([
    ...['Body: Velvet Coat', 'Head: Fur Hat, Felt Hat', 'Feet: Velvet Shoes'],
  ])
  await find('nobody here')
  expect(text('.at-pane')).toBe('No adult has this name.')
  // Somebody without any rule can get one.
  await find('ulfric')
  await press('Ulfric (Jarls)')
  await until(() => button('Choose clothes: Ulfric'))
  await press('Choose clothes: Ulfric')
  expect(text('.at-logbar h2')).toBe('Ulfric')
})
