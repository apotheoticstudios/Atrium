import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { Looks, LooksRules } from '../looks'
import type { Card } from '../people'
import type { Desk } from '../requests'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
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
const status = () => text('.at-wardrobe > [role=status]')
const dialog = () => document.querySelector('.at-looks')
/** What Tools says about it. */
const state = () => text('.at-toollist [data-id]:has([aria-label="Edit NPC looks"]) .status')
const select = (label: string) => labelled<HTMLSelectElement>(label)
/** Without the buttons of each. */
const lines = (group: string) =>
  [...document.querySelectorAll(`.at-looks [role=group][aria-label="${group}"] li`)].map((li) =>
    [...li.querySelectorAll(':scope > :is(span, .at-link)')].map((child) =>
      child.textContent!.trim(),
    ),
  )
const choices = (label: string) => [...select(label).options].map((option) => option.text)
const off = (label: string) => (button(label) as HTMLButtonElement).disabled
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
  expect(status()).toBe('1 shape and 2 skins fit the bodies of this profile.')
  expect(state()).toBe('Ready')
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  expect(status()).toBe('4 people get a look once you save.')
  expect(state()).toBe('Not saved yet')
  expect(document.querySelector('[aria-label="Tools, looks not saved yet"]')).not.toBeNull()
  expect(lines('Who gets what')).toEqual([['Everyone', 'Any shape and any skin that fit']])
  expect(lines('Everybody')[0]).toEqual(['First of the Guards', 'Shape: Slim. Skin: Fair, Rough'])
  expect(existsSync(LIST())).toBe(false)

  // The window makes room for what the deploy shows.
  await press('Save and deploy')
  expect(dialog()).toBeNull()
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('The looks are saved')
  expect(read()).toContain('Fair, Rough')
  // The list for the clothes is another one.
  expect(localStorage.getItem('atrium.clothing')).toBeNull()
  await until(() => state() === 'Ready')
  await press('Run NPC looks')
  await until(() => status().endsWith('it is saved.'))
  expect(button('Save and deploy')).toBeUndefined()

  // A copy of the profile or another PC has the same list.
  localStorage.removeItem('atrium.looks')
  await show()
  await until(() => status().endsWith('it is saved.'))
  expect(lines('Who gets what')).toHaveLength(1)

  // Without a list, people look as before.
  await press('Clear the list')
  await until(() => button('Save and deploy'))
  expect(status()).toBe('The list is empty, so everybody looks as before again.')
  await press('Save and deploy')
  await until(() => !existsSync(LIST()))
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('Everybody looks as before again.')
  expect((await profile()).rows.map(({ enabled }) => enabled)).toEqual([true, true, true, false])
})

test('a group has its own look, and stands in its place', async () => {
  await open()
  await type(select('Add a group'), 'Farmers')
  await type(select('Add a group'), 'Guards')
  await looked()
  // Guards come first, whenever somebody adds them.
  expect(lines('Who gets what')).toEqual([['Guards 2 people'], ['Farmers 2 people']])
  expect(document.querySelector('[aria-label="Add a group"]')).toBeNull()
  expect(choices('Shape for Guards')).toEqual([
    'No shape',
    'Any shape that fits',
    'Slim (women)',
    'Old (men, for another body)',
  ])
  await type(select('Shape for Farmers'), '')
  await type(select('Skin for Farmers'), 'Rough')
  // Who gets a tattoo is a second question.
  expect(document.querySelector('.chance')).toBeNull()
  await type(select('Tattoo for Farmers'), 'Leaf')
  expect(select('How many of Farmers get a tattoo').value).toBe('25')
  await type(select('How many of Farmers get a tattoo'), '100')
  expect(select('How many of Farmers get a tattoo').value).toBe('100')
  await looked()
  expect(select('Shape for Guards').value).toBe('*')
  expect(lines('Everybody')[2]).toEqual(['First of the Farmers', 'Skin: Rough. Tattoo: Leaf'])
  await press('Remove Farmers')
  await looked()
  expect(status()).toBe('2 people get a look once you save.')
  // Those with a look come first.
  expect(lines('Everybody').at(-1)).toEqual([
    'Second of the Farmers',
    'Nothing: no rule that fits has one',
  ])
  await press('Give everyone a look')
  await looked()
  expect(lines('Who gets what')[1]).toEqual(['Everyone else', 'Any shape and any skin that fit'])
  await press('Remove everyone')
  await press('Remove Guards')
  await type(select('Shape of your character'), 'Slim')
  await looked()
  expect(status()).toBe('Only your character gets a shape once you save.')
  expect(select('Shape of your character').selectedOptions[0]!.text).toBe('You: Slim (women)')
  expect(button('Clear the list')).toBeDefined()
  await type(select('Shape of your character'), '')
  await looked()
  expect(button('Save and deploy')).toBeUndefined()
  expect(button('Clear the list')).toBeUndefined()
})

