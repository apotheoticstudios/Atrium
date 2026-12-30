import { act } from 'react'
import { expect, test } from 'vitest'
import type { Problem } from '../problems'
import type { Desk, Inbox, InboxAction } from '../requests'
import {
  button,
  desk,
  labelled,
  mount,
  press,
  problems,
  query,
  text,
  twoMods,
  type,
  visit,
} from './app'

const labels = () => [...document.querySelectorAll('.at-set .k')].map((el) => el.textContent)
const row = () => labelled('Solved problems').closest('.row')!.nextElementSibling
const turn = (value: 'on' | 'off') =>
  act(async () => query(`[aria-label="Solved problems"] [value=${value}]`).click())

/** GitHub as Atrium sees it. */
function github() {
  const asked: InboxAction[] = []
  const state: Inbox & { refusal?: string } = { repository: null, problem: null }
  const inbox: Desk['inbox'] = async (action) => {
    asked.push(action)
    if (action.type === 'connect') {
      if (state.refusal) throw { code: 'BAD_TOKEN', message: state.refusal }
      state.repository = action.repository
    }
    if (action.type === 'disconnect') state.repository = null
    if (action.type === 'send') state.problem = null
    return { repository: state.repository, problem: state.problem }
  }
  return { asked, state, inbox }
}

test('nothing is noted or sent until the person wants that', async () => {
  const own = github()
  await mount({ desk: { ...desk, inbox: own.inbox } })
  await visit('settings', 'App')
  expect(query('[aria-label="Solved problems"] [aria-checked=true]').textContent).toBe('Off')
  expect(labels()).not.toContain('Send to GitHub')
  await turn('on')
  expect(labels()).toContain('Send to GitHub')
  expect(row()!.textContent).toContain('No files waiting')
  expect(button('Show files')).toBeUndefined()
  await visit('mods')
  await visit('settings', 'App')
  expect(query('[aria-label="Solved problems"] [aria-checked=true]').textContent).toBe('On')
  await turn('off')
  expect(labels()).not.toContain('Send to GitHub')
  expect(own.asked.every((action) => action.type === 'status')).toBe(true)
})

test('a repository is connected with a token, which the page forgets', async () => {
  const own = github()
  await mount({ desk: { ...desk, inbox: own.inbox } })
  await visit('settings', 'App')
  await turn('on')
  expect(button('Connect')!.disabled).toBe(true)
  await type(labelled<HTMLInputElement>('Owner/repository'), 'oak/ash')
  const token = labelled<HTMLInputElement>('Access token')
  expect(token.type).toBe('password')
  await type(token, 'made-up')
  own.state.refusal = 'GitHub does not accept this token.'
  await press('Connect')
  expect(text('.at-set [role=alert]')).toBe('GitHub does not accept this token.')
  own.state.refusal = undefined
  await press('Connect')
  expect(own.asked.at(-1)).toEqual({ type: 'connect', repository: 'oak/ash', token: 'made-up' })
  expect(row()!.textContent).toContain('Each note becomes an issue in oak/ash.')
  expect(document.querySelector('.at-set [role=alert]')).toBeNull()
  expect(document.querySelector('.at-set input')).toBeNull()
  await press('Disconnect')
  expect(labelled<HTMLInputElement>('Access token').value).toBe('')
})

test('files that wait can be opened, and say why they wait', async () => {
  const own = github()
  Object.assign(own.state, { repository: 'oak/ash', problem: 'GitHub does not find it.' })
  const asked: string[] = []
  const ask = (async (type: 'solved', more?: Record<string, unknown>) => {
    asked.push(type)
    if (type === 'solved') return { on: false, files: own.state.problem ? 2 : 0 }
    return desk.ask(type, more)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask, inbox: own.inbox } })
  await visit('settings', 'App')
  // They also show while it is off.
  expect(row()!.textContent).toContain('2 files waiting')
  expect(text('.at-set [role=alert]')).toBe('GitHub does not find it.')
  await press('Show files')
  expect(asked).toContain('solvedFolder')
  await press('Try again')
  expect(row()!.textContent).toContain('No files waiting')
  expect(document.querySelector('.at-set [role=alert]')).toBeNull()
})

test('Atrium knows which problems its own buttons solve', async () => {
  const [oak] = await twoMods()
  const done: unknown[] = []
  const ask = (async (type: 'solved', more?: Record<string, unknown>) => {
    if (String(type) === 'helped') done.push(more)
    return desk.ask(type, more)
  }) as Desk['ask']
  const own = (key: string, fix: Problem['fix']): Problem => ({
    key,
    level: 'warning',
    title: key,
    text: 'Text.',
    files: [],
    mods: [oak.variantId],
    fix,
    silenced: false,
  })
  const list = async () => [own('LOOK', null), own('TURN_OFF', 'disable')]
  await mount({ desk: { ...desk, ask }, problems: { ...problems, list } })
  await visit('problems')
  await press('Show in Mods')
  expect(done).toEqual([])
  await visit('problems')
  await press('Disable')
  expect(done).toEqual([{ id: 'default', keys: ['TURN_OFF'] }])
})
