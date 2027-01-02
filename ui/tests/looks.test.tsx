import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Form, Looks, LooksPlayed, LooksRule, LooksRules, Ring, Sex, Shown } from '../looks'
import type { Card } from '../people'
import type { Desk } from '../requests'
import { put, together } from '../features/Person'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
  hold,
  isOff,
  key,
  labelled,
  mount,
  press,
  profile,
  text,
  type,
  until,
  visit,
  wait,
} from './app'

app.own = true

const data = (file: string) => join(app.dir, 'test-data', file)
const LIST = data.bind(null, 'SKSE/Plugins/AtriumLooks.txt')
const read = () => readFileSync(LIST(), 'utf8')
const status = () => text('.at-bench :is(footer, .none) > [role=status]')
const dialog = () => document.querySelector('.at-bench')
/** What Tools says about it. */
const state = () => text('.at-toollist [data-id]:has([aria-label="Edit NPC looks"]) .status')
/** Opens one of the lines at the left. */
const go = (name: string) =>
  act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-bench nav .ln')]
      .find((line) => line.querySelector('span')!.textContent === name)!
      .click(),
  )
/** What is in the list below this title, or of people. Without the buttons and the tags of each. */
const lines = (title?: string) => {
  const parts = [...document.querySelectorAll('.at-pane .part')]
  const part = title && parts.find((part) => part.querySelector('h3')!.textContent === title)
  const all = part ? [...part.querySelectorAll('li')] : document.querySelectorAll('.people > li')
  return [...all].map((li) =>
    [...li.querySelectorAll(':scope > :is(span, .at-link):not(.tags), :scope > div > span')].map(
      (child) => child.textContent!.trim(),
    ),
  )
}
/** All with this name, also if each type has a list of its own: "Shapes: Slim". */
const tiles = (label: string) => {
  const lists = `[role$='group']:is([aria-label="${label}"], [aria-label^="${label}: "])`
  const all = [...document.querySelectorAll<HTMLButtonElement>(`${lists} button[role]`)]
  return all.length ? all : [...labelled(label).querySelectorAll<HTMLButtonElement>('button[role]')]
}
/** The headings below the first one, on a page with all looks of one kind. */
const heads = () =>
  [...document.querySelectorAll('.shelved .part h3')].slice(1).map((one) => one.textContent)
/** Each type with its number, and then those below it. */
const cards = (title: string) => {
  const parts = [...document.querySelectorAll('.at-pane .part')]
  const part = parts.find((part) => part.querySelector('h3')!.textContent === title)!
  return [...part.querySelectorAll('.types > li')].map((li) =>
    [...li.querySelectorAll('.named > *, .subs > *')].map((one) => one.textContent),
  )
}
const choices = (label: string) => tiles(label).map((tile) => tile.textContent)
const choose = (label: string, name: string) =>
  act(async () =>
    tiles(label)
      .find((tile) => tile.querySelector('.name')!.textContent === name)!
      .click(),
  )
const chosen = (label: string) =>
  tiles(label)
    .filter((tile) => tile.getAttribute('aria-checked') === 'true')
    .map((tile) => tile.querySelector('.name')!.textContent)
const find = async (name: string) => {
  await go('People')
  await type(labelled('Find people'), name)
}
/** Opens the page with all shapes, skins or tattoos. */
const see = async (what: string) => {
  await go('Your mods')
  await press('All ' + what)
}
const off = (label: string) => isOff(button(label)!)
const looked = () => until(() => dialog() && !status().startsWith('Looking'))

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
async function deployed() {
  bridge({ deployment: { type: 'choose' } })
  const { id, revision } = await profile()
  const plan = bridge({ deployment: { type: 'preview', target: { id, revision } } })
  bridge({ deployment: { type: 'apply', id: (plan as { id: string }).id } })
}
/** Opens the window from the page Tools. */
async function show(props: { desk?: Desk } = {}) {
  await mount(props)
  await visit('tools')
  await until(() => button('Run NPC looks'))
  await press('Run NPC looks')
  await looked()
}
/** A deployed profile with RaceMenu and two skins. The program is the stand-in beside the bridge. */
async function open() {
  await dispatch({ type: 'load' })
  const rows = [
    mod(1, 'RaceMenu', 'SKSE/Plugins/skee64.dll'),
    mod(2, 'Fair', 'Fair.esp'),
    mod(3, 'Rough', 'Rough.esp'),
  ]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  await deployed()
  await show()
}

test('one press gives everyone a look, and nothing changes before the second one', async () => {
  await open()
  expect(status()).toBe('Your mods have 1 shape and 2 skins that fit.')
  expect(state()).toBe('Not used yet')
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  expect(status()).toBe('4 people get a look once you save.')
  expect(state()).toBe('Not saved yet')
  expect(document.querySelector('[aria-label="Tools, looks not saved yet"]')).not.toBeNull()
  expect(button('A look for everyone')!.textContent).toBe('On')
  await find('of the')
  expect(lines()[0]).toEqual(['First of the Farmers', 'Slim with Fair, Rough'])
  expect(existsSync(LIST())).toBe(false)

  // The window also shows what the deploy says.
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-bench .at-note')).toContain('The looks are saved')
  expect(read()).toContain('Fair, Rough')
  // The list for the clothes is another one.
  expect(localStorage.getItem('atrium.clothing')).toBeNull()
  await until(() => state() === 'In the game')
  await until(() => status().endsWith('it is saved.'))
  expect(button('Save and deploy')).toBeUndefined()
  // What was saved comes back in another order, and is the same all the same.
  expect(button('Undo changes')).toBeUndefined()

  // A copy of the profile or another PC has the same list.
  localStorage.removeItem('atrium.looks')
  await show()
  await until(() => status().endsWith('it is saved.'))
  expect(button('A look for everyone')!.textContent).toBe('On')
})

test('without a list, people look as before', async () => {
  await open()
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  await press('Run NPC looks')
  await until(() => status().endsWith('it is saved.'))
  await press('A look for everyone')
  await until(() => button('Save and deploy'))
  expect(status()).toBe('Everybody looks as before again once you save.')
  // It can be taken back until then.
  await press('Undo changes')
  await until(() => status().endsWith('it is saved.'))
  await press('A look for everyone')
  await until(() => button('Save and deploy'))
  await press('Save and deploy')
  await until(() => !existsSync(LIST()))
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('Everybody looks as before again.')
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true, true, true, false])
})

test('a group has its own look, and stands in its place', async () => {
  await open()
  await go('Farmers')
  expect(chosen('Shape of women for Farmers')).toEqual(['Automatic'])
  await choose('Shape of women for Farmers', 'Any shape')
  await go('Guards')
  // The names say who they are for.
  expect(choices('Shape of men for Guards')).toEqual([
    'AutomaticAs they are now',
    'OldMen. Made for another body',
  ])
  await choose('Shape of women for Guards', 'Slim')
  await choose('Skin for Guards', 'Fair')
  await looked()
  await go('People')
  // Guards come first, whenever somebody gives them a look.
  expect(lines('Factions and groups')).toEqual([
    ['Guards', 'Slim. Fair', '2 of 2 people'],
    ['Farmers', 'Any shape for women', '2 of 2 people'],
  ])
  await go('Your mods')
  expect(cards('1 shape')).toEqual([
    ['Slim', '1', 'Slender 1'],
    ['Other', '1'],
    ['Small', '1'],
  ])
  expect(lines('1 shape').slice(-2)).toEqual([
    ['Without a type', 'Old', '1'],
    ['Left out', 'Is only for tests: 1', '1'],
  ])
  expect(cards('2 skins')).toEqual([['Light', '2']])
  await go('Farmers')
  await choose('Shape of women for Farmers', 'Automatic')
  await choose('Skin for Farmers', 'Rough')
  // Who gets a tattoo is a second question.
  expect(document.querySelector('[aria-label="How many of Farmers get a tattoo"]')).toBeNull()
  await choose('Tattoos for Farmers', 'Leaf')
  expect(chosen('How many of Farmers get a tattoo')).toEqual(['One in four'])
  await choose('How many of Farmers get a tattoo', 'All of them')
  expect(chosen('How many of Farmers get a tattoo')).toEqual(['All of them'])
  await looked()
  await find('of the')
  expect(lines()[0]).toEqual(['First of the Farmers', 'Rough and Leaf'])
  // Several can count, and without any it is as before.
  await go('Farmers')
  await choose('Skin for Farmers', 'Fair')
  expect(chosen('Skin for Farmers')).toEqual(['Fair', 'Rough'])
  await choose('Skin for Farmers', 'Automatic')
  await choose('Tattoos for Farmers', 'Automatic')
  await looked()
  expect(status()).toBe('2 people get a look once you save.')
  expect(document.querySelectorAll('nav .ln.own')).toHaveLength(1)
  // Those with a look come first.
  await find('of the')
  expect(lines().at(-1)).toEqual(['Second of the Farmers', 'As in the game'])
  await go('General')
  await press('A look for everyone')
  await looked()
  await go('Guards')
  // Now automatic is any shape, so this is not there twice.
  expect(choices('Shape of men for Guards')).toEqual([
    'AutomaticAny shape that fits',
    'OldMen. Made for another body',
  ])
  await go('General')
  await press('A look for everyone')
  // That is for the groups too, and turned on again they have their looks back.
  expect(document.querySelectorAll('nav .ln.own')).toHaveLength(0)
  await press('A look for everyone')
  await go('Guards')
  expect(chosen('Skin for Guards')).toEqual(['Fair'])
  await go('General')
  await press('A look for everyone')
  await go('Your character')
  await choose('Shape of your character', 'Slim')
  await looked()
  expect(status()).toBe('Only your character gets a shape once you save.')
  await choose('Shape of your character', 'No change')
  await looked()
  expect(button('Save and deploy')).toBeUndefined()
  expect(button('Undo changes')).toBeUndefined()
})

test('a shape for your character goes by who you play', async () => {
  ownSex = 'male'
  await made(() => ({ ...TWO, saved: null }))
  await go('Your character')
  const names = () => choices('Shape of your character')
  const isForMen = (all: string[]) => all.map((name) => name.includes('Men'))
  const order = isForMen(names().slice(1))
  expect(order).toEqual([...order].sort().reverse())
  expect(order).toContain(true)
  expect(text('.at-pane')).not.toContain('you play a')
  await choose('Shape of your character', 'Slim')
  expect(text('.at-pane')).toContain('“Slim” is for women, but you play a man in your newest save.')
  ownSex = null
})

test('one press leaves somebody alone, in the next deploy too', async () => {
  await open()
  const followers = () => button('A look for followers')!.textContent
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  await find('of the')
  await press('Second of the Guards')
  const answer = hold('looks')
  await press('Never change: Second of the Guards')
  await until(() => status().startsWith('Looking'))
  expect(status()).toBe('Looking at who gets what')
  expect(document.querySelector('.at-bench > [role=progressbar]')).not.toBeNull()
  answer()
  await until(() => status().startsWith('2 people'))
  // It counts for all records of this person, and nobody else moves to this place.
  expect(lines().slice(0, 3)).toEqual([
    ['First of the Farmers', 'Slim with Fair, Rough'],
    ['First of the Guards', 'As in the game: you chose it', 'Never changes'],
    ['Second of the Farmers', 'Slim with Fair, Rough'],
  ])
  await go('General')
  expect(followers()).toBe('Off')
  await press('A look for followers')
  await until(() => followers() === 'On')
  // The switch moves at once, and then the program looks again.
  await until(() => status().endsWith('once you save.') && !isOff(button('Save and deploy')!))
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  const list = JSON.parse(readFileSync(data('Atrium looks.json'), 'utf8')) as { people: object }
  const never = ['0xFirst~Guards.esp', '0xSecond~Guards.esp']
  expect(list.people).toEqual({ never, followers: true })

  await press('Run NPC looks')
  await until(() => status().endsWith('it is saved.'))
  await find('of the')
  await press('First of the Guards')
  await press('Can change again: First of the Guards')
  await until(() => status() === '4 people get a look once you save.')
  await press('Second of the Guards')
  expect(button('Never change: Second of the Guards')).toBeDefined()
})

