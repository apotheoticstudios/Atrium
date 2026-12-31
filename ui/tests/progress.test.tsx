import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, test } from 'vitest'
import { Bench } from '../features/Bench'
import { Progress, type ProgressRow } from '../features/Progress'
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
