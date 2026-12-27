import { act, useState } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { Organizer, type Tab } from '../features/Organizer'
import { queued } from '../queue'
import type { Draft, PreviewApi, PreviewFile, Report } from '../preview'
import type { Policy, Profile, Variant } from '../types'
import { resultOf } from './bridge'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const variants = ['Stone', 'Snow', 'Moss', 'Sky'].map((name): Variant => ({
  id: name,
  modId: 'mod-' + name,
  name,
  author: '',
  version: '1.0',
  category: 'Textures',
  archive: null,
}))
// Owners are listed in mod order, with the content each one provides.
const file = (
  path: string,
  owners: Record<string, string>,
  winnerId = Object.keys(owners).at(-1)!,
): PreviewFile => ({
  key: path.toLowerCase(),
  path,
  providers: Object.entries(owners).map(([variantId, digest]) => ({
    variantId,
    path,
    digest,
    bytes: 1,
  })),
  winnerId,
  reason: 'priority',
  operation: null,
  beforeDigest: null,
})
const files = [
  file('textures/snow.dds', { Stone: 'a', Snow: 'b' }),
  file('textures/rock.dds', { Stone: 'a', Snow: 'b' }, 'Stone'),
  file('textures/moss.dds', { Stone: 'a', Moss: 'b' }),
  file('textures/same.dds', { Stone: 'a', Sky: 'a' }),
  file('textures/deep.dds', { Snow: 'c', Moss: 'b', Sky: 'a' }),
  file('Stone.ESP', { Sky: 'a', Stone: 'a' }),
  file('Sky.esl', { Sky: 'a' }),
  file('docs/nested.esp', { Stone: 'a' }),
  file('Sky.bsa', { Sky: 'a' }),
  file('textures/nested.bsa', { Sky: 'a' }),
]
const saved: Profile = {
  id: 'default',
  name: 'Default',
  revision: 1,
  rows: variants.map((v) => ({ variantId: v.id, enabled: true })),
  policy: { rules: [], overrides: {} },
}

const result = resultOf({ files, variants })
let reads: typeof result.api
let root: Root
let requests: {
  draft: Draft | null
  resolve: (report: Report) => void
  reject: (error: unknown) => void
}[]
let policies: Policy[]
let wentTo: string
const api: PreviewApi = {
  inspect: ({ draft }) =>
    new Promise((resolve, reject) => requests.push({ draft, resolve, reject })),
  compare: async () => null,
  files: (id, query) => reads.files(id, query),
  related: (id, variantId) => reads.related(id, variantId),
}
const profiles = [saved, { ...saved, id: 'other', name: 'Other' }]
function Page() {
  const [id, setId] = useState(saved.id)
  const [draft, setDraft] = useState<Draft | null>(null)
  const [tab, setTab] = useState<Tab>('plugins')
  const { rows, policy } = draft ?? saved
  return (
    <Organizer
      profile={profiles.find((p) => p.id === id)!}
      profiles={profiles}
      draft={draft}
      variants={variants}
      api={api}
      deployment={{
        status: 'Not deployed',
        open: () => {
          wentTo = 'deployment'
        },
      }}
      downloads="The library"
      tab={tab}
      setTab={setTab}
      choose={setId}
      reload={() => {}}
      goToConflicts={() => {
        wentTo = 'conflicts'
      }}
      changeRows={(next) => setDraft({ rows: next, policy })}
      changePolicy={(next) => {
        policies.push(next)
        setDraft({ rows, policy: next })
      }}
    />
  )
}
async function mount() {
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  await act(async () => root.render(<Page />))
}
beforeEach(async () => {
  reads = result.api
  requests = []
  policies = []
  wentTo = ''
  await mount()
})
afterEach(async () => {
  await act(async () => root.unmount())
})
async function answer(i: number, more: Partial<Report> = {}) {
  const report = {
    order: saved.rows,
    cycle: [],
    analysis: { ...result.summary, id: i },
    folder: null,
    revision: 1,
    ...more,
  }
  await act(async () => requests[i].resolve(report))
}
function query<T extends HTMLElement = HTMLElement>(css: string): T {
  const el = document.querySelector<T>(css)
  if (!el) throw Error('Missing ' + css + ' in ' + document.body.textContent)
  return el
}
async function click(label: string) {
  const found = Array.from(document.querySelectorAll<HTMLElement>('button, input')).find(
    (b) => b.getAttribute('aria-label') === label || b.textContent?.trim() === label,
  )
  if (!found) throw Error('Missing button ' + label + ' in ' + document.body.textContent)
  await act(async () => found.click())
}
const row = (name: string) => query(`[aria-label="Enable ${name}"]`).closest('tr')!
const conflicts = (name: string) => row(name).querySelector('.conflicts-col')!.textContent!.trim()
const marks = () => ['Stone', 'Snow', 'Moss', 'Sky'].map((name) => row(name).className.trim())
const note = () => query('.mo-mods .mo-note').textContent
const view = () => query('.mo-view').textContent
const listed = () =>
  Array.from(document.querySelectorAll('.mo-list tbody tr'), (tr) =>
    Array.from(tr.children, (td) => td.textContent).join(' from '),
  )