const person = (name: string) => ({
  ...{
    id: `0x${name}`,
    other_records: [],
    name,
    shape: 'one of A, B',
    shape_by: 'by a rule',
    skin: null,
    skin_by: 'no rule',
  },
  paints: [],
})
/** An answer where not each look says what it is. */
type Rough = Omit<Looks, 'presets' | 'skins' | 'paints' | 'kinds'> & {
  presets: Untyped<Looks['presets']>
  skins: Untyped<Looks['skins']>
  paints: Untyped<Looks['paints']>
}
type Untyped<All extends { kind: string }[]> = (Omit<All[0], 'kind'> & { kind?: string })[]
const KINDS: Looks['kinds'] = {
  presets: ['slim', 'athletic', 'athletic/toned', 'athletic/muscular', 'curvy', 'other'],
  skins: ['light', 'dark', 'other'],
  paints: [
    ...['tattoos', 'tattoos/back', 'tattoos/back/dragons', 'tattoos/arms', 'makeup'],
    ...['body-hair', 'body-hair/pubic', 'body-hair/chest-and-belly'],
  ],
  names: {
    ...{ slim: 'Slim', athletic: 'Athletic', toned: 'Toned', muscular: 'Muscular', curvy: 'Curvy' },
    ...{ other: 'Other', light: 'Light', dark: 'Dark', tattoos: 'Tattoos', back: 'Back' },
    ...{ arms: 'Arms', dragons: 'Dragons', makeup: 'Makeup', small: 'Small', large: 'Large' },
    ...{ 'body-hair': 'Body hair', pubic: 'Pubic', 'chest-and-belly': 'Chest and belly' },
  },
  made_for: ['Orcs', 'Guards'],
  usual: { 'body-hair/pubic': 'female', 'body-hair/chest-and-belly': 'male', makeup: 'female' },
}
const whole = ({ presets, skins, paints, ...is }: Rough): Looks => ({
  ...is,
  presets: presets.map((one) => ({ kind: 'other', by: ['its name'], ...one })),
  skins: skins.map((one) => ({ kind: 'other', by: ['its name'], ...one })),
  paints: paints.map((one) => ({ kind: 'tattoos', by: ['its name'], ...one })),
  kinds: KINDS,
})
const IS: Rough = {
  needed: true,
  groups: [
    { name: 'Jarls', npcs: 0 },
    { name: 'Guards', npcs: 150 },
  ],
  presets: [
    { name: 'Lean', sex: 'male', fits: false },
    { name: 'Both', sex: 'female', fits: true },
    { name: 'Both', sex: 'male', fits: false },
  ],
  skins: [],
  paints: [],
  plan: {
    rules: [{ name: 'Guards', shapes: 150, skins: 3, paints: 0 }],
    needs: [],
    problems: [
      { title: 'Does not fit', lines: ['One', 'Two'] },
      { title: 'A guess', lines: ['Three'], is_hint: true },
    ],
    notes: ['A note'],
    npcs: [
      { ...person('Left out'), shape: null },
      ...Array.from({ length: 150 }, (_, i) => person(`Guard ${i}`)),
      { ...person('Only painted'), shape: null, paints: ['Runes: Oak'] },
    ],
  },
  saved: null,
  people: { never: [], followers: false },
}
/** Who was asked never to change. */
let never: string[]
/** What the last game did. */
let played: LooksPlayed | null = null
let ownSex: Sex | null = null
/** How often NPC clothing was asked who gets what. */
let clothing = 0
/** The window with this answer, and the rules that it sent. */
type Asked = { name: string; sex: Sex; file: string; weight?: number }
/** What the program says about how a shape looks. */
let figure: (shape: Asked, turns: boolean) => Shown = () => ({})
async function made(
  answer: (rules: LooksRules) => Rough | string,
  first = true,
  about?: (id: string) => Promise<Card>,
) {
  const sent: LooksRules[] = []
  const ask = (async (type: string, body: { rules: LooksRules; id: string; ids: string[] }) => {
    if (type === 'neverChange') never = body.ids
    if (type === 'clothing') clothing++
    if (type === 'person' && about) return about(body.id)
    if (type === 'looks') {
      sent.push(body.rules)
      const is = answer(body.rules)
      if (typeof is === 'string') throw { code: 'LOOKS', message: is }
      const some = body.rules.everybody || body.rules.heights || body.rules.rules.length
      const adults = is.plan?.npcs.map((one) => ({ ...one, shape: null, skin: null, paints: [] }))
      return whole(some ? is : { ...is, plan: null, adults, needed: false })
    }
    if (type === 'tattooPictures')
      return (body as unknown as { textures: string[] }).textures.map((texture) => ({
        ...{ texture, file: texture === 'elm.dds' ? null : 'picture of ' + texture, why: null },
      }))
    if (type === 'shapeFigures') {
      const { shapes, turns } = body as unknown as { shapes: Asked[]; turns: boolean }
      return shapes.map((one) => figure(one, turns))
    }
    if (type === 'looksPlayed') return played
    if (type === 'ownSex') return ownSex
    if (type === 'keepLooks') throw { code: 'LOOKS', message: 'The disk is full.' }
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await dispatch({ type: 'load' })
  if (first) await deployed()
  await show({ desk: { ...desk, ask } })
  return sent
}

test('it offers only what is there, and finds somebody in a long list', async () => {
  const sent = await made(() => IS)
  const groups = [...document.querySelectorAll('.at-bench .cats .ln')]
  expect(groups.map(({ textContent }) => textContent)).toEqual(['Guards150'])
  await go('Your character')
  expect(choices('Shape of your character')).toEqual([
    'No change',
    'BothWomen',
    'LeanMen. Made for another body',
  ])
  await go('Guards')
  expect(document.querySelector('[aria-label="Skin for Guards"]')).toBeNull()
  // For men it is made for another body, so there it does not count.
  expect(choices('Shape of men for Guards').join()).not.toContain('Both')
  await choose('Shape of women for Guards', 'Both')
  await looked()
  expect(sent.at(-1)).toEqual({
    everybody: false,
    player: null,
    rules: [
      {
        ...{ name: 'Guards', who: { groups: ['Guards'] }, presets: ['Both'], skins: [] },
        ...{ paints: [], chance: 25, except: { groups: ['Jarls'] } },
      },
    ],
  })
  await go('People')
  expect(lines('Factions and groups')).toEqual([['Guards', 'Both', '0 of 150 people']])
  await go('General')
  // What is wrong comes first, and what is only good to know comes after all choices.
  const parts = [...document.querySelectorAll('.at-pane .part h3')].map((one) => one.textContent)
  expect([parts[0], parts.at(-1)]).toEqual(['What does not work yet', 'Good to know'])
  expect(lines('What does not work yet')).toEqual([['Does not fit', 'One. Two']])
  expect(lines('Good to know')).toEqual([['A guess', 'Three'], ['A note']])
  expect(status()).toBe('151 people get a look once you save.')
  // Whoever gets nothing is at the end.
  await find('u')
  expect(lines()).toHaveLength(100)
  expect(lines()[0]![0]).toBe('Guard 0')
  await find('guard 149')
  expect(lines()).toEqual([['Guard 149', 'A or B']])
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('Can’t save the looksThe disk is full.')
})

/** Chooses one of a list. */
const select = (label: string, value: string) =>
  act(async () => {
    const list = labelled<HTMLSelectElement>(label)
    list.value = value
    list.dispatchEvent(new Event('change', { bubbles: true }))
  })
/** Moves a slider. */
const slide = async (label: string, value: number | string) => {
  await type(labelled<HTMLInputElement>(label), String(value))
  await act(async () => labelled(label).dispatchEvent(new Event('change', { bubbles: true })))
}
const share = (label: string) => labelled<HTMLInputElement>(label).value

/** A woman and a man, and shapes and skins of several mods. */
const TWO: Rough = {
  ...IS,
  groups: [{ name: 'Guards', npcs: 2, women: 2, men: 0 }],
  presets: [
    { name: 'Lean', sex: 'male', fits: true, size: 0.4 },
    { name: 'Slim', sex: 'female', fits: true, mod: 'Shapes of the North', size: -11.7 },
  ],
  skins: [
    { name: 'Fair', sexes: ['female'], fits: true, mod: 'Fair', megabytes: 1234 },
    { name: 'Rough', sexes: ['male'], fits: true, now: true },
  ],
  paints: [
    { name: 'Runes: Oak', places: ['body'], mod: 'Runes', texture: 'oak.dds' },
    { name: 'Runes: Elm', places: ['body'], sexes: ['male'], fits: false, texture: 'elm.dds' },
  ],
  plan: {
    ...IS.plan!,
    npcs: [
      { ...person('Hilde'), other_records: ['0xHilde2'], woman: true, group: 'Guards' },
      { ...person('Olaf'), woman: false },
    ],
  },
}

test('an answer that the window cannot show does not take the rest of Atrium with it', async () => {
  let broken = true
  const report = console.error
  console.error = () => {}
  await made(() => (broken ? ({ ...IS, groups: undefined } as unknown as Rough) : IS))
  await until(() => status()?.startsWith('Something in this window'))
  expect(text('.at-bench h1, .at-bench h2')).toBe('NPC looks')
  await press('Try again')
  expect(status()).toContain('Something in this window')
  await press('Close')
  expect(dialog()).toBeNull()
  expect(button('Run NPC looks')).toBeDefined()
  broken = false
  console.error = report
})

test('all tattoos that were searched for can be turned off at once', async () => {
  const paints = Array.from({ length: 30 }, (_, i) => ({
    ...{ name: `${i < 27 ? 'Marks' : 'Runes'} ${i}`, places: ['face'] },
  }))
  const sent = await made(() => ({ ...TWO, paints: [...paints, { ...paints[0]!, name: 'Odd' }] }))
  await press('Give everyone a look')
  await looked()
  await see('tattoos and paint for women and men')
  const marks = paints.slice(0, 27).map(({ name }) => name)
  await type(labelled('Find a tattoo'), 'runes')
  await press('Turn off these 3')
  await looked()
  await type(labelled('Find a tattoo'), 'marks')
  await press('Turn off these 27')
  await looked()
  expect(sent.at(-1)!.without!.paints).toHaveLength(30)
  await press('Turn on these 27')
  await looked()
  const { without } = sent.at(-1)!
  expect(without!.paints).toEqual(['Runes 27', 'Runes 28', 'Runes 29'])
  expect(chosen('Tattoos and paint')).toEqual(marks.slice(0, 24))
  // Without a search it would be all of them.
  await type(labelled('Find a tattoo'), '')
  expect(button('Turn off these 28')).toBeUndefined()
})

test('what is only for tests is left out, until somebody says what it is', async () => {
  const why = 'is only for tests'
  const zero = { name: 'Zeroed', sex: 'female' as const, fits: true, size: -4, out: why }
  const sent = await made(() => ({ ...TWO, presets: [...TWO.presets, zero] }))
  await press('Give everyone a look')
  await looked()
  await see('shapes')
  expect(choices('Shapes').join()).not.toContain('Zeroed')
  await go('Guards')
  const label = 'Shape of women for Guards'
  expect(choices(label).join()).not.toContain('Zeroed')
  await go('Your mods')
  await press('Left out')
  expect(choices('Shapes')).toHaveLength(1)
  expect(isOff(tiles('Shapes')[0])).toBe(true)
  await press('Change the type of Zeroed')
  await select('Type of Zeroed', 'slim')
  await looked()
  expect(sent.at(-1)!.types).toEqual({ presets: { Zeroed: { kind: 'slim' } } })
  // It stays there as long as somebody can still change their mind.
  expect(choices('Shapes')).toEqual(['ZeroedSlim. Women. About as big as now'])
  expect(heads()).toEqual(['Left out'])
  await go('Guards')
  await choose(label, 'Zeroed')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['Zeroed'])
})

test('what nobody should get by chance can be turned off', async () => {
  const curvy = { name: 'Curvy', sex: 'female' as const, fits: true }
  const presets = [...TWO.presets, curvy, { name: 'Tall', sex: 'female' as const, fits: false }]
  const sent = await made(() => ({ ...TWO, presets }))
  await press('Give everyone a look')
  await looked()
  await see('shapes')
  expect(text('.at-logbar h2')).toBe('Shapes')
  expect(chosen('Shapes')).toEqual(['Slim', 'Curvy', 'Lean'])
  const tall = tiles('Shapes').at(-1)!
  expect([isOff(tall), tall.textContent]).toEqual([true, 'TallWomen. Made for another body'])
  await see('skins')
  expect(choices('Skins')).toContain('FairWomen. 1,234 MB')
  await see('shapes')
  await choose('Shapes', 'Slim')
  await looked()
  expect(sent.at(-1)!.without).toEqual({ presets: ['Slim'] })
  expect(chosen('Shapes')).toEqual(['Curvy', 'Lean'])
  await go('General')
  expect(document.querySelector('.ln.own')!.textContent).toBe('Your mods')
  await go('Your mods')
  expect(text('.at-pane .part')).toContain('3 shapesAll shapes1 turned off.')
  await go('General')

  // A group that gets any shape does not get this one, but it can still be chosen.
  await press('A look for everyone')
  await go('Guards')
  await choose('Shape of women for Guards', 'Any shape')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['*women'])
  await choose('Shape of women for Guards', 'Slim')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['*women', 'Slim'])

  await go('General')
  await see('shapes')
  await choose('Shapes', 'Slim')
  await looked()
  expect(sent.at(-1)!.without).toBeUndefined()
})

