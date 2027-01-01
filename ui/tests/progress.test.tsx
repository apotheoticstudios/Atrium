import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, test } from 'vitest'
import { Bench } from '../features/Bench'
import { Notice, type Note } from '../features/Notice'
import { Progress, type ProgressRow } from '../features/Progress'
import { hear } from '../waiting'
import './app'

const row = (more: Partial<ProgressRow>): ProgressRow => ({
  ...{ name: 'Oak.zip', phase: 'running', done: 0, total: null, speed: 0, text: null },
  ...more,
})
async function draw(rows: ProgressRow[], all = rows.length) {
  const host = document.body.appendChild(document.createElement('div'))
  await act(async () => createRoot(host).render(<Progress rows={rows} all={all} />))
  return host
}
const MB = 1024 * 1024

test('the card over a window says what each download does', async () => {
  const host = await draw([
    row({}),
    row({ done: 5 * MB, speed: MB }),
    row({ done: 5 * MB, total: 20 * MB, speed: MB }),
    row({ done: 20 * MB, total: 20 * MB }),
    row({ phase: 'paused', done: 5 * MB, total: 20 * MB }),
    row({ phase: 'installing' }),
    row({ phase: 'installed' }),
    row({ phase: 'failed', text: 'The download stopped. Try again.' }),
  ])
  expect([...host.querySelectorAll('[role=status]')].map((el) => el.textContent)).toEqual([
    'Starting',
    '5 MB, 1 MB/s',
    '5 of 20 MB, 1 MB/s',
    'Checking the file',
    'Paused',
    'Installing',
    'Installed',
    'The download stopped. Try again.',
  ])
  // Only a size that is known has a part. What is over has no bar.
  const bars = [...host.querySelectorAll('[role=progressbar]')]
  expect(bars.map((el) => el.getAttribute('aria-valuenow'))).toEqual([
    null,
    null,
    '25',
    '100',
    '25',
    null,
  ])
  expect(bars.map((el) => el.classList.contains('busy'))).toEqual([
    true,
    true,
    false,
    false,
    false,
    true,
  ])
})

test('the card counts what it has no room for, and its only link closes it', async () => {
  const host = await draw([row({}), row({}), row({})], 5)
  expect(host.textContent).toContain('2 more')
  expect([...host.querySelectorAll('a')].map((a) => a.getAttribute('href'))).toEqual(['/hide'])
})

test('the window of a tool shows that something goes on, and how far it is if that is known', async () => {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const bars = async (works: number | boolean | undefined, children?: string) => {
    const window = { title: 'Tool', state: 'Looking', works, children, close: () => {} }
    await act(async () => root.render(<Bench {...window} />))
    return [...host.querySelectorAll('[role=progressbar]')].map((bar) =>
      bar.getAttribute('aria-valuenow'),
    )
  }
  for (const children of [undefined, 'What there is']) {
    expect(await bars(undefined, children)).toEqual([])
    expect(await bars(true, children)).toEqual([null])
    // The start of something is known, too.
    expect(await bars(0, children)).toEqual(['0'])
    expect(await bars(50, children)).toEqual(['50'])
    expect(await bars(false, children)).toEqual([])
  }
  await act(async () => root.unmount())
})

test('the window of a tool says what it waits for, and goes on by itself', async () => {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const window = { title: 'Tool', state: 'Looking', works: true, close: () => {} }
  const line = async (...next: Parameters<typeof hear>) => {
    await act(async () => hear(...next))
    const bar = host.querySelector('[role=progressbar]')
    return [host.querySelector('[role=status]')!.textContent, bar?.getAttribute('aria-valuenow')]
  }
  const stage = (stage: string, done = 0, total = 0) => ({ stage, done, total, cancellable: true })
  await act(async () => root.render(<Bench {...window} />))
  expect(await line([['Tool'], null])).toEqual([
    'Waiting until Atrium is done with something else',
    null,
  ])
  expect(await line([['Tool'], stage('Building outfits', 455, 1820)])).toEqual([
    'Waiting: Building outfits, 455 of 1,820',
    '25',
  ])
  // That one counts bytes.
  expect(await line([['Tool'], stage('Verifying shared file', 5 * MB, 20 * MB)])).toEqual([
    'Waiting: Verifying shared file, 25%',
    '25',
  ])
  expect(await line([['Tool'], stage('Saving profile')])).toEqual(['Waiting: Saving profile', null])
  // Another window waits.
  expect(await line([['Other'], stage('Saving profile')])).toEqual(['Looking', null])
  expect(await line([[], null])).toEqual(['Looking', null])
  await act(async () => root.unmount())
})

test('what went well leaves the window of a tool with the next press, and a question stays', async () => {
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  let closed = 0
  const presses = async (more: Partial<Note>) => {
    const note: Note = { kind: 'check', title: 'Saved', text: 'All of it.', ...more }
    const said = <Notice note={note} close={() => closed++} />
    const body = <input type="range" aria-label="How many" />
    const window = { title: 'Tool', state: 'Saved', note: said, children: body, close: () => {} }
    await act(async () => root.render(<Bench {...window} />))
    const counts = []
    const slider = host.querySelector('input')!
    for (const act of [
      () => host.querySelector<HTMLElement>('.at-note p')!.click(),
      () => slider.click(),
      () => slider.dispatchEvent(new Event('change', { bubbles: true })),
    ]) {
      closed = 0
      act()
      counts.push(closed)
    }
    return counts
  }
  expect(await presses({})).toEqual([0, 1, 1])
  expect(await presses({ kind: 'warning' })).toEqual([0, 0, 0])
  expect(await presses({ actions: [{ label: 'Undo', go: () => {} }] })).toEqual([0, 0, 0])
  expect(await presses({ close: () => {} })).toEqual([0, 0, 0])
  await act(async () => root.unmount())
  // Outside of such a window it waits for the person.
  const corner = createRoot(host)
  const note: Note = { kind: 'check', title: 'Saved', text: 'All of it.' }
  await act(async () => corner.render(<Notice note={note} close={() => closed++} />))
  closed = 0
  document.body.click()
  expect(closed).toBe(0)
  await act(async () => corner.unmount())
})