test('selecting a mod marks what it overwrites and what overwrites it', async () => {
  await answer(0)
  expect(['Stone', 'Snow', 'Moss', 'Sky'].map(conflicts)).toEqual([
    '1 won 2 lost',
    '1 won 2 lost',
    '1 won 1 lost',
    '1 won',
  ])
  await click('Stone')
  expect(note()).toBe('Stone · overwrites 1, overwritten by 2')
  // Sky ships the same bytes as Stone, so the two never conflict.
  expect(['Snow', 'Moss', 'Sky'].map(conflicts)).toEqual(['Both ways', 'Overwrites', '1 won'])
  expect(marks()).toEqual(['selected', 'both', 'overwrites', ''])
  // Stone comes first but was chosen for rock.dds, so it also overwrites Snow.
  await click('Snow')
  expect(note()).toBe('Snow · overwrites 1, overwritten by 3')
  expect(marks()).toEqual(['both', 'selected', 'overwrites', 'overwrites'])
  // Moss only meets Snow in deep.dds. It beats Snow there even though Sky wins the file.
  await click('Moss')
  expect(note()).toBe('Moss · overwrites 2, overwritten by 1')
  expect(marks()).toEqual(['overwritten', 'overwritten', 'selected', 'overwrites'])
  // Using a row's own controls leaves the selection alone.
  await click('Enable Sky')
  await click('Move down Stone')
  expect(note()).toContain('Moss ·')
  await click('Enable Moss')
  expect(note()).toBe('Moss is disabled, so its files are not used.')
  await click('Moss')
  expect(note()).toBe('Select a mod to see what it overwrites and what overwrites it.')
})

test('the note and marks wait for a newly selected mod and never show another one', async () => {
  const waiting: (() => void)[] = []
  reads = {
    ...result.api,
    related: async (id, variantId) => {
      await new Promise<void>((resolve) => waiting.push(resolve))
      return result.api.related(id, variantId)
    },
  }
  await answer(0)
  await click('Stone')
  expect(note()).toBe('Stone')
  await act(async () => waiting[0]())
  expect(note()).toBe('Stone · overwrites 1, overwritten by 2')
  await click('Snow')
  await click('Moss')
  expect(marks()).toEqual(['', '', 'selected', ''])
  await act(async () => waiting[2]())
  await act(async () => waiting[1]())
  expect(note()).toBe('Moss · overwrites 2, overwritten by 1')
  // A change keeps the last answer on screen until the next one is here.
  await click('Move down Stone')
  await answer(1)
  expect(note()).toBe('Moss · overwrites 2, overwritten by 1')
  expect(waiting).toHaveLength(4)
})

test('a list that goes out of date during a new check is not an error', async () => {
  const stale = { code: 'STALE_PREVIEW', message: 'This file list is out of date.' }
  reads = { ...result.api, related: () => Promise.reject(stale) }
  await answer(0)
  await click('Enable Sky')
  await click('Stone')
  expect(document.querySelector('[role=alert]')).toBeNull()
  reads = result.api
  await answer(1)
  expect(document.querySelector('[role=alert]')).toBeNull()
  expect(note()).toBe('Stone · overwrites 1, overwritten by 2')
  // Without a new check on its way, the page offers to run one.
  reads = { ...result.api, related: () => Promise.reject(stale) }
  await click('Snow')
  expect(query('[role=alert]').textContent).toContain('This file list is out of date.')
  await click('Retry')
  expect(requests).toHaveLength(3)
})