test('a shape that is turned off comes on top of any shape, and only that stays after Undo', async () => {
  const more = ['Curvy', 'Tall'].map((name) => ({ name, sex: 'female' as const, fits: true }))
  const men = ['Broad', 'Thin'].map((name) => ({ name, sex: 'male' as const, fits: true }))
  const sent = await made(() => ({ ...TWO, presets: [...TWO.presets, ...more, ...men] }))
  const label = 'Shape of women for Guards'
  const now = () => [...(sent.at(-1)!.rules[0]?.presets ?? [])].sort()
  await go('Guards')
  await choose(label, 'Any shape')
  await looked()
  expect(now()).toEqual(['*women'])
  const turn = async (name: string) => {
    await go('General')
    await see('shapes')
    await choose('Shapes', name)
    await looked()
  }
  await turn('Curvy')
  expect(now()).toEqual(['*women'])
  await go('Guards')
  expect(chosen(label)).toEqual(['Any shape'])
  // It comes beside the others.
  await choose(label, 'Curvy')
  await looked()
  expect(now()).toEqual(['*women', 'Curvy'])
  expect(chosen(label)).toEqual(['Any shape', 'Curvy'])
  await choose(label, 'Curvy')
  await looked()
  expect(now()).toEqual(['*women'])
  // Another one stands in the place of any.
  await choose(label, 'Slim')
  await looked()
  expect(now()).toEqual(['Slim'])

  await press('Undo changes')
  await looked()
  expect(sent.at(-1)).toEqual({ everybody: false, player: null, rules: [] })
  // On its own it changes nothing, so there is nothing to undo.
  await turn('Curvy')
  expect(sent.at(-1)!.without).toEqual({ presets: ['Curvy'] })
  expect(button('Undo changes')).toBeUndefined()
})

test('it says what the looks did in the last game', async () => {
  const problems = ['People of new plugins got nothing: A.esp. Save the looks again']
  const at = new Date(2026, 11, 30, 21, 5).getTime()
  played = { at, people: 312, such_as: ['Ysolda', 'Hulda'], problems, notes: [] }
  await made(() => IS)
  // Without any look it is of no interest.
  const part = () =>
    [...document.querySelectorAll('.at-pane .part')].find((part) =>
      part.textContent!.startsWith('In your last game'),
    )
  expect(part()).toBeUndefined()
  await press('Give everyone a look')
  await looked()
  expect(part()!.querySelector('header')!.textContent).toContain('21:05')
  expect(part()!.textContent).toContain('312 people near you had a look, such as Ysolda and Hulda')
  expect(lines('In your last game')).toEqual([[problems[0] + '.']])
  played = null
})

test('a game that ended before the looks were read says nothing', async () => {
  played = { at: 1, people: 0, such_as: [], problems: [], notes: [] }
  await made(() => IS)
  await press('Give everyone a look')
  await looked()
  expect(text('.at-pane')).not.toContain('In your last game')
  played = null
})

test('whoever was near in the last game is on the page People, with the look of then', async () => {
  const [near, gone] = ['Olaf', 'Gone'].map((name) => ({ name, look: 'Lean with Rough' }))
  const met = [gone!, near!, { name: 'Hilde', look: 'Slim' }]
  played = { at: Date.now(), people: 3, such_as: [], met, problems: [], notes: [] }
  await made(() => TWO)
  await press('Give everyone a look')
  await looked()
  await press('Show them')
  const title = 'Near you in your last game'
  expect(lines(title)).toEqual([
    ['Olaf', 'Lean with Rough'],
    ['Hilde', 'Slim'],
  ])
  await find('hil')
  expect(lines(title)).toEqual([['Hilde', 'Slim']])
  played = null
})

test('Tools says when the looks did not work in the last game, until somebody has seen it', async () => {
  const line = () => text('.at-toollist [data-id]:has([aria-label="Edit NPC looks"]) .status')
  const problems = ['Nobody got a look: RaceMenu is not there.']
  const saved = { everybody: true, player: null, rules: [] }
  await made(() => ({ ...IS, saved, needed: false }))
  await looked()
  played = { at: Date.now(), people: 0, such_as: [], problems, notes: [] }
  await press('Close')
  await until(() => line() === 'Did not work')
  await press('Run NPC looks')
  await looked()
  expect(lines('In your last game')).toEqual([problems])
  await press('Close')
  await wait()
  expect(line()).toBe('In the game')
  played = null
})

test('a race can have a look, and what somebody does comes first', async () => {
  const [hilde, olaf] = TWO.plan!.npcs
  const npcs = [
    { ...hilde!, race: 'Orcs' },
    { ...olaf!, race: 'Orcs' },
  ]
  const orcs = { name: 'Orcs', npcs: 2, women: 1, men: 1, is_race: true }
  const elves = { name: 'High Elves', npcs: 3, women: 3, is_race: true }
  const races = { ...TWO, groups: [...TWO.groups, elves, orcs], plan: { ...TWO.plan!, npcs } }
  const sent = await made(() => races)
  const rail = () =>
    [...document.querySelectorAll('.at-bench nav .cats')].map((one) =>
      [...one.querySelectorAll('p, .ln > span:first-of-type')].map((line) => line.textContent),
    )
  await press('Give everyone a look')
  await looked()
  // There are many, so at the left there are only those with a choice of their own.
  expect(rail()).toEqual([['Factions and groups', 'Guards']])
  await go('People')
  expect(lines('Races').map(([name]) => name)).toEqual(['High Elves', 'Orcs'])
  await press('Orcs')
  const note = 'Whoever is in a group with a choice of its own, such as Guards, gets that one.'
  expect(text('.at-pane')).not.toContain(note)
  await choose('Shape of women for Orcs', 'Slim')
  await looked()
  expect(rail()[1]).toEqual(['Races', 'Orcs'])
  await go('Guards')
  await choose('Shape of women for Guards', 'Slim')
  await looked()
  // The first rule that fits counts, and guards without a choice would still get that of the orcs.
  const rules = sent.at(-1)!.rules
  expect(rules.map(({ name, except }) => [name, except])).toEqual([
    ['Guards', undefined],
    ['Orcs', undefined],
  ])
  await go('Orcs')
  expect(text('.at-pane')).toContain(note)
})

test('a saved group that nobody belongs to now says so', async () => {
  const old = {
    name: 'Jarls',
    who: { groups: ['Jarls'] },
    presets: ['Both'],
    skins: [],
    paints: [],
  }
  const rules = [{ ...old, chance: 25 }]
  await made(() => ({ ...IS, saved: { everybody: true, rules, player: null } }))
  await go('Jarls')
  expect(text('.at-pane')).toContain('Nobody in this profile belongs to them')
  await go('Guards')
  expect(text('.at-pane')).not.toContain('Nobody in this profile')
})

test('before a save it says who changes, and what they had', async () => {
  const [hilde, olaf] = TWO.plan!.npcs
  const answer = (shape: string, by: string, needed: boolean) => ({
    ...{ ...TWO, needed },
    plan: { ...TWO.plan!, npcs: [{ ...hilde!, shape, shape_by: by }, olaf!] },
  })
  let saved = false
  await made(({ rules }) =>
    !saved
      ? answer('A', 'by chance, from General', false)
      : answer(rules[0]?.presets[0] ?? 'A', 'by the rule "Guards"', true),
  )
  await press('Give everyone a look')
  await looked()
  expect(status()).toBe('2 people get a look, and it is saved.')
  saved = true
  await go('Guards')
  await choose('Shape of women for Guards', 'Slim')
  await looked()
  expect(status()).toBe('2 people get a look. 1 person changes once you save.')
  await press('1 person changes')
  expect(text('.at-logbar h2')).toBe('What changes')
  expect(lines('Once you save')).toEqual([['Hilde', 'Slim. Until now: A']])
  // Another reason for the same look is no change.
  await go('Guards')
  await choose('Shape of women for Guards', 'Slim')
  await looked()
  expect(status()).toBe('2 people get a look once you save.')
})

test('the page of one person shows their clothes too', async () => {
  const gives = { id: '0x1~A.esp', name: 'Robe' }
  const reason = { gives, place: 'the NPC itself', sure: true }
  const some = { ...reason, sure: false, chance: 50, place: 'Other_DISTR.ini, line 1' }
  const asked: string[] = []
  await made(
    () => TWO,
    true,
    async (id) => {
      asked.push(id)
      return { clothes: { day: [some, reason], night: [], pieces: [] }, look: null }
    },
  )
  await press('Give everyone a look')
  await looked()
  await find('Hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  await until(() => text('.now').includes('Robe'))
  // What is only so in some places does not count.
  expect(lines('What they get now')[0]).toEqual(['', 'Robe', 'Clothes, their own'])
  expect(new Set(asked)).toEqual(new Set(['0xHilde']))
})

test('one person can have another look by chance', async () => {
  const sent = await made(({ again }) => {
    const [hilde, ...others] = TWO.plan!.npcs
    const shape = again?.['0xHilde'] ? 'Slim' : 'Strong'
    const npcs = [{ ...hilde!, shape, is_rolled: true }, ...others]
    return { ...TWO, plan: { ...TWO.plan!, npcs } }
  })
  await press('Give everyone a look')
  await looked()
  await find('Hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  const now = () => text('[aria-label="What they get now"]')
  expect(now()).toContain('StrongShape')
  const again = button('Another look')!
  await press('Another look')
  await looked()
  // It stays there meanwhile, so the keyboard can press it once more.
  expect(button('Another look')).toBe(again)
  expect(sent.at(-1)!.again).toEqual({ '0xHilde': 1 })
  expect(sent.at(-1)!.rules).toEqual([])
  expect(now()).toContain('SlimShape')
  await press('Another look')
  await looked()
  expect(sent.at(-1)!.again).toEqual({ '0xHilde': 2 })
  // Nothing is left to chance for the other one.
  await find('Olaf')
  await press('Olaf')
  await press('Choose a look: Olaf')
  expect(now()).toContain('Shape')
  expect(button('Another look')).toBeUndefined()
})

test('one person can have a look of their own', async () => {
  const sent = await made(({ rules }) => {
    const has = rules.some(({ name }) => name === 'Hilde')
    const [hilde, ...others] = TWO.plan!.npcs
    const own = {
      shape: 'Slim',
      shape_by: 'by the rule "Hilde"',
      paints: ['Oak, by the rule "Hilde"'],
    }
    const npcs = [{ ...hilde!, skin: 'Fair', skin_by: 'by the rule "Guards"', ...own }, ...others]
    return has ? { ...TWO, plan: { ...TWO.plan!, npcs } } : TWO
  })
  await press('Give everyone a look')
  await looked()
  await go('Guards')
  // There are no men among them.
  expect(document.querySelector('[aria-label="Shape of men for Guards"]')).toBeNull()
  await press('Hilde')
  await press('Choose a look: Hilde')
  expect(text('.at-logbar h2')).toBe('Hilde')
  expect(choices('Shape of Hilde')).toEqual([
    'AutomaticWhat their group gets: A or B',
    'SlimWomen. 12% slimmer. From Shapes of the North',
  ])
  expect(choices('Skin of Hilde')).toEqual([
    'AutomaticWhat their group gets',
    'FairWomen. 1,234 MB',
  ])
  // Each tattoo has a picture, and those that are only for men are not here.
  expect(choices('Tattoos of Hilde')).toEqual([
    'AutomaticWhat their group gets',
    'Runes: OakTattoos. Women and men. From Runes',
  ])
  const drawn = () => labelled('Tattoos of Hilde').querySelector('img')?.getAttribute('src')
  await until(drawn)
  expect(drawn()).toBe('picture of oak.dds')
  await choose('Shape of Hilde', 'Slim')
  await choose('Tattoos of Hilde', 'Runes: Oak')
  await looked()
  const rule = {
    ...{ name: 'Hilde', who: { npcs: ['0xHilde', '0xHilde2'] }, presets: ['Slim'], skins: [] },
    ...{ paints: ['Runes: Oak'], chance: 100 },
  }
  expect(sent.at(-1)!.rules).toEqual([rule])
  // It comes before the rule of a group, whichever was first.
  await go('Guards')
  await choose('Skin for Guards', 'Fair')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Hilde', 'Guards'])
  // Whoever has a choice of their own is still there, also if the group stays as it is.
  const theirs = [['Hilde', 'Own choice: Slim with Oak. Also Fair']]
  expect(lines('People')).toEqual(theirs)
  await press('A look for Guards')
  // Until the new answer is there, nobody knows what still comes from the choice.
  expect(lines('People')[0]![1]).toBe('Slim with Fair and Oak, by your choice for Hilde')
  await looked()
  expect(text('.at-pane > p')).toBe(
    'They keep the look that they have in the game. Those below have a choice of their own.',
  )
  expect(lines('People')).toEqual(theirs)
  await press('A look for Guards')
  await go('Hilde')
  expect(chosen('Shape of Hilde')).toEqual(['Slim'])
  await choose('Shape of Hilde', 'Automatic')
  await choose('Tattoos of Hilde', 'Automatic')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name }) => name)).toEqual(['Guards'])
  expect(chosen('Tattoos of Hilde')).toEqual(['Automatic'])

  await find('olaf')
  await press('Olaf')
  await press('Choose a look: Olaf')
  expect(choices('Skin of Olaf')).toEqual([
    'AutomaticWhat their group gets',
    'RoughMen. The one that people have now',
  ])
})

