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
  openRun,
  press,
  profile,
  query,
  runs,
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

test('a file tells everything that ever happened to it', async () => {
  await twoMods()
  await deployment.choose()
  await mount()
  await press('Deploy')
  await press('Snow')
  await press('Deploy')
  await openRun('Deployed Default')
  expect(runs()).toEqual([])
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

test('Logs opens the last runs and deploys, and a note stays', async () => {
  await twoMods()
  await deployment.choose()
  let fails = true
  const ask = (async (type: 'events', more: object) => {
    if (type === 'events' && fails) throw { code: 'LIBRARY_BUSY', message: 'The library is busy.' }
    return desk.ask(type, more as Record<string, unknown>)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await visit('logs')
  await press('Runs')
  expect(text('main')).toContain('The library is busy.')
  fails = false
  await press('Runs')
  expect(runs()).toEqual(['Nothing is recorded yet'])
  await press('Runs')
  expect(runs()).toEqual([])
  // Logs has a filter with the same name.
  await visit('mods')
  await press('Deploy')
  await wait(100)
  await openRun('Deployed Default')
  await type(field('Note'), 'Before the trouble')
  await press('Save note')
  await wait(50)
  expect(button('Save note')).toBeUndefined()
  await press('Done')
  await openRun('Deployed Default')
  expect(field('Note').value).toBe('Before the trouble')
})
