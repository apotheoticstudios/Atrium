import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { beforeEach, expect, test, vi } from 'vitest'
import { failure } from '../features/failure'
import { daysOf, joined } from '../features/Logs'
import type { FileEntry, FileQuery, FileSource, Level } from '../logs'
import type { LogEntry, LogQuery, LogsApi, Source } from '../logs'
import {
  add,
  app,
  bridge,
  button,
  desk,
  dispatch,
  labelled,
  mount,
  press,
  query,
  text,
  type,
  visit,
  wait,
} from './app'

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
/** The lines of files, oldest first. The cursor counts them. */
let written: FileEntry[] = []
let looked: FileQuery[] = []
const files: LogsApi['files'] = async (query, after) => {
  looked.push(query)
  const { sources, levels, search = '', limit } = query
  const all = written
    .slice(after?.all?.[0] ?? 0)
    .filter(
      (e) =>
        sources.includes(e.source) &&
        (!levels?.length || levels.includes(e.level as Level)) &&
        e.message.toLowerCase().includes(search.toLowerCase()),
    )
  return { entries: all.slice(-limit), cursor: { all: [written.length, 0] } }
}
const put = (source: FileSource, message: string, more: Partial<FileEntry> = {}) =>
  written.push({
    ...{ time: Date.now(), exact: true, level: 'info', source, file: source + '.log' },
    ...{ event: null, message },
    ...more,
  })
const api: LogsApi = {
  page,
  files,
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
  written = []
  looked = []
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

const at = (minutes: number) => Date.now() - minutes * 60_000
const view = async (name: string) => {
  await act(async () =>
    [...document.querySelectorAll<HTMLElement>('.at-lograil .ln')]
      .find((el) => el.firstElementChild!.textContent === name)!
      .click(),
  )
  await wait()
}

test('the lines of all logs are mixed by time, and each log can be read alone', async () => {
  write('Tools', 'Started Skyrim.', 'info', at(3))
  write('Tools', 'Skyrim has ended.', 'error', at(1))
  put('skse', 'plugin loaded', { time: at(2), file: 'EngineFixes.log' })
  put('skse', '  with no time of its own', { time: at(2), file: 'EngineFixes.log', exact: false })
  put('crash', 'Unhandled exception', { time: at(1.5), level: 'error' })
  put('atrium', 'End: failed GAME', { time: at(1), level: 'error' })
  await mount({ logs: api })
  await visit('logs')
  // What Atrium says in its technical log is there already, in better words.
  const shown = [
    'Started Skyrim.Winter',
    'plugin loaded',
    '  with no time of its own',
    'Unhandled exception',
    'Skyrim has ended.Winter',
  ]
  expect(lines()).toEqual(shown)
  const rows = [...document.querySelectorAll('.at-line')].map((el) => [
    el.children[0].textContent !== '',
    el.children[1].textContent,
  ])
  expect(rows[1]).toEqual([true, 'EngineFixes'])
  expect(rows[2]).toEqual([false, 'EngineFixes'])
  expect(text('.at-lograil h3')).toBe('Game')

  await view('Details')
  expect(lines()).toEqual(['End: failed GAME'])
  await view('Crash logs')
  expect(lines()).toEqual(['Unhandled exception'])
  await view('Papyrus')
  expect(text('.at-nolines')).toContain('only writes this log if it is on')
  await view('SKSE')
  await type(labelled('Search the log'), 'LOADED')
  await wait()
  expect(lines()).toEqual(['plugin loaded'])
  expect(text('.at-line mark')).toBe('loaded')
  await press('Warnings')
  expect(lines()).toEqual([])
  expect(text('.at-nolines')).toContain('No lines match.')
})

test('the newest line stays in view when the window changes, unless somebody reads above', async () => {
  write('Atrium', 'Oak')
  await mount({ logs: api })
  await visit('logs')
  await wait(100)
  const box = query('.at-lines')
  let height = 500
  Object.defineProperty(box, 'clientHeight', { get: () => 100 })
  Object.defineProperty(box, 'scrollHeight', { get: () => height })
  const resize = async (to: number) => {
    height = to
    await act(async () => window.dispatchEvent(new Event('resize')))
  }
  const scroll = async (to: number) => {
    box.scrollTop = to
    await act(async () => box.dispatchEvent(new Event('scroll', { bubbles: true })))
  }
  await scroll(400)
  await resize(900)
  // A browser stops at 800, which is the end.
  expect(box.scrollTop).toBe(900)
  await scroll(200)
  await resize(1200)
  expect(box.scrollTop).toBe(200)
})

test('files are followed while the page is open, and earlier lines come on demand', async () => {
  for (let i = 0; i < 1200; i++) put('skse', 'line ' + i, { time: at(60) + i })
  write('Tools', 'Started Skyrim.', 'info', at(61))
  write('Tools', 'Skyrim has ended.', 'info', at(1))
  await mount({ logs: api })
  vi.useFakeTimers()
  try {
    const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms))
    await act(async () => query('nav a[href="#logs"]').click())
    await pass(100)
    // The start of Skyrim is older than the first line here, so it waits for those between.
    expect(lines()).toHaveLength(1001)
    expect(lines()[0]).toBe('line 200')
    await act(async () => button('Show earlier')!.click())
    await pass(100)
    expect(lines()).toHaveLength(1202)
    expect(lines()[0]).toBe('Started Skyrim.Winter')
    expect(button('Show earlier')).toBeUndefined()
    put('skse', 'one more')
    await pass(2100)
    expect(lines().at(-1)).toBe('one more')
    expect(lines()).toHaveLength(1203)
    // Nothing reads files once the page is closed.
    await act(async () => query('nav a[href="#mods"]').click())
    await pass(100)
    looked = []
    await pass(5000)
    expect(looked).toEqual([])
  } finally {
    vi.useRealTimers()
  }
})

