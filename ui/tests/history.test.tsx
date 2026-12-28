import { act } from 'react'
import { expect, test } from 'vitest'
import { eventWords } from '../features/history'
import type { Event } from '../history'
import type { Desk } from '../requests'
import {
  add,
  button,
  deployment,
  desk,
  dispatch,
  field,
  key,
  mount,
  press,
  profile,
  query,
  saved,
  text,
  twoMods,
  type,
  visit,
  wait,
} from './app'

const event = (more: Partial<Event>): Event => ({
  ...{ id: 1, kind: 'import', subject: 'Oak 1.0', profileId: null, revision: null },
  ...{ started: 1, ended: 2, outcome: 'done', failure: null, note: null, details: {}, files: 0 },
  ...more,
})

test('every event says what happened and how it ended', () => {
  const said = (more: Partial<Event>) => {
    const { title, state, more: rest } = eventWords(event(more))
    return [title, state, rest].filter(Boolean).join(' | ')
  }
  expect(said({})).toBe('Imported Oak 1.0')
  expect(said({ details: { known: true, repaired: true } })).toBe(
    'Imported Oak 1.0 again | Repaired its files',
  )
  expect(said({ outcome: 'failed', failure: 'UNSAFE_PATH: This path is not safe.' })).toBe(
    'Importing Oak 1.0 | Failed | This path is not safe.',
  )
  const own = { kind: 'profile', subject: 'Default' }
  expect(said({ ...own, details: { action: 'created', added: 2 } })).toBe(
    'Created Default | 2 mods added',
  )
  expect(said({ ...own, details: { on: 1, moved: 1 } })).toBe(
    'Changed Default | 1 mod enabled, 1 mod moved',
  )
  expect(said({ ...own, details: { action: 'renamed', from: 'Old' } })).toBe(
    'Renamed Default | Renamed from Old',
  )
  expect(said({ kind: 'deploy', subject: 'Default', outcome: null })).toBe(
    'Deploying Default | Running',
  )
  expect(said({ kind: 'deploy', subject: 'Default', outcome: 'undone' })).toBe(
    'Deploying Default | Undone',
  )
  expect(said({ kind: 'tool', subject: 'LOOT', outcome: 'stopped' })).toBe('Ran LOOT')
  // A newer Atrium can have kinds that this one does not know.
  expect(said({ kind: 'dance', subject: 'Polka' })).toBe('Polka')
})

const titles = () =>
  [...document.querySelectorAll('.at-history .what > button')].map((el) => el.textContent)
const open = (title: string, at = 0) =>
  act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-history .what > button')]
      .filter((el) => el.textContent === title)
      [at].click(),
  )

test('the history shows what happened, and brings an earlier profile back', async () => {
  await twoMods()
  await add('Lake', 3)
  await mount()
  await press('Oak')
  await visit('history')
  await wait(200)
  expect(titles().slice(0, 3)).toEqual(['Changed Default', 'Imported Lake 1.0', 'Changed Default'])
  expect(text('.at-history .at-mod')).toContain('1 mod disabled')

  await press('Mods')
  await wait(50)
  expect(titles()).toEqual(['Imported Lake 1.0', 'Imported Snow 1.0', 'Imported Oak 1.0'])
  await type(query('[aria-label="Search names, failures and notes"]'), 'snow')
  await wait(50)
  expect(titles()).toEqual(['Imported Snow 1.0'])

  // A note is found by the search, too.
  await open('Imported Snow 1.0')
  await type(field('Note'), 'Before the trouble')
  await press('Save note')
  await wait(50)
  expect(button('Save note')).toBeUndefined()
  await press('Done')
  await type(query('[aria-label="Search names, failures and notes"]'), 'trouble')
  await wait(50)
  expect(titles()).toEqual(['Imported Snow 1.0'])
  expect(query('.at-history [role=img]').dataset.hint).toBe('Before the trouble')
  await type(query('[aria-label="Search names, failures and notes"]'), 'nothing like this')
  await wait(50)
  expect(text('.at-history .at-none')).toBe('Nothing matches.')
  await type(query('[aria-label="Search names, failures and notes"]'), '')

  await press('Profiles')
  await wait(50)
  await open('Changed Default', 1)
  await press('Changes')
  await wait(50)
  expect(text('.at-event .at-differ')).toContain('Mods added 2')
  await press('What restoring would change')
  await wait(50)
  expect(text('.at-event .at-differ')).toBe('Mods enabled 1Oak 1.0')
  await press('Restore')
  await wait(100)
  await saved()
  expect((await profile()).rows.map((row) => row.enabled)).toEqual([true, true])
  expect(titles()[0]).toBe('Restored Default')
})

test('a file tells everything that ever happened to it', async () => {
  await twoMods()
  await deployment.choose()
  await mount()
  await press('Deploy')
  await press('Snow')
  await press('Deploy')
  await visit('history')
  await press('Deploys')
  await wait(100)
  const all = titles()
  expect(all.slice(0, 2)).toEqual(['Deployed Default', 'Deployed Default'])
  await open('Deployed Default')
  await press('Files1')
  await wait(50)
  const file = query('.at-event button.link')
  expect(file.textContent).toMatch(/pine\.txt$/)
  expect(text('.at-event .files')).toContain('Changed')
  await act(async () => file.click())
  await wait(50)
  const past = [...document.querySelectorAll('.past > li')].map((el) => el.children[1].textContent)
  expect(past).toEqual(['Changed', 'Added'])
  // The other event opens from there.
  await act(async () => query('.past button').click())
  expect(text('[role=tab][aria-selected=true]')).toBe('Overview')
  await press('Files1')
  await wait(50)
  expect(text('.at-event .files')).toContain('Added')
})

test('a history that cannot be read says so, and long ones come in parts', async () => {
  let fails = true
  const all = Array.from({ length: 450 }, (_, i) => event({ id: 450 - i, subject: 'Mod ' + i }))
  const ask = (async (type: string, more: { query: { before?: number; limit: number } }) => {
    if (type === 'setNote') return { ...all.at(-1), note: 'The first one' }
    if (type !== 'events') return desk.ask(type as 'events', more)
    if (fails) throw { code: 'LIBRARY_BUSY', message: 'The library is busy.' }
    const { before = Infinity, limit } = more.query
    return all.filter(({ id }) => id < before).slice(0, limit)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await visit('history')
  await wait(50)
  expect(text('.at-history [role=alert]')).toContain('The library is busy.')
  fails = false
  await press('Try again')
  await wait(50)
  expect(titles()).toHaveLength(200)
  // The arrow keys walk through the list.
  const [one, two] = document.querySelectorAll<HTMLElement>('.at-history .what > button')
  one.focus()
  await key(one, 'ArrowDown')
  expect(document.activeElement).toBe(two)
  await key(two, 'ArrowUp')
  expect(document.activeElement).toBe(one)
  await press('Show earlier')
  await wait(50)
  await press('Show earlier')
  await wait(50)
  expect(titles()).toHaveLength(450)
  expect(button('Show earlier')).toBeUndefined()
  // Something new leaves the earlier ones where they are.
  all.unshift(event({ id: 451, subject: 'New' }))
  await open('Imported Mod 449')
  await type(field('Note'), 'The first one')
  await press('Save note')
  await wait(50)
  expect(titles()).toHaveLength(451)
  expect(titles()[0]).toBe('Imported New')
  expect(query('.at-history [role=img]').dataset.hint).toBe('The first one')
})