test('the look of one person can go to others too, if it can fit them', async () => {
  const [hilde, olaf] = TWO.plan!.npcs
  const painted = { ...hilde!, paints: ['Runes: Oak, by chance, from General'] }
  const npcs = [painted, { ...person('Gerda'), woman: true }, olaf!]
  const sent = await made(() => ({ ...TWO, plan: { ...TWO.plan!, npcs } }))
  await press('Give everyone a look')
  await looked()
  await find('hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  // There is nothing to share yet.
  expect(text('.at-pane')).not.toContain('The same for others')
  await choose('Shape of Hilde', 'Slim')
  await looked()
  // What is made for women is not for him.
  await type(labelled('Add a person'), 'olaf')
  expect(text('.at-pane')).toContain('Nobody else has this name.')
  await type(labelled('Add a person'), 'ger')
  await press('Add: Gerda')
  await looked()
  const rule = { presets: ['Slim'], skins: [], paints: [], chance: 100 }
  const both = { name: 'Hilde and Gerda', who: { npcs: ['0xHilde', '0xHilde2', '0xGerda'] } }
  expect(sent.at(-1)!.rules).toEqual([{ ...both, ...rule }])
  expect(chosen('Shape of Hilde and Gerda')).toEqual(['Slim'])
  const [shape, , oak] = lines('What they get now')
  expect(shape).toEqual(['', 'A or B', 'Shape, by a rule'])
  expect(oak!.at(-1)).toBe('Tattoo, by chance, from General. For 1 of 2 people')
  await press('Take out: Hilde')
  await looked()
  const one = { name: 'Gerda', who: { npcs: ['0xGerda'] } }
  expect(sent.at(-1)!.rules).toEqual([{ ...one, ...rule }])
})

test('a list of looks that was saved before comes back with one press', async () => {
  const guards = { name: 'Guards', who: { groups: ['Guards'] }, presets: ['Slim'], chance: 25 }
  const saved: LooksRules = { everybody: true, rules: [], player: null }
  const bold: LooksRules = {
    ...{ everybody: true, rules: [{ ...guards, skins: [], paints: [] }], player: 'Slim' },
    ...{ shares: { start: 'bold' }, heights: 4 },
  }
  // One look, which two people share.
  const two = { name: 'Two', who: { npcs: ['0xHilde', '0xHilde2', '0xOlaf'] }, presets: ['Slim'] }
  const own: LooksRules = {
    ...{ ...saved, rules: [{ ...two, skins: [], paints: [], chance: 100 }] },
    shares: { women: { presets: { slim: 20 } } },
  }
  const earlier = [saved, bold, own].map((rules, i) => ({ at: (3 - i) * 1e12, rules }))
  const sent = await made(() => ({ ...TWO, saved, earlier }))
  await looked()
  const all = () => [...document.querySelectorAll('.earlier li')].map((one) => one.textContent)
  // The one that is saved now is no earlier one.
  expect(all()).toHaveLength(2)
  expect(all()[0]).toContain('Bold, 1 group, heights, your character')
  expect(all()[1]).toContain('Your own sliders, 2 people')
  await press(document.querySelector('.earlier button')!.getAttribute('aria-label')!)
  await looked()
  expect(sent.at(-1)).toEqual(bold)
  expect(all()).toHaveLength(1)
  await press('Undo changes')
  await looked()
  expect(sent.at(-1)).toEqual(saved)
})

test('a choice for one person that comes to nothing says so', async () => {
  const [hilde] = TWO.plan!.npcs
  const npcs = [{ ...hilde!, shape: 'A', shape_by: 'by the rule "Guards"' }]
  const choice = { name: 'Hilde', who: { npcs: ['0xHilde', '0xHilde2'] }, presets: ['Gone'] }
  const rules = [{ ...choice, skins: [], paints: [], chance: 100 }]
  const saved = { everybody: false, player: null, rules }
  await made(() => ({ ...TWO, saved, needed: false, plan: { ...TWO.plan!, npcs } }))
  await looked()
  await go('Guards')
  expect(lines('People')).toEqual([['Hilde', 'Own choice does not count. They get A']])
  await press('Hilde')
  await press('Choose a look: Hilde')
  expect(text('.at-pane .part')).toBe(
    'Not all of it countsGone is not in this profile, so they get what their group gets.',
  )
})

test('followers stand together by their names', async () => {
  const names = ['Uthgerd', 'Lydia', 'Hilde']
  const npcs = names.map((name) => ({ ...person(name), woman: true, follows: name !== 'Hilde' }))
  await made(() => ({ ...TWO, plan: { ...TWO.plan!, npcs } }))
  await go('People')
  const followers = () => {
    const part = [...document.querySelectorAll('.at-pane .part')].find(
      (part) => part.querySelector('h3')!.textContent === 'Followers',
    )
    const at = (name: string) => part!.textContent!.indexOf(name)
    return part && names.filter((name) => at(name) >= 0).sort((a, b) => at(a) - at(b))
  }
  expect(followers()).toEqual(['Lydia', 'Uthgerd'])
  await type(labelled('Find people'), 'follow')
  expect(followers()).toEqual(['Lydia', 'Uthgerd'])
  await type(labelled('Find people'), 'hilde')
  expect(followers()).toBeUndefined()
})

test('a person whose mod gave them another number keeps their choice', async () => {
  let people = ['Hilde', 'Guard']
  let end = ''
  const npcs = () =>
    people.map((name, n) => ({
      ...{ ...person(name), id: `0x${name}${end}${end && n}`, woman: true, other_records: [] },
    }))
  const sent = await made(() => ({ ...TWO, plan: { ...TWO.plan!, npcs: npcs() } }))
  for (const name of people) {
    await find(name.toLowerCase())
    await press(name)
    await press(`Choose a look: ${name}`)
    await choose(`Shape of ${name}`, 'Slim')
    await looked()
  }
  const ids = () => sent.at(-1)!.rules.map(({ who }) => who.npcs)
  expect(ids()).toEqual([['0xGuard'], ['0xHilde']])
  // Of two guards, nobody knows which one it was.
  people = ['Hilde', 'Guard', 'Guard']
  end = 'New'
  await press('Your character')
  await choose('Shape of your character', 'Slim')
  await until(() => ids().flat().includes('0xHildeNew0'))
  expect(ids()).toEqual([['0xGuard'], ['0xHildeNew0']])
})

test('one person can get a look without one for everybody', async () => {
  const sent = await made(() => TWO)
  await find('hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  await choose('Shape of Hilde', 'Slim')
  await looked()
  const { everybody, rules } = sent.at(-1)!
  expect([everybody, rules.map(({ name, presets }) => [name, presets])]).toEqual([
    false,
    [['Hilde', ['Slim']]],
  ])
})

test('a look for one person says what comes of it', async () => {
  const one = (name: string, more: object) => ({ ...person(name), shape: null, ...more })
  const none = 'no rule that fits has one'
  const obody = 'by the settings for OBody NG'
  const npcs = [
    one('Inked', { paints: ['Runes: Oak'], shape_by: none, skin_by: none }),
    one('Other', { shape: 'Lean', shape_by: obody, skin_by: none }),
    one('Plain', { shape_by: none, skin_by: none }),
    ...['1', '2'].map((id) => ({
      ...one('Bandit', {
        shape: 'Lean',
        shape_by: `by the rule "${id === '1' ? 'Bandit' : 'Men'}"`,
      }),
      ...{ id, skin_by: none },
      // What the program adds for the many who are one bandit.
      ...(id === '1' && {
        shape_by: 'by the rule "Bandit", and the game chooses for each of them',
      }),
    })),
  ]
  let is = npcs
  const sent = await made(() => ({ ...TWO, plan: { ...TWO.plan!, npcs: is } }))
  await press('Give everyone a look')
  await looked()
  const meet = async (name: string, what: string, look: string) => {
    await find(name)
    await press(name)
    await press('Choose a look: ' + name)
    await choose(`${what} of ${name}`, look)
    await looked()
    return text('.at-pane .part')
  }
  expect(await meet('Inked', 'Tattoos', 'Runes: Oak')).not.toContain('Nothing changes yet')
  expect(await meet('Other', 'Shape', 'Lean')).toBe(
    'Not all of it countsShape: by the settings for OBody NG.',
  )
  expect(await meet('Plain', 'Shape', 'Lean')).toBe(
    'Nothing changes yetWhat you chose does not fit them.',
  )
  // Several people can have one of several shapes.
  expect(await meet('Bandit', 'Shape', 'Lean')).toBe(
    'Not all of it countsShape: it fits 1 of 2 people.',
  )
  expect(text('.at-logbar:has(h2)')).toBe('Bandit2 peopleChoose clothes')
  await choose('Shape of Bandit', 'Slim')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['Lean', 'Slim'])

  // Another mod brings one more. The first press gives what the others have to all of them.
  is = [...npcs, { ...npcs.at(-1)!, id: '3' }]
  await meet('Plain', 'Shape', 'Automatic')
  await find('bandit')
  await press('Bandit')
  await press('Choose a look: Bandit')
  expect(text('.at-pane .part')).toContain('Only for 2 of 3 people')
  await choose('Shape of Bandit', 'Slim')
  await looked()
  const rule = () => sent.at(-1)!.rules.find(({ name }) => name === 'Bandit')!
  expect([rule().who.npcs, rule().presets]).toEqual([
    ['1', '2', '3'],
    ['Lean', 'Slim'],
  ])
  await choose('Shape of Bandit', 'Slim')
  expect(chosen('Shape of Bandit')).toEqual(['Lean'])

  // Whoever is gone has nothing to choose from.
  is = npcs.slice(0, 3)
  await choose('Shape of Bandit', 'Slim')
  await looked()
  expect(text('.at-pane')).toContain('Nobody with this name can get a look in this profile.')
  await choose('Shape of Bandit', 'Automatic')
  await looked()
  expect(text('.at-pane')).toBe('Nobody with this name can get a look in this profile.')
})

test('nobody is in two rules for people, and no two rules have one name', () => {
  type Rule = Pick<LooksRule, 'name' | 'who'>
  const rule = (name: string, ...npcs: string[]): Rule => ({ name, who: { npcs } })
  const guards: Rule = { name: 'Guards', who: { groups: ['Guards'] } }
  const some = [rule('Bandit', '1', '2'), rule('Bandit (2)', '3', '4'), guards]
  // Whoever chooses for more people than before chooses for all of them.
  const all = together(some, { name: 'Bandit', ids: ['5', '3', '1'] })
  expect(all).toEqual({ name: 'Bandit', ids: ['1', '2', '5', '3'] })
  const now = put(some, rule(all.name, ...all.ids), true, ['Guards'])
  expect(now).toEqual([rule('Bandit', ...all.ids), rule('Bandit (2)', '4'), guards])
  expect(put(now, rule('Bandit', ...all.ids), false, [])).toEqual([rule('Bandit (2)', '4'), guards])
  // Somebody can be called like a group, or have a space after the name.
  expect(put([guards], rule('Guards ', '1'), true, ['Guards'])[0]).toEqual(rule('Guards (2)', '1'))
})

test('a group can stay as it is', async () => {
  const sent = await made(() => TWO)
  await press('Give everyone a look')
  await go('Guards')
  await choose('Skin for Guards', 'Fair')
  await press('A look for Guards')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([
    {
      ...{ name: 'Guards', who: { groups: ['Guards'] }, presets: [], skins: [], paints: [] },
      ...{ chance: 25, stay: true },
    },
  ])
  expect(text('.at-pane')).toBe('They keep the look that they have in the game.')
  await go('People')
  expect(lines('Factions and groups')[0]!.slice(0, 2)).toEqual(['Guards', 'They stay as they are'])
  // Turned on again, it is as it was, also after the window was closed.
  await press('Close')
  await press('Run NPC looks')
  await looked()
  await go('Guards')
  await press('A look for Guards')
  expect(chosen('Skin for Guards')).toEqual(['Fair'])
  await choose('Skin for Guards', 'Automatic')
  await press('A look for Guards')
  await press('A look for Guards')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
})

test('two shapes with one name say that they count together', async () => {
  const both = (['female', 'male'] as const).map((sex) => ({ name: 'Twin', sex, fits: true }))
  const sent = await made(() => ({ ...IS, presets: [...IS.presets, ...both] }))
  await go('Guards')
  const [women, men] = ['Shape of women for Guards', 'Shape of men for Guards'] as const
  const about = (label: string) => choices(label).find((text) => text!.startsWith('Twin'))
  expect(about(women)).toBe('TwinWomen. Counts for the men too')
  expect(about(men)).toBe('TwinMen. Counts for the women too')
  // Only that for women fits, so it is for them alone.
  expect(choices(women)).toContain('BothWomen')
  expect(choices(men).join()).not.toContain('Both')
  await choose(women, 'Twin')
  expect([chosen(women), chosen(men)]).toEqual([['Twin'], ['Twin']])
  await choose(men, 'Twin')
  expect(sent.at(-1)!.rules).toEqual([])
  await go('General')
  await see('shapes')
  expect(choices('Shapes')).toContain('TwinWomen and men. One press counts for both')
})

/** A list that was saved before, and the shapes that are there now. */
const from = (presets: string[], known: Rough['presets']): Rough => {
  const rule = { name: 'Guards', who: { groups: ['Guards'] }, presets, skins: [], paints: [] }
  const saved = { everybody: false, player: null, rules: [{ ...rule, chance: 25 }] }
  return { ...IS, presets: known, saved, needed: false }
}
const shape = (name: string, sex: 'female' | 'male') => ({ name, sex, fits: true })

test('any shape for the men does not stay behind where there is none', async () => {
  const women = [shape('Slim', 'female'), shape('Tall', 'female')]
  const label = 'Shape of women for Guards'
  // From before there was a word for one of them.
  const sent = await made(() => from(['*'], women))
  await looked()
  await go('Guards')
  expect(chosen(label)).toEqual(['Any shape'])
  await choose(label, 'Slim')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['Slim'])
  await choose(label, 'Automatic')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
})