test('a report shows every part, and only has what the person leaves in', async () => {
  const rows = [await add('Oak', 1), await add('Snow', 2)]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  let refused = true
  const ask = (async (type: string, more: object) => {
    if (type === 'saveReport' && refused) throw { code: 'IO', message: 'The disk is full.' }
    return bridge({ request: { type, ...more } })
  }) as typeof desk.ask
  await mount({ logs: api, desk: { ...desk, ask } })
  await visit('logs')
  await press('Save report')
  await wait(200)
  const heads = () => [...document.querySelectorAll('.texts h3')].map((el) => el.textContent)
  expect(heads().slice(0, 2)).toEqual(['Summary', 'Mods'])
  expect(text('.texts')).toContain('on  Oak 1.0')
  await press('Mods')
  expect(heads()).not.toContain('Mods')
  expect(text('.texts')).not.toContain('on  Oak 1.0')
  await press('Save as')
  await wait(100)
  expect(text('dialog [role=alert]')).toBe('The disk is full.')
  refused = false
  await press('Save as')
  await wait(100)
  const zip = readFileSync(join(app.dir, 'picked'), 'latin1')
  expect(zip).toContain('summary.txt')
  expect(zip).not.toContain('mods.txt')
  // Atrium cannot tell whether the dialog of the system was closed, so the window stays.
  await press('Done')
  expect(document.querySelector('dialog')).toBeNull()
})

test('a page that cannot be drawn says so, and the others still work', async () => {
  let broken = true
  const report = console.error
  console.error = () => {}
  const odd = { entries: [{} as FileEntry], cursor: {} }
  const logs = {
    ...api,
    files: async (...from: Parameters<typeof files>) => (broken ? odd : files(...from)),
  }
  await mount({ logs })
  await visit('logs')
  await wait(300)
  expect(text('main')).toContain('Something on this page went wrong.')
  await visit('profiles')
  expect(text('main')).toContain('New profile')
  broken = false
  await visit('logs')
  await wait(300)
  console.error = report
  expect(text('main')).not.toContain('went wrong')
})

test('only the words of Atrium itself reach the user', () => {
  expect(failure(new Error('This picture is larger than 20 MB.')).message).toContain('20 MB')
  expect(failure({ code: 'BUSY', message: 'Try again shortly.' }).message).toContain('shortly')
  expect(failure(new TypeError('t is not iterable')).message).toContain('Something in Atrium')
})