test('one press leaves somebody alone, in the next deploy too', async () => {
  await open()
  const followers = () => select('Followers').selectedOptions[0]!.text
  // Without a list nobody gets anything, so there is nobody to leave alone.
  expect(lines('Everybody')).toEqual([])
  await press('Give everyone a look')
  await until(() => status().startsWith('4 people'))
  await press('Never change: Second of the Guards')
  await until(() => status().startsWith('Looking'))
  expect(status()).toBe('Looking at who gets what')
  await until(() => status().startsWith('2 people'))
  // It counts for all records of this person, and nobody else moves to this place.
  expect(lines('Everybody').slice(0, 3)).toEqual([
    ['First of the Guards', 'Nothing: you chose it'],
    ['Second of the Guards', 'Nothing: you chose it'],
    ['First of the Farmers', 'Shape: Slim. Skin: Fair, Rough'],
  ])
  expect(followers()).toBe('Followers stay as they are')
  await type(select('Followers'), 'too')
  await until(() => followers() === 'Followers get a look too')
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  const list = JSON.parse(readFileSync(data('Atrium looks.json'), 'utf8')) as { people: object }
  const never = ['0xFirst~Guards.esp', '0xSecond~Guards.esp']
  expect(list.people).toEqual({ never, followers: true })

  await press('Run NPC looks')
  await until(() => status().endsWith('it is saved.'))
  await press('Can change again: First of the Guards')
  await until(() => status() === '4 people get a look once you save.')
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
const IS: Looks = {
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
    problems: [{ title: 'Does not fit', lines: ['One', 'Two'] }],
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
/** The window with this answer, and the rules that it sent. */
async function made(
  answer: (rules: LooksRules) => Looks | string,
  first = true,
  about?: (id: string) => Promise<Card>,
) {
  const sent: LooksRules[] = []
  const ask = (async (type: string, body: { rules: LooksRules; id: string }) => {
    if (type === 'person' && about) return about(body.id)
    if (type === 'looks') {
      sent.push(body.rules)
      const is = answer(body.rules)
      if (typeof is === 'string') throw { code: 'LOOKS', message: is }
      const some = body.rules.everybody || body.rules.rules.length
      return some ? is : { ...is, plan: null, needed: false }
    }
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
  expect(choices('Add a group')).toEqual(['Add a group', 'Guards (150)'])
  expect(choices('Shape of your character')).toEqual([
    'No shape for your character',
    'You: Both (women and men)',
    'You: Lean (men, for another body)',
  ])
  await type(select('Add a group'), 'Guards')
  await looked()
  // There is no skin, so the rule does not ask for one.
  expect(sent.at(-1)).toEqual({
    everybody: false,
    player: null,
    rules: [
      {
        ...{ name: 'Guards', who: { groups: ['Guards'] }, presets: ['*'], skins: [] },
        ...{ paints: [], chance: 25 },
      },
    ],
  })
  expect(lines('Who gets what')).toEqual([['Guards 150 people']])
  expect(lines('Good to know')).toEqual([
    ['Does not fit', 'One. Two'],
    ['A note', ''],
  ])
  expect(status()).toBe('151 people get a look once you save.')
  // Whoever gets nothing is at the end.
  expect(lines('Everybody')).toHaveLength(100)
  expect(lines('Everybody')[0]![0]).toBe('Guard 0')
  await type(labelled('Find somebody'), 'guard 149')
  expect(lines('Everybody')).toEqual([['Guard 149', 'Shape: one of A, B']])
  await press('Save and deploy')
  await until(() => document.querySelector('.at-note'))
  expect(text('.at-note')).toContain('Can’t save the looksThe disk is full.')
})

test('what is chosen can be gone, and what is missing has to come first', async () => {
  const needs = ['RaceMenu, which Atrium looks needs']
  await made(() => ({ ...IS, plan: { ...IS.plan!, needs } }))
  await type(select('Add a group'), 'Guards')
  await type(select('Shape for Guards'), 'Lean')
  await looked()
  expect(text('.at-looks .need')).toContain('Not there yet: RaceMenu')
  expect(off('Save and deploy')).toBe(true)
  await made(() => ({ ...IS, presets: [] }), false)
  expect(select('Shape for Guards').selectedOptions[0]!.text).toBe('Lean (gone)')
  expect(off('Give everyone a look')).toBe(true)
  expect(off('Save and deploy')).toBe(false)
})

test('a failure is in the window, and can be tried again', async () => {
  await made(() => 'Data is damaged.')
  expect(status()).toBe('Data is damaged.')
  expect(button('Try again')).toBeDefined()
  await press('Close')
  expect(dialog()).toBeNull()
})

test('a list that the program refuses can be cleared', async () => {
  await made(({ rules }) => (rules.length ? 'This rule is damaged.' : IS))
  await type(select('Add a group'), 'Guards')
  await until(() => status() === 'This rule is damaged.')
  await press('Clear the list')
  await until(() => button('Give everyone a look'))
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
  expect(status()).toBe('1 shape and 1 skin fit the bodies of this profile.')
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
  expect(document.querySelectorAll('.at-wardrobe')).toHaveLength(1)
  expect(dialog()).toBeNull()
})

test('a problem that another tool can repair opens that tool', async () => {
  const setting = { kind: 'settings', at: 'iNumOverlays:Overlays/Hands' } as const
  const problems = [
    { title: 'No paints on hands', lines: ['iNumOverlays is 0'], open: setting },
    { title: 'Cannot follow', lines: ['Coat: 3'], open: { kind: 'outfits' } as const },
    { title: 'Does not fit', lines: ['One'] },
  ]
  await made(() => ({ ...IS, plan: { ...IS.plan!, problems } }))
  mkdirSync(data('SKSE/Plugins'), { recursive: true })
  writeFileSync(data('SKSE/Plugins/skee64.ini'), '[Overlays/Hands]\niNumOverlays=0\n')
  await press('Give everyone a look')
  await looked()
  const buttons = document.querySelectorAll('[aria-label="Good to know"] button')
  expect(buttons).toHaveLength(2)
  await press('Open Mod settings: No paints on hands')
  expect(dialog()).toBeNull()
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
  await press('First of the Guards')
  const card = () => text('[aria-label="About First of the Guards"]')
  await until(() => card().startsWith('Clothes'))
  expect(card()).toBe('ClothesRags, their ownShapeSlim, by a ruleSkinFair, Rough, by a rule')
  // One card is open at a time, and what is not saved is not in it.
  await press('Second of the Guards')
  expect(document.querySelectorAll('.card')).toHaveLength(1)
  await press('Never change: Second of the Guards')
  await until(() => text('.card').endsWith('before you save.'))
  expect(text('.card')).toContain('Slim, by a rule')
})

test('about a child the card only says that there is nothing', async () => {
  const child = { ...person('Child'), other_records: [] }
  const refuses = 'Nobody who is surely an adult has the name 0xChild.'
  await made(() => ({ ...IS, plan: { ...IS.plan!, npcs: [child] } }))
  await press('Give everyone a look')
  await looked()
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
  await press('Guard 1')
  await press('Guard 2')
  await act(async () => ends.get('0xGuard 1')!())
  expect(text('.card')).toBe('Looking at who decides it')
  await act(async () => ends.get('0xGuard 2')!())
  expect(text('.card')).toContain('Shape0xGuard 2, xSkinNone, yTattooOak, z')
})