test('any shape for the men can be left out if their mod is gone', async () => {
  const sent = await made(() => from(['*men'], [shape('Slim', 'female')]))
  await looked()
  await go('Guards')
  expect(text('.at-pane')).toContain('Any shape for men is not in this profile.')
  await press('Leave out')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
})

test('a look for everyone does not take any shape from a group', async () => {
  const known = [shape('Slim', 'female'), shape('Broad', 'male'), shape('Thin', 'male')]
  const sent = await made(() => from(['*men', 'Thin'], known))
  await press('A look for everyone')
  await go('Guards')
  await choose('Shape of women for Guards', 'Slim')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['*men', 'Thin', 'Slim'])
  // Alone it is what everybody gets.
  await choose('Shape of men for Guards', 'Thin')
  await choose('Shape of women for Guards', 'Slim')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
})

test('numbers in names are in the order of numbers', async () => {
  const npcs = ['Maid 10', 'Maid 2', 'Cook'].map((name) => ({ ...person(name), follows: true }))
  const presets = ['Fern 10', 'Fern 9'].map((name) => ({ ...shape(name, 'female'), size: 3 }))
  await made(() => ({ ...TWO, presets, plan: { ...TWO.plan!, npcs } }))
  await press('Give everyone a look')
  await looked()
  await go('People')
  const names = lines().map(([name]) => name)
  const sorted = ['Cook', 'Maid 2', 'Maid 10']
  // The followers, and all of them.
  expect(names).toEqual([...sorted, ...sorted])
  await go('Guards')
  const tiles = [...document.querySelectorAll('[aria-label^="Shape of"] .t-strong')]
  expect(tiles.map((one) => one.textContent).filter((name) => /Fern/.test(name!))).toEqual([
    'Fern 9',
    'Fern 10',
  ])
})

test('who can get one of many looks has no wall of names', async () => {
  const many = (name: string, more: number) => `one of ${name} 1, ${name} 2 and ${more} more`
  const paint = (name: string) => `${many(name, 1127)}, by chance, from General, for 15 of 100`
  const guard = {
    ...{ ...person('Guard'), shape: many('Fern', 100), skin: many('Skin', 29) },
    paints: [paint('Iris'), paint('Kelp')],
  }
  const all = { ...guard, id: '0xAll', name: 'All', shape: 'Slim', paints: [many('Iris', 7)] }
  const few = (names: string) => [`one of ${names}, by chance, from General, for 15 of 100`]
  const some = (name: string, names: string) => ({
    ...all,
    id: '0x' + name,
    name,
    paints: few(names),
  })
  const npcs = [guard, all, some('Three', 'Oak, Leaf, Vine'), some('Two', 'Oak, Leaf')]
  await made(() => ({ ...TWO, plan: { ...TWO.plan!, npcs } }))
  await press('Give everyone a look')
  await looked()
  await go('People')
  expect(lines()).toEqual([
    ['All', 'Slim with one of 31 skins, each with a tattoo'],
    ['Guard', 'One of 102 shapes with one of 31 skins, some with a tattoo'],
    ['Three', 'Slim with one of 31 skins, some with a tattoo'],
    ['Two', 'Slim with one of 31 skins and one of Oak, Leaf, with a chance of 15%'],
  ])
  await press('Guard')
  await press('Choose a look: Guard')
  const now = [...document.querySelectorAll('.now .name')].map((one) => one.textContent)
  const tattoos = Array(2).fill('One of 1,129 tattoos')
  expect(now.slice(1)).toEqual(['One of 102 shapes', 'One of 31 skins', ...tattoos])
})

test('shapes stand from slim to full, since their names say nothing', async () => {
  const sized = (name: string, sex: 'female' | 'male', size?: number) => ({
    ...{ name, sex, size, fits: true },
  })
  const presets = [
    ...[sized('Fern 1', 'female', 20), sized('Fern 2', 'male', 9), sized('Fern 3', 'female')],
    ...[sized('Fern 4', 'female', -10), sized('Fern 5', 'male', -3), sized('Fern 6', 'female', 2)],
  ]
  await made(() => ({ ...IS, presets }))
  await go('Guards')
  const names = (label: string) =>
    tiles(label).map((tile) => tile.querySelector('.name')!.textContent)
  const women = ['Fern 4', 'Fern 6', 'Fern 1', 'Fern 3']
  expect(names('Shape of women for Guards').slice(-4)).toEqual(women)
  expect(names('Shape of men for Guards').slice(-2)).toEqual(['Fern 5', 'Fern 2'])
  await see('shapes')
  const all = [...document.querySelectorAll('.shelved .name')].map((one) => one.textContent)
  expect(all).toEqual(['Fern 4', 'Fern 6', 'Fern 1', 'Fern 3', 'Fern 5', 'Fern 2'])
})

test('any shape for the women leaves the men theirs', async () => {
  const presets = (['female', 'male'] as const).flatMap((sex) =>
    ['Slim', 'Strong', 'Odd'].map((name) => ({
      name: `${name} ${sex}`,
      sex,
      fits: name !== 'Odd',
    })),
  )
  const sent = await made(() => ({ ...IS, presets }))
  const [women, men] = ['Shape of women for Guards', 'Shape of men for Guards'] as const
  const has = () => [chosen(women), chosen(men), sent.at(-1)!.rules[0]?.presets]
  await go('Guards')
  await choose(men, 'Slim male')
  await choose(women, 'Any shape')
  await looked()
  expect(has()).toEqual([['Any shape'], ['Slim male'], ['Slim male', '*women']])
  await choose(men, 'Any shape')
  await looked()
  expect(has()).toEqual([['Any shape'], ['Any shape'], ['*women', '*men']])
  await go('People')
  expect(lines('Factions and groups')).toEqual([['Guards', 'Any shape', '0 of 150 people']])
  await go('Guards')
  await choose(women, 'Odd female')
  await looked()
  expect(has()).toEqual([['Odd female'], ['Any shape'], ['*men', 'Odd female']])
  await go('People')
  expect(lines('Factions and groups')).toEqual([
    ['Guards', 'Any shape for men and Odd female', '0 of 150 people'],
  ])
  await go('Guards')
  await choose(men, 'Automatic')
  await choose(women, 'Automatic')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([])
})

test('what is chosen can be gone, and what is missing has to come first', async () => {
  const needs = ['RaceMenu, which Atrium looks needs']
  await made(() => ({ ...IS, plan: { ...IS.plan!, needs } }))
  await go('Guards')
  await choose('Shape of men for Guards', 'Lean')
  await looked()
  expect(status()).toContain('RaceMenu is missing.')
  expect(button('Save and deploy')).toBeUndefined()
  expect(button('Install RaceMenu')).toBeDefined()
  const library = 'Address Library for this version of Skyrim, which Atrium looks needs'
  await made(() => ({ ...IS, plan: { ...IS.plan!, needs: [library] } }), false)
  expect(status()).toContain('Address Library for this version of Skyrim is missing.')
  expect(button('Install Address Library')).toBeDefined()
  await made(() => ({ ...IS, presets: [] }), false)
  expect(off('A look for everyone')).toBe(true)
  await go('Guards')
  expect(text('.at-pane')).toContain('Lean is not in this profile.')
  expect(off('Save and deploy')).toBe(false)
  await press('Leave out')
  expect(document.querySelector('nav .ln.own')).toBeNull()
})

test('a failure is in the window, and can be tried again', async () => {
  await made(() => 'Data is damaged.')
  expect(status()).toBe('Data is damaged.')
  expect(button('Try again')).toBeDefined()
  await press('Close')
  expect(dialog()).toBeNull()
})

test('a list that the program refuses can be cleared', async () => {
  const said = 'Atrium cannot read your choices. Clear the list.'
  await made(({ rules }) => (rules.length ? said : IS))
  await go('Guards')
  await choose('Shape of men for Guards', 'Lean')
  await until(() => status() === said)
  await press('Clear the list')
  await until(() => button('Give everyone a look'))
  expect(button('Clear the list')).toBeUndefined()
})

test('nobody clears the list because of a damaged plugin', async () => {
  const said = 'A.esp is damaged. Nobody knows which people in it are children.'
  await made(({ rules }) => (rules.length ? said : IS))
  await go('Guards')
  await choose('Shape of men for Guards', 'Lean')
  await until(() => status() === said)
  expect(button('Try again')).toBeDefined()
  expect(button('Clear the list')).toBeUndefined()
})

