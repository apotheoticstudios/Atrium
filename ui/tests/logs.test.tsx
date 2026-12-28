import { act } from 'react'
import { beforeEach, expect, test, vi } from 'vitest'
import { daysOf, joined } from '../features/Logs'
import type { Level, LogEntry, LogQuery, LogsApi, Source } from '../logs'
import { button, labelled, mount, press, query, text, type, visit, wait } from './app'

let log: LogEntry[] = []
let asked: LogQuery[] = []
const write = (source: Source, message: string, level: Level = 'info', time = Date.now()) =>
  log.unshift({ id: log.length + 1, time, level, source, message, profile: 'Winter' })
/** Answers as the desktop does, but with three lines on a page. */
const page: LogsApi['page'] = async (query) => {
  asked.push(query)
  const { level, source, text = '', before } = query
  const all = log.filter(
    (e) =>
      (!level || e.level === level) &&
      (!source || e.source === source) &&
      (e.message + '\n' + e.profile).toLowerCase().includes(text.toLowerCase()) &&
      (!before || e.id < before),
  )
  return { entries: all.slice(0, 3), next: all.length > 3 ? all[2].id : null }
}
let tell = (_: number) => {}
const api: LogsApi = {
  page,
  added: async (cb) => {
    tell = cb
    return () => (tell = () => {})
  },
}
const lines = () =>
  [...document.querySelectorAll('.at-line > :last-child')].map((el) => el.textContent)
beforeEach(() => {
  log = []
  asked = []
})

test('days go from old to new, and a repeated line only counts up', () => {
  const yesterday = Date.now() - 864e5
  write('Atrium', 'Started.', 'info', yesterday)
  for (let i = 0; i < 3; i++) write('Profiles', 'Saved.')
  write('Tools', 'Saved.')
  const days = daysOf(log)
  expect(days.map((d) => d.lines.map((l) => [l.message, l.times]))).toEqual([
    [['Started.', 1]],
    [
      ['Saved.', 3],
      ['Saved.', 1],
    ],
  ])
  // New lines go in front of the pages that are loaded. If too much is new, those start over.
  const page = (...ids: number[]) => ({
    entries: log.filter((e) => ids.includes(e.id)),
    next: ids[0],
  })
  expect(joined(page(4, 5), page(2, 3, 4)).entries.map((e) => e.id)).toEqual([5, 4, 3, 2])
  expect(joined(page(4, 5), page(2, 3, 4)).next).toBe(2)
  expect(joined(page(4, 5), page(1, 2)).entries.map((e) => e.id)).toEqual([5, 4])
})

test('the log shows every source, filters and finds lines, and goes back page by page', async () => {
  write('Atrium', 'Atrium started.')
  write('Library', 'Imported Oak.')
  write('Library', 'snow.zip was not imported. (Bad ZIP)', 'error')
  write('Profiles', 'Saved the mod list of the profile Winter.')
  await mount({ logs: api })
  // Nothing is asked before the page is open.
  expect(asked).toEqual([])
  await visit('logs')
  const bad = 'snow.zip was not imported. (Bad ZIP)Winter'
  const saved = 'Saved the mod list of the profile Winter.'
  expect(lines()).toEqual(['Imported Oak.Winter', bad, saved])
  await press('Show earlier')
  expect(lines()).toHaveLength(4)
  expect(button('Show earlier')).toBeUndefined()

  const source = (name: string) =>
    [...document.querySelectorAll<HTMLElement>('.at-lograil .ln')].find(
      (el) => el.firstElementChild!.textContent === name,
    )!
  expect(source('Library').querySelector('b')!.dataset.hint).toBe('Error today')
  expect(source('Tools').className).toContain('quiet')
  await act(async () => source('Library').click())
  await wait()
  expect(lines()).toHaveLength(2)
  await press('Errors')
  expect(lines()).toEqual([bad])
  // A search is no pattern.
  await type(labelled('Search the log'), '(bad')
  await wait()
  expect(text('.at-line mark')).toBe('(Bad')
  await type(labelled('Search the log'), 'zzz')
  await wait()
  expect(text('.at-nolines')).toContain('No lines match.')
  await press('Show all lines')
  expect(lines()).toHaveLength(2)
  await act(async () => source('Tools').click())
  await wait()
  expect(text('.at-nolines')).toBe('Nothing happened here yet.')
})

test('new lines appear by themselves, and a failure stops the asking', async () => {
  write('Atrium', 'Atrium started.')
  let broken = false
  const logs: LogsApi = {
    ...api,
    page: async (query) => {
      if (broken) throw { code: 'IO', message: 'The log cannot be read.' }
      return page(query)
    },
  }
  await mount({ logs })
  vi.useFakeTimers()
  try {
    const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms))
    await act(async () => query('nav a[href="#logs"]').click())
    await pass(10)
    expect(lines()).toEqual(['Atrium started.Winter'])
    // Many lines at once are read only once.
    asked = []
    for (const message of ['Checked.', 'Moved.', 'Purged.']) {
      write('Deploy', message)
      tell(log[0].id)
    }
    await pass(60)
    expect(lines().slice(-2)).toEqual(['Moved.Winter', 'Purged.Winter'])
    expect(asked).toHaveLength(6)
    broken = true
    write('Atrium', 'The log cannot be read.', 'error')
    tell(log[0].id)
    await pass(60)
    expect(text('.at-nolines')).toContain('The log cannot be read.')
    asked = []
    broken = false
    tell(99)
    await pass(9000)
    expect(asked).toEqual([])
    await act(async () => button('Try again')!.click())
    await pass(10)
    expect(asked.length).toBeGreaterThan(0)
    expect(document.querySelector('.at-nolines')).toBeNull()
  } finally {
    vi.useRealTimers()
  }
})