test('plugins and archives list only what the game loads from the top of Data', async () => {
  expect(view()).toBe('Resolving file priority…')
  await answer(0)
  expect(listed()).toEqual(['Stone.ESP from Stone', 'Sky.esl from Sky'])
  expect(query('[role=region]').getAttribute('aria-label')).toBe('Plugins')
  const filter = query<HTMLInputElement>('.mo-list input')
  const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!
  await act(async () => {
    value.set!.call(filter, 'SKY')
    filter.dispatchEvent(new Event('input', { bubbles: true }))
  })
  expect(listed()).toEqual(['Sky.esl from Sky'])
  expect(query('.mo-list .count').textContent).toBe('1 of 2')
  await click('Archives')
  expect(listed()).toEqual(['Sky.bsa from Sky'])
  await click('Downloads')
  expect(view()).toBe('The library')
})

test('checks one draft at a time, skips replaced drafts and ignores outdated results', async () => {
  await click('Enable Snow')
  await click('Enable Moss')
  expect(requests).toHaveLength(1)
  await answer(0)
  expect(view()).toBe('Resolving file priority…')
  expect(requests.map((r) => r.draft?.rows.map((x) => x.enabled))).toEqual([
    undefined,
    [true, false, false, true],
  ])
  await answer(1)
  await click('Data')
  await act(async () => query('[role=option]:nth-child(2)').click())
  // A choice made while the list is out of date could name a disabled version.
  await click('Enable Snow')
  expect(query('.mo-view').getAttribute('aria-busy')).toBe('true')
  await click('Use this file from Snow 1.0')
  expect(policies).toEqual([])
  await answer(2)
  await click('Use this file from Snow 1.0')
  expect(policies).toEqual([{ rules: [], overrides: { 'textures/rock.dds': 'Snow' } }])
})

test('explains errors and rule loops without claiming anything about conflicts', async () => {
  await click('Stone')
  const unknown = 'Select a mod to see what it overwrites and what overwrites it.'
  expect(note()).toBe(unknown)
  await act(async () => requests[0].reject({ message: 'The library is unavailable.' }))
  expect(query('[role=alert]').textContent).toContain('The library is unavailable.')
  expect(note()).toBe(unknown)
  await click('Retry')
  expect(document.querySelector('[role=alert]')).toBeNull()
  await answer(1, { analysis: null, cycle: ['Stone', 'Snow', 'Stone'] })
  expect(query('[role=alert]').textContent).toContain('Stone → Snow → Stone')
  expect(note()).toBe(unknown)
  await click('Edit rules')
  expect(wentTo).toBe('conflicts')
})

test('another profile starts without the old results', async () => {
  await answer(0)
  expect(conflicts('Sky')).toBe('1 won')
  const picker = query<HTMLSelectElement>('[aria-label=Profile]')
  await act(async () => {
    picker.value = 'other'
    picker.dispatchEvent(new Event('change', { bubbles: true }))
  })
  expect(conflicts('Sky')).toBe('')
  expect(view()).toBe('Resolving file priority…')
  await answer(1)
  expect(conflicts('Sky')).toBe('1 won')
})

test('Add mods moves to Downloads, Deploy opens deployment and a dragged width is kept', async () => {
  await click('Add mods')
  await act(async () => new Promise(requestAnimationFrame))
  expect(document.activeElement!.textContent).toBe('Downloads')
  expect(view()).toBe('The library')
  expect(query('.mo-deploy').textContent).toContain('Not deployed')
  await click('Deploy…')
  expect(wentTo).toBe('deployment')
  query('.mo-mods').style.width = '555px'
  await act(async () => root.unmount())
  await mount()
  expect(query('.mo-mods').style.width).toBe('555px')
})

test('a row moved by keyboard scrolls into view', async () => {
  const scrolled: Element[] = []
  // jsdom has no layout, so it does not implement scrolling.
  Element.prototype.scrollIntoView = function () {
    scrolled.push(this)
  }
  const event = new KeyboardEvent('keydown', { key: 'ArrowDown', altKey: true, bubbles: true })
  await act(async () => {
    query('[aria-label="Move Stone"]').dispatchEvent(event)
    await new Promise(requestAnimationFrame)
  })
  expect(scrolled).toEqual([row('Stone')])
  expect(row('Stone').rowIndex).toBe(2)
})

test('library calls run one at a time and continue after a failure', async () => {
  const log: string[] = []
  const call = (name: string, fails = false) =>
    queued(async () => {
      log.push(name + ' starts')
      await Promise.resolve()
      log.push(name + ' ends')
      if (fails) throw Error(name)
      return name
    })
  const results = await Promise.allSettled([call('first', true), call('second')])
  expect(log).toEqual(['first starts', 'first ends', 'second starts', 'second ends'])
  expect(results.map((r) => r.status)).toEqual(['rejected', 'fulfilled'])
})