test('Deploy in the window opens it again with an answer', async () => {
  const asked: string[] = []
  const ask = (async (type: string, body: unknown) => {
    asked.push(type)
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await dispatch({ type: 'load' })
  const rows = [mod(1, 'Fair', 'Fair.esp')]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  bridge({ deployment: { type: 'choose' } })
  await show({ desk: { ...desk, ask } })
  // Longer than the window waits before it asks.
  await wait(400)
  expect(status()).toBe('Deploy Default to choose the looks of its people here.')
  expect(asked).not.toContain('looks')
  await press('Deploy')
  await until(() => button('Give everyone a look'))
  expect(status()).toBe('Your mods have 1 shape and 1 skin that fit.')
})

test('a pinned one opens its own window from every page', async () => {
  await open()
  await press('Close')
  await press('Pin NPC looks')
  await visit('mods')
  await press('Run NPC looks')
  expect(dialog()).not.toBeNull()
  await press('Close')
  await visit('tools')
  await press('Run NPC clothing')
  expect(document.querySelectorAll('.at-bench')).toHaveLength(1)
  expect(text('.at-bench h2')).toBe('NPC clothing')
})

test('whoever has no shapes or skins yet can install a body, or look for some', async () => {
  await made(() => ({ ...IS, presets: [], skins: [], paints: [] }))
  expect(status()).toBe('Your mods have no shape or skin that fits yet.')
  const offered = () => ['CBBE 3BA', 'HIMBO'].filter((name) => button(`Install ${name}`))
  for (const page of ['General', 'Guards', 'Your character']) {
    await go(page)
    expect([page, ...offered()]).toEqual([page, 'CBBE 3BA', 'HIMBO'])
  }
  // They do not go away with the first thing that works without them.
  await go('General')
  await press('Different heights')
  await looked()
  expect(offered()).toEqual(['CBBE 3BA', 'HIMBO'])
  await press('Different heights')
  await until(() => !!button('Browse mods'))
  // There is nothing that they could get.
  expect(button('Shapes for old people')).toBeUndefined()
  await press('Browse mods')
  expect(dialog()).toBeNull()
})

test('whoever only has shapes for women is offered some for men', async () => {
  await made(() => ({ ...IS, presets: [shape('Slim', 'female')] }))
  const offered = () => ['CBBE 3BA', 'HIMBO'].filter((name) => button(`Install ${name}`))
  await press('Give everyone a look')
  await looked()
  expect(offered()).toEqual(['HIMBO'])
  // There is something to choose here.
  await go('Guards')
  expect(offered()).toEqual([])
})

test('people can have a height of their own, also without anything else', async () => {
  const sent = await made(() => ({ ...IS, needed: true, plan: { ...IS.plan!, npcs: [] } }))
  await press('Different heights')
  await looked()
  expect(sent.at(-1)).toEqual({ everybody: false, rules: [], player: null, heights: 4 })
  expect(status()).toBe('Everybody gets a height of their own once you save.')
  const vary = async (text: string) => {
    await slide('Height variation in percent', text)
    await looked()
    return [share('Height variation in percent'), sent.at(-1)!.heights]
  }
  expect(await vary('7')).toEqual(['7', 7])
  // The program takes no more than 10, and nothing is no number.
  expect(await vary('25')).toEqual(['10', 10])
  expect(await vary('')).toEqual(['10', 10])
  expect(await vary('0.4')).toEqual(['1', 1])
  await go('Your character')
  await choose('Shape of your character', 'Both')
  await looked()
  expect(status()).toBe(
    'Your character gets a shape, and everybody a height of their own once you save.',
  )
  await choose('Shape of your character', 'No change')
  await go('General')
  await press('Different heights')
  await looked()
  expect(text('.at-bench footer')).not.toContain('Undo changes')
})

test('a list from before the number of the heights has 4 percent', async () => {
  const saved = { everybody: false, rules: [], player: null, heights: true }
  await made(() => ({ ...IS, saved, plan: { ...IS.plan!, npcs: [] } }))
  expect(share('Height variation in percent')).toBe('4')
  await press('Different heights')
  expect(document.querySelector('.percent')).toBeNull()
})

test('the clothes of the same person are one press away', async () => {
  await made(() => TWO)
  await press('Give everyone a look')
  await looked()
  await find('hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  await choose('Shape of Hilde', 'Slim')
  await press('Choose clothes')
  await until(() => document.querySelector('.at-bench h2')?.textContent === 'NPC clothing')
  await until(() => document.querySelector('.at-logbar h2')?.textContent === 'Hilde')
  await press('Choose a look')
  await until(() => document.querySelector('.at-bench h2')?.textContent === 'NPC looks')
  // What was chosen is still there, and so is the page.
  expect(text('.at-logbar h2')).toBe('Hilde')
  expect(chosen('Shape of Hilde')).toEqual(['Slim'])
})

test('a problem that another tool can repair opens that tool', async () => {
  const setting = { kind: 'settings', at: 'iNumOverlays:Overlays/Hands' } as const
  const problems = [
    { title: 'No paints on hands', lines: ['iNumOverlays is 0'], open: setting },
    { title: 'Cannot follow', lines: ['Coat: 3'], open: { kind: 'outfits' } as const },
    { title: 'Does not fit', lines: ['One'] },
    { title: 'XP32 Maximum Skeleton is missing', lines: ['The body needs it'] },
  ]
  await made(() => ({ ...IS, plan: { ...IS.plan!, problems } }))
  mkdirSync(data('SKSE/Plugins'), { recursive: true })
  writeFileSync(data('SKSE/Plugins/skee64.ini'), '[Overlays/Hands]\niNumOverlays=0\n')
  await press('Give everyone a look')
  await looked()
  const buttons = document.querySelectorAll('.problems button')
  expect(buttons).toHaveLength(3)
  expect(buttons[2]!.closest('li')!.textContent).toBe(
    'XP32 Maximum Skeleton is missingThe body needs itInstall',
  )
  await press('Open Mod settings: No paints on hands')
  expect(text('.at-bench h2')).toBe('Mod settings')
  const search = () => labelled<HTMLInputElement>('Search all settings')
  await until(() => document.querySelector('[aria-label="Search all settings"]'))
  expect(search().value).toBe(setting.at)
})

test('a press on a name says who decides how somebody looks', async () => {
  await open()
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  await press('Run NPC looks')
  await until(() => status().endsWith('it is saved.'))
  await find('of the')
  await press('First of the Guards')
  const card = () => {
    const parts = document.querySelectorAll('[aria-label="About First of the Guards"] > *')
    return [...parts].map((one) => (one.matches('.known') ? '' : one.textContent)).join('')
  }
  await until(() => card().startsWith('Clothes'))
  expect(card()).toBe(
    'ClothesRags, their ownShapeSlim, by a ruleSkinFair, Rough, by a rule' +
      'Choose a lookNever change',
  )
  // One card is open at a time, and what is not saved is not in it.
  await press('Second of the Guards')
  expect(document.querySelectorAll('.card')).toHaveLength(1)
  await press('Never change: Second of the Guards')
  await until(() => text('.card').endsWith('after you save.'))
  expect(text('.card')).toContain('Slim, by a rule')
})

test('everyone off and on again brings back what each group had', async () => {
  const groups = ['Guards', 'Farmers'].map((name) => ({ name, npcs: 2 }))
  const sent = await made(() => ({ ...IS, groups }))
  const own = () => sent.at(-1)!.rules.map(({ name, presets }) => [name, ...presets])
  const everyone = async () => {
    await go('General')
    await press('A look for everyone')
    await looked()
  }
  // Only the button is there as long as nobody gets anything.
  await press('Give everyone a look')
  await go('Guards')
  await choose('Shape of women for Guards', 'Both')
  await looked()
  await everyone()
  expect(own()).toEqual([])
  await press('Give everyone a look')
  await looked()
  expect(own()).toEqual([['Guards', 'Both']])

  // Each group can come back alone, and then the others still can.
  await go('Farmers')
  await choose('Shape of women for Farmers', 'Both')
  await looked()
  await everyone()
  await go('Farmers')
  await press('A look for Farmers')
  await looked()
  expect(own()).toEqual([['Farmers', 'Both']])
  await everyone()
  expect(own()).toEqual([
    ['Guards', 'Both'],
    ['Farmers', 'Both'],
  ])

  // Single people keep their own choice, as long as the user does not turn it off too.
  await find('guard 7')
  await press('Guard 7')
  await press('Choose a look: Guard 7')
  await choose('Shape of Guard 7', 'Both')
  await looked()
  await everyone()
  expect(own()).toEqual([['Guard 7', 'Both']])
  expect(text('.at-pane')).toContain('Guard 7 keeps what you chose')
  await press('Turn off too')
  await looked()
  expect(own()).toEqual([])
  await press('Give everyone a look')
  await looked()
  expect(own().map(([name]) => name)).toEqual(['Guard 7', 'Guards', 'Farmers'])
})

test('what is turned off says so where it can still be chosen, and if the game has no tattoos', async () => {
  const paints = [{ name: 'Oak', places: ['hands'] }]
  const plan = { ...IS.plan!, notes: ['Not in this game'] }
  await made(() => ({ ...IS, paints, plan, no_paints: 'Not in this game' }))
  await press('Give everyone a look')
  await looked()
  expect(text('.at-pane').match(/Not in this game/g)).toHaveLength(1)
  await see('tattoos and paint for women and men')
  await choose('Tattoos and paint', 'Oak')
  await looked()
  await press('Back')
  expect(text('.at-logbar h2')).toBe('Your mods')
  await go('Guards')
  expect(text('.at-pane')).toContain('Not in this game. Your choice is kept for later.')
  expect(choices('Tattoos for Guards').at(-1)).toBe(
    'OakTattoos. Turned off for everyone. Women and men',
  )
})

test('a tattoo for one person says why the game gives none', async () => {
  const paints = [{ name: 'Oak', places: ['hands'] }]
  const none = 'no rule that fits has one'
  const plain = { ...person('Plain'), shape: null, skin: null, shape_by: none, skin_by: none }
  const plan = { ...IS.plan!, npcs: [plain] }
  await made(() => ({ ...IS, paints, plan, no_paints: 'Not in this game' }))
  await find('Plain')
  await press('Plain')
  await press('Choose a look: Plain')
  await choose('Tattoos of Plain', 'Oak')
  await looked()
  expect(text('.at-pane .part')).toBe('Nothing changes yetNot in this game.')
})

test('about a child the card only says that there is nothing', async () => {
  const child = { ...person('Child'), other_records: [] }
  const refuses = 'Nobody who is surely an adult has the name 0xChild.'
  await made(() => ({ ...IS, plan: { ...IS.plan!, npcs: [child] } }))
  await press('Give everyone a look')
  await looked()
  await find('child')
  await press('Child')
  await until(() => !text('.card').startsWith('Looking'))
  expect(text('.card')).toBe(refuses)
})

test('a late answer does not take the place of the open card', async () => {
  const ends = new Map<string, () => void>()
  const about = (id: string) =>
    new Promise<Card>((end) => {
      const look = { shape: id, shape_by: 'x', skin: null, skin_by: 'y', paints: ['Oak, z'] }
      ends.set(id, () => end({ clothes: null, look }))
    })
  await made(() => IS, true, about)
  await press('Give everyone a look')
  await looked()
  await find('guard')
  await press('Guard 1')
  await press('Guard 2')
  await act(async () => ends.get('0xGuard 1')!())
  expect(text('.card')).toContain('Looking at who decides it')
  await act(async () => ends.get('0xGuard 2')!())
  expect(text('.card')).toContain('Shape0xGuard 2, xSkinAs in the game, yTattooOak, z')
})

test('people with the same name are one line', async () => {
  const bandit = (id: string, shape: string) => ({ ...person('Bandit'), id, shape })
  const npcs = [bandit('1', 'Slim'), bandit('2', 'Lean'), bandit('3', 'Slim'), person('Lydia')]
  await made(() => ({ ...IS, plan: { ...IS.plan!, npcs } }))
  await press('Give everyone a look')
  await looked()
  await find('i')
  expect(lines()).toEqual([
    ['Lydia', 'A or B'],
    ['Bandit', 'Slim and Lean', '3 people'],
  ])
  await press('Bandit')
  // The most common one comes first.
  expect(text('.card')).toBe('Choose a lookNever changeSlim2 peopleLean1 person')
  // It counts for all of them, whatever was searched for, and in NPC clothing too.
  await find('lean')
  expect(lines()).toHaveLength(1)
  const before = clothing
  await press('Never change: Bandit')
  expect(never).toEqual(['1', '2', '3'])
  await until(() => clothing > before)
})

test('somebody with several records is one person', async () => {
  const ulfric = (id: string, ...other_records: string[]) => ({
    ...person('Ulfric'),
    ...{ id, other_records },
  })
  const npcs = [ulfric('1', '2'), ulfric('2', '1')]
  const card = { clothes: null, look: null }
  await made(
    () => ({ ...IS, plan: { ...IS.plan!, npcs } }),
    true,
    () => Promise.resolve(card),
  )
  await press('Give everyone a look')
  await looked()
  await find('ulfric')
  expect(lines()).toEqual([['Ulfric', 'A or B']])
  await press('Ulfric')
  await press('Never change: Ulfric')
  expect(new Set(never)).toEqual(new Set(['1', '2']))
})

test('its window looks again after a change of the profile, deployed or not', async () => {
  await open()
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  await find('of the')
  const first = () => lines()[0]?.[1]
  expect(first()).toBe('Slim with Fair, Rough')
  await press('Close')
  await visit('mods')
  const row = [...document.querySelectorAll('.at-mod')].find((row) =>
    row.textContent!.includes('Rough'),
  )!
  await act(async () => row.querySelector<HTMLElement>('[role=switch]')!.click())
  await wait(400)
  await visit('tools')
  await press('Run NPC looks')
  await find('of the')
  await until(() => first() === 'Slim + Fair')
  expect(status()).toBe('4 people get a look once you save.')
})

const TYPED: Rough = {
  ...TWO,
  presets: [
    { name: 'Lean', sex: 'male', fits: true, kind: 'slim' },
    ...['A', 'B'].map((name) => ({
      ...{ name, sex: 'female' as const, fits: true, kind: 'athletic/toned' },
      ...{ mod: 'Strong', file: 'strong.xml' },
    })),
    { name: 'C', sex: 'female', fits: true, kind: 'athletic/muscular', tags: ['large'] },
    { name: 'D', sex: 'female', fits: true, kind: 'curvy', made_for: 'Orcs' },
    { name: 'E', sex: 'female', fits: true, kind: 'curvy', tags: ['small'] },
  ],
  paints: [
    { name: 'Pack: Wyrm', label: 'Wyrm', places: ['body'], kind: 'tattoos/back/dragons' },
    { name: 'Pack: Band', label: 'Band', places: ['body'], kind: 'tattoos/arms' },
    { name: 'Pack: Line', label: 'Line', places: ['face'], kind: 'makeup', sexes: ['female'] },
  ],
}

test('General says how many get each type, and a slider changes it', async () => {
  const sent = await made(() => TYPED)
  expect(document.querySelector('.sliders')).toBeNull()
  await press('Give everyone a look')
  await looked()
  const shares = () => sent.at(-1)!.shares
  expect(shares()!.men).toEqual({ paints: { tattoos: 15, 'war-paint': 10, scars: 10 } })
  // The start is Natural, and without average shapes most are athletic. That for Orcs is not for everyone.
  expect([shares()!.start, shares()!.women!.presets]).toEqual(['natural', undefined])
  expect([share('Women: Athletic'), share('Women: Curvy')]).toEqual(['67', '33'])
  expect(share('Men: Slim')).toBe('100')
  expect(chosen('How people look')).toEqual(['Natural'])
  await choose('How people look', 'Bold')
  await looked()
  expect([shares()!.start, share('Women: Athletic')]).toEqual(['bold', '46'])
  expect(chosen('How people look')).toEqual(['Bold'])
  // Without a number, each shape counts as much.
  await choose('How people look', 'Mixed')
  await looked()
  expect([shares()!.start, shares()!.women!.presets]).toEqual([undefined, undefined])
  expect(chosen('How people look')).toEqual(['Mixed'])
  expect([share('Women: Athletic'), share('Women: Curvy')]).toEqual(['75', '25'])
  expect(share('Women: Tattoos')).toBe('15')
  expect(share('Women: Makeup')).toBe('30')
  await choose('How people look', 'Bold')
  await looked()
  await slide('Women: Curvy', 40)
  await looked()
  // Now it is the user's own list, with the numbers that Bold has for all others.
  const own = [undefined, { athletic: 46, curvy: 40 }]
  expect([shares()!.start, shares()!.women!.presets]).toEqual(own)
  await choose('How people look', 'Mixed')
  await looked()
  await slide('Women: Curvy', 60)
  await looked()
  expect(shares()!.women!.presets).toEqual({ curvy: 60 })
  expect(share('Women: Athletic')).toBe('40')
  expect(chosen('How people look')).toEqual([])
  // More than the rest is not possible.
  await slide('Women: Athletic', 30)
  await slide('Women: Athletic', 90)
  await looked()
  expect(shares()!.women!.presets).toEqual({ curvy: 60, athletic: 40 })
  // Whoever wants more dragons gets more tattoos.
  await press('Tattoos')
  await press('Back')
  await slide('Men: Tattoos · Back · Dragons', 40)
  await looked()
  expect(shares()!.men!.paints).toMatchObject({
    ...{ tattoos: 40, 'tattoos/back': 40, 'tattoos/back/dragons': 40 },
  })
  await slide('Men: Tattoos', 20)
  await looked()
  expect(shares()!.men!.paints).toMatchObject({ tattoos: 20, 'tattoos/back/dragons': 20 })
  await slide('Men: Tattoos', 0)
  await looked()
  expect(shares()!.men!.paints).toEqual({ 'war-paint': 10, scars: 10 })
  await choose('How people look', 'Mixed')
  await press('Nobody: Tattoos and paint')
  await looked()
  expect(shares()).toBeUndefined()
  // Off and on again, nobody has a tattoo again who had none.
  await press('A look for everyone')
  await looked()
  await press('Give everyone a look')
  await looked()
  expect(sent.at(-1)).toEqual({ everybody: true, player: null, rules: [], shares: {} })
  expect(chosen('How people look')).toEqual(['Mixed'])
  await press('Looks fit the work')
  await looked()
  expect(sent.at(-1)!.work).toBe(false)
  await press('Looks fit the work')
  await looked()
  expect(sent.at(-1)!.work).toBeUndefined()
})

test('all cooks can get a look, and the user can say who is one', async () => {
  await open()
  await go('People')
  const who = () => labelled<HTMLSelectElement>('Which people')
  expect([...who().options].map((one) => one.text)).toEqual([
    ...['Everybody', 'Cooks (1)', 'Guards (1)', 'Nords (2)'],
  ])
  await select('Which people', 'cook')
  expect(lines().map(([name]) => name)).toEqual(['First of the Farmers', 'Second of the Farmers'])
  await press('Choose a look for all of them')
  expect(text('.at-logbar h2')).toBe('Cooks')
  // They are no group of General, so nothing can turn them off there.
  expect(document.querySelector('.at-logbar [role=switch]')).toBeNull()
  await choose('Shape of women for Cooks', 'Slim')
  await looked()
  expect(status()).toBe('2 people get a look once you save.')
  await press('Save and deploy')
  await until(() => status().endsWith('it is saved.'))
  const list = JSON.parse(readFileSync(data('Atrium looks.json'), 'utf8')) as { rules: LooksRule[] }
  expect(list.rules[0]).toMatchObject({ name: 'Cooks', who: { tags: ['cook'] }, presets: ['Slim'] })
  await go('People')
  await select('Which people', '')
  await press('First of the Guards')
  const first = () =>
    [...document.querySelectorAll('.at-pane .people > li')]
      .find((li) => li.textContent!.startsWith('First of the Guards'))!
      .querySelector('.tags')!.textContent
  expect(first()).toBe('Guard · Nord')
  await until(() => document.querySelector('.card .known'))
  expect(text('.card .known')).toContain('Wears "Rags"')
  await select('Work of First of the Guards', 'smith')
  await until(() => first() === 'Smith · Nord')
})

test('a rule can be for several tags, with one of each kind', async () => {
  const none = { role: [], being: [], standing: [], fights: [], age: [] }
  KINDS.tags = {
    ...none,
    work: [
      ['cook', 'Cooks'],
      ['smith', 'Smiths'],
    ],
    origin: [['nord', 'Nords']],
  }
  const npcs = [
    { ...person('Hilde'), woman: true, tags: ['cook', 'nord'] },
    { ...person('Gerda'), woman: true, tags: ['smith', 'nord'] },
    { ...person('Anna'), woman: true, tags: ['cook'] },
    { ...person('Olaf'), woman: false, tags: ['nord'] },
  ]
  const who = { tags: ['cook', 'smith', 'nord'] }
  const own = { name: 'Nords who work', who, presets: ['A'], skins: [], paints: [], chance: 100 }
  const saved = { everybody: false, player: null, rules: [own] }
  const sent = await made(() => ({ ...TYPED, saved, plan: { ...TYPED.plan!, npcs } }))
  await looked()
  await go('Nords who work')
  expect(lines('Who they are').map(([name]) => name)).toEqual(['Gerda', 'Hilde'])
  await choose('Shape of women for Nords who work', 'B')
  await looked()
  expect(sent.at(-1)!.rules).toEqual([{ ...own, presets: ['A', 'B'] }])
  // The list of people can make one too, and fewer people come first.
  await go('People')
  await type(labelled<HTMLSelectElement>('Which people'), 'cook')
  await type(labelled<HTMLSelectElement>('Which people'), 'nord')
  await press('Choose a look for all of them')
  expect(text('.at-logbar h2')).toBe('Nord cooks')
  expect(lines('Who they are').map(([name]) => name)).toEqual(['Hilde'])
  await choose('Shape of women for Nord cooks', 'B')
  await looked()
  expect(sent.at(-1)!.rules.map(({ name, who }) => [name, who])).toEqual([
    ['Nord cooks', { tags: ['cook', 'nord'] }],
    ['Nords who work', who],
  ])
  delete KINDS.tags
})

test('a list from before there were sliders gives nobody a tattoo', async () => {
  const saved = { everybody: true, player: null, rules: [] }
  const sent = await made(() => ({ ...TYPED, saved, needed: false }))
  await looked()
  expect(share('Women: Tattoos')).toBe('0')
  expect(share('Women: Athletic')).toBe('75')
  expect(sent.at(-1)).toEqual(saved)
  expect(button('Undo changes')).toBeUndefined()
})

test('old people get a shape only if somebody wants that', async () => {
  const sent = await made(() => TYPED)
  await press('Give everyone a look')
  await looked()
  expect(button('Shapes for old people')!.textContent).toBe('Off')
  expect(sent.at(-1)!.old).toBeUndefined()
  await press('Shapes for old people')
  await looked()
  expect(sent.at(-1)!.old).toBe(true)
  await press('Shapes for old people')
  await looked()
  expect(sent.at(-1)!.old).toBeUndefined()
})

test('a group or a person can get a type, and then new mods count too', async () => {
  const sent = await made(() => TYPED)
  await go('Guards')
  const label = 'Shape of women for Guards'
  await select('Type for ' + label, 'athletic')
  // Those of other types are not there now.
  expect(choices(label)).toEqual([
    'AutomaticAs they are now',
    'Any shapeAtrium takes those that fit',
    'Any athleticAny of these 3, and those of new mods',
    'AAthletic · Toned. Women. From Strong',
    'BAthletic · Toned. Women. From Strong',
    'CAthletic · Muscular. Women',
  ])
  await choose(label, 'Any athletic')
  await select('Type for Tattoos for Guards', 'tattoos/dragons')
  await choose('Tattoos for Guards', 'Any tattoos · dragons')
  await looked()
  const [rule] = sent.at(-1)!.rules
  expect([rule!.presets, rule!.paints]).toEqual([['*women/athletic'], ['*/tattoos/dragons']])
  await go('People')
  expect(lines('Factions and groups')[0]![1]).toBe(
    'Any athletic for women. Tattoos for one in four',
  )
  await go('Guards')
  expect(chosen(label)).toEqual(['Any athletic'])
  // The large types are there without a search, and then the looks by their types.
  const names = tiles(label).map((tile) => tile.querySelector('.name')!.textContent)
  expect(names).toEqual([
    'Automatic',
    'Any shape',
    'Any athletic',
    'Any curvy',
    'A',
    'B',
    'C',
    'D',
    'E',
  ])
  await choose(label, 'Any athletic')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual([])

  await go('General')
  await press('A look for everyone')
  await looked()
  await find('hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  await select('Type for Shape of Hilde', 'large')
  await choose('Shape of Hilde', 'Any large')
  await looked()
  expect(sent.at(-1)!.rules[0]!.presets).toEqual(['*/large'])
})

/** Tattoos for women, for men and for both, and hair. */
const INK: Rough = {
  ...TWO,
  groups: [...TWO.groups, { name: 'Farmers', npcs: 2, women: 1, men: 1 }],
  paints: [
    ...['Rose 1', 'Rose 2', 'Rose 3'].map((name) => ({
      ...{ name, places: ['body'], kind: 'tattoos/back', mod: 'Roses', file: `roses/${name}.dds` },
      ...{ sexes: ['female'] as Sex[], sexes_by: 'its mod' },
    })),
    {
      ...{ name: 'Trimmed 1', places: ['body'], kind: 'body-hair/pubic', texture: 'hair.dds' },
      ...{ sexes: ['female'], sexes_by: 'its type' },
    },
    { name: 'Anchor', places: ['body'], kind: 'tattoos/arms', sexes: ['male'] },
    { name: 'Oak', places: ['body'], kind: 'tattoos/arms', sexes: ['female', 'male'] },
  ],
}
const options = (label: string) =>
  [...labelled<HTMLSelectElement>(label).options].map((one) => one.textContent)
const named = (label: string) =>
  tiles(label).map((tile) => tile.querySelector('.name')!.textContent)

test('women and men each have their own tattoos', async () => {
  const sent = await made(() => INK)
  await press('Give everyone a look')
  await looked()
  // No slider for what they cannot have.
  expect(share('Women: Body hair')).toBe('0')
  expect(document.querySelector('[aria-label="Men: Body hair"]')).toBeNull()
  expect(text('.at-pane')).toContain('None for men')

  await go('Farmers')
  const some = ['Automatic', 'Any tattoo or paint']
  const large = ['Any tattoos', 'Any body hair']
  const women = ['Trimmed 1', 'Rose 1', 'Rose 2', 'Rose 3']
  const whom = 'For whom: Tattoos for Farmers'
  expect(options(whom)).toEqual(['Everybody', 'Women (4)', 'Men (1)', 'Women and men (1)'])
  await select(whom, 'Women')
  const shown = named('Tattoos for Farmers')
  expect(shown.slice(0, 4)).toEqual([...some, ...large])
  expect(shown.slice(4).sort()).toEqual([...women].sort())
  // Hair has a picture like each tattoo.
  const hair = tiles('Tattoos for Farmers').find((one) => one.textContent!.startsWith('Trimmed'))!
  await until(() => hair.querySelector('img'))
  expect(hair.textContent).toBe('Trimmed 1Body hair · Pubic. Women')
  await select(whom, 'Men')
  expect(named('Tattoos for Farmers')).toEqual([...some, 'Anchor'])

  // Only women are guards, so nothing here is only for men.
  await go('Guards')
  const first = ['All for women', 'Women (4)', 'Women and men (1)']
  expect(options('For whom: Tattoos for Guards')).toEqual(first)
  expect(named('Tattoos for Guards')).not.toContain('Anchor')
  await find('hilde')
  await press('Hilde')
  await press('Choose a look: Hilde')
  expect(options('For whom: Tattoos of Hilde')).toEqual(first)
  expect(named('Tattoos of Hilde')).not.toContain('Anchor')

  await go('Your mods')
  const titles = [...document.querySelectorAll('.at-pane h3')].map((one) => one.textContent)
  expect(titles.slice(-3)).toEqual([
    ...['4 tattoos for women', '1 tattoo for men', '1 tattoo for women and men'],
  ])
  await press('All tattoos and paint for men')
  expect(named('Tattoos and paint')).toEqual(['Anchor'])
  await select('For whom: tattoos and paint', 'Women')
  expect(named('Tattoos and paint').sort()).toEqual([...women].sort())

  // The user corrects one, and then all of its mod.
  await press('Change the type of Rose 2')
  expect(text('.tile > .tags > span')).toBe('By its name. For women, by its mod')
  await select('Women or men: Rose 2', 'male')
  await looked()
  expect(sent.at(-1)!.types).toEqual({ paints: { 'Rose 2': { sex: 'male' } } })
  expect(text('.tile > .tags > span')).toBe('By its name. For men, by your choice')
  await press('All 3 of this mod')
  await looked()
  const files = ['Rose 1', 'Rose 2', 'Rose 3'].map((name) => [`roses/${name}.dds`, { sex: 'male' }])
  expect(sent.at(-1)!.types!.files).toEqual(Object.fromEntries(files))
  await select('For whom: tattoos and paint', 'Men')
  expect(named('Tattoos and paint').sort()).toEqual(['Anchor', 'Rose 1', 'Rose 2', 'Rose 3'])
  // What goes by its type goes by the new one too.
  await select('For whom: tattoos and paint', 'Women')
  await press('Change the type of Trimmed 1')
  expect(text('.tile > .tags > span')).toBe('By its name. Probably for women, by its type')
  await select('Type of Trimmed 1', 'body-hair/chest-and-belly')
  expect(text('.tile > .tags > span')).toBe('By your choice. Probably for men, by its type')
})

test('the user knows better what a look is, and whom it is for', async () => {
  const sent = await made(() => TYPED)
  await press('Give everyone a look')
  await looked()
  await go('Your mods')
  expect(cards('6 shapes')).toEqual([
    ...[
      ['Slim', '1'],
      ['Athletic', '3', 'Toned 2', 'Muscular 1'],
      ['Curvy', '2'],
      ['Small', '1'],
      ['Large', '1'],
    ],
  ])
  // The name that is read aloud has the number too.
  expect(document.querySelector('.subs button')!.ariaLabel).toMatch(/Toned, 2$/)
  expect(lines('6 shapes').at(-1)).toEqual(['Made for somebody', 'For Orcs', '1'])
  // A tattoo is there by its place and by its style.
  expect(cards('1 tattoo for women')).toEqual([['Makeup', '1']])
  expect(cards('2 tattoos for women and men')).toEqual([
    ['Back', '1'],
    ['Arms', '1'],
    ['Dragons', '1'],
  ])
  expect([...document.querySelectorAll('.shelf h4')].map((one) => one.textContent)).toEqual([
    ...['By size', 'Others', 'Tattoos by place', 'Tattoos by style'],
  ])
  const search = (words: string) => type(labelled('Find a type or a look'), words)
  const titles = () => [...document.querySelectorAll('.at-pane h3')].map((one) => one.textContent)
  await search('wyrm')
  expect(titles()).toEqual(['1 of 2 tattoos for women and men'])
  // What was found is there with one press, also behind a type.
  await press('Show them')
  expect(choices('Tattoos and paint').join()).toMatch(/^[^,]*Wyrm[^,]*$/i)
  await go('Your mods')
  // All words count, and women are not men.
  await search('athletic women')
  // The same ones are there by their size.
  expect(cards('3 of 6 shapes')).toEqual([
    ['Athletic', '3', 'Toned 2', 'Muscular 1'],
    ['Large', '1'],
  ])
  await press('Athletic')
  expect(choices('Shapes').every((one) => one.includes('Women'))).toBe(true)
  await go('Your mods')
  await search('men')
  expect(titles()).toEqual(['1 of 6 shapes', '1 of 2 skins', '2 of 2 tattoos for women and men'])
  await search('')
  await press('Made for somebody')
  expect(choices('Shapes')).toEqual(['DWomen. Made for Orcs'])
  await press('Change the type of D')
  await select('Who can get D', '')
  await looked()
  expect(sent.at(-1)!.types).toEqual({ presets: { D: { for: '' } } })
  // Each type has its own heading, and one that is open has those below it.
  await go('Your mods')
  await press('All shapes')
  expect(heads()).toEqual(['Slim', 'Athletic', 'Curvy'])
  await select('Type of shapes', 'athletic')
  expect(heads()).toEqual(['Toned', 'Muscular'])
  await go('Your mods')
  await press('All tattoos and paint for women')
  expect(heads()).toEqual(['Makeup'])
  await select('For whom: tattoos and paint', '')
  expect(heads()).toEqual(['Tattoos · Back', 'Tattoos · Arms', 'Makeup'])
  // Now it counts for everyone.
  await go('General')
  expect(share('Women: Curvy')).toBe('33')
  await choose('How people look', 'Mixed')
  expect(share('Women: Curvy')).toBe('40')

  await see('shapes')
  await select('Mod of shapes', 'Strong')
  expect(choices('Shapes')).toHaveLength(2)
  await select('Type of all shapes of Strong', 'slim')
  await looked()
  expect(sent.at(-1)!.types!.files).toEqual({ 'strong.xml': { kind: 'slim' } })
  expect(choices('Shapes')[0]).toBe('AWomen. From Strong')
  expect(heads()).toEqual(['Slim'])
  await select('Type of all shapes of Strong', '*')
  await go('Your mods')
  await press('All shapes')
  await press('Change the type of D')
  await select('Who can get D', '*')
  await looked()
  expect(sent.at(-1)!.types).toBeUndefined()
})

test('a shape is on a body, which can be turned around', async () => {
  const { getContext, toDataURL } = HTMLCanvasElement.prototype
  // Nothing here can draw, so this only counts what would be drawn.
  let n = 0
  const paper = {
    createImageData: (x: number, y: number) => ({ data: new Uint8ClampedArray(x * y * 4) }),
    putImageData: ({ data }: ImageData) => (n = data.filter((one) => one).length),
  }
  Object.assign(HTMLCanvasElement.prototype, {
    getContext: (kind: string) => (kind === '2d' ? paper : null),
    toDataURL: () => 'data:,dummy',
  })
  // Not a body, only round posts for its trunk, a leg and an arm.
  const post = (top: number, x: number, wide: number) =>
    Array.from({ length: 12 }, (_, i): Ring => [
      top - i * 25,
      x,
      0,
      ...Array<number>(16).fill(wide),
    ])
  const form: Form = [post(800, 0, 100), post(500, 60, 40), post(750, 170, 30)]
  const presets = TYPED.presets!.map((one) => ({ ...one, size: 3 }))
  // The body of men cannot be covered, so there is a dummy for it.
  const asked: string[] = []
  figure = ({ name, sex, weight }, turns) => {
    asked.push([name, weight, turns && 'in 3D'].filter((part) => part !== false).join(' '))
    return sex === 'male' ? { form } : turns ? { model: ['', '', ''] } : { picture: '/4D/gP+A' }
  }
  try {
    const [hilde, olaf] = TWO.plan!.npcs
    const npcs = [
      { ...hilde!, shape: 'one of A, B', example: 'B', weight: 30 },
      { ...olaf!, shape: 'Lean' },
    ]
    const saved = { everybody: true, player: null, rules: [] }
    await made(() => ({ ...TYPED, presets, saved, plan: { ...TWO.plan!, npcs } }))
    const image = (at: Element) => at.querySelector('img')?.getAttribute('src')
    await go('Your mods')
    const card = () => document.querySelector('.types > li')!
    await until(() => image(card()))
    expect([image(card()), n > 0]).toEqual(['data:,dummy', true])
    // One person alone is no crowd.
    await go('Guards')
    expect(document.querySelector('.crowd')).toBeNull()
    await go('General')
    // The Tab key stops once in the row, and the arrows go on from there.
    const row = () => [...document.querySelectorAll<HTMLElement>('.crowd button')]
    const stops = () => row().map((one) => one.tabIndex)
    expect(stops()).toEqual([0, -1])
    row()[0]!.focus()
    await key(document.activeElement!, 'ArrowRight')
    expect([document.activeElement, stops()]).toEqual([row()[1], [-1, 0]])
    await key(document.activeElement!, 'ArrowRight')
    expect(document.activeElement).toBe(row()[0])
    await press('Hilde')
    expect(text('.at-bench h2.t-strong')).toBe('Hilde')
    // All shapes are on somebody as heavy as she is, and the window can show them on others too.
    await until(() => asked.includes('A 30'))
    await until(() => button('Turn A around'))
    await press('Turn A around')
    await until(() => text('.turned [role=status]').startsWith('This computer cannot'))
    expect(choices('Weight')).toEqual(['Their own weight', 'Slim', 'Medium', 'Heavy'])
    expect([chosen('Weight'), asked.at(-1)]).toEqual([['Their own weight'], 'A 30 in 3D'])
    await choose('Weight', 'Slim')
    await until(() => asked.at(-1) === 'A 0 in 3D')
    const before = asked.length
    await choose('Weight', 'Their own weight')
    expect(asked).toHaveLength(before)
    await act(async () => document.querySelector<HTMLElement>('.turned footer button')!.click())
    await go('Guards')
    const shape = () =>
      tiles('Shape of women for Guards').find(
        (one) => one.querySelector('.name')!.textContent === 'A',
      )!
    await until(() => button('Turn A around'))
    expect(shape().querySelectorAll('img')).toHaveLength(1)
    await press('Turn A around')
    await until(() => text('.turned [role=status]').startsWith('This computer cannot'))
    expect(image(document.querySelector('.turned')!)).toBe('data:,dummy')
    // A shape alone is shown as in BodySlide.
    expect([choices('Weight'), chosen('Weight')]).toEqual([['Slim', 'Medium', 'Heavy'], ['Heavy']])
    expect(asked.at(-1)).toBe('A 100 in 3D')
  } finally {
    Object.assign(HTMLCanvasElement.prototype, { getContext, toDataURL })
    figure = () => ({})
  }
})

test('the page of somebody shows all that they get, and warns of what is for others', async () => {
  const [hilde] = TWO.plan!.npcs
  const npcs = [
    {
      ...hilde!,
      ...{ shape: 'D', shape_by: 'by the rule "Hilde"', skin: 'Fair', skin_by: 'made for Nords' },
      paints: ['Runes: Oak, by chance, from General'],
    },
  ]
  const rule = { name: 'Hilde', who: { npcs: ['0xHilde', '0xHilde2'] }, presets: ['D'] }
  const saved = {
    ...{ everybody: true, player: null },
    rules: [{ ...rule, skins: [], paints: [], chance: 100 }],
  }
  const line = 'Hilde: "D" is made for Orcs, and they are not'
  const problems = [{ title: 'Look at this in the game, it is a guess', lines: [line] }]
  const plan = { ...TWO.plan!, npcs, problems }
  await made(() => ({ ...TYPED, paints: TWO.paints, saved, needed: false, plan }))
  await looked()
  await go('Hilde')
  await until(() => text('.now').includes('Rags'))
  expect(lines('What they get now')).toEqual([
    ['', 'Rags', 'Clothes, their own'],
    ['', 'D', 'Shape, by your choice for Hilde'],
    ['', 'Fair', 'Skin, made for Nords'],
    ['', 'Runes: Oak', 'Tattoo, by chance, from General'],
  ])
  expect(text('.at-pane')).toContain('"D" is made for Orcs, and they are not.')
})
