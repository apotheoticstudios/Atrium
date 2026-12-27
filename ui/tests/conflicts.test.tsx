import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { ConflictExplorer } from '../features/ConflictExplorer'
import type { ExplorerProps, FileQuery, PreviewFile, Provider } from '../preview'
import type { Variant } from '../types'
import { resultOf } from './bridge'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })

const variant = (id: string, name: string): Variant => ({
  id,
  modId: 'mod-' + id,
  name,
  author: name + ' author',
  version: '1.0',
  category: 'Textures',
  archive: null,
})
const variants = [variant('oak', 'Oak'), variant('snow', 'Snow'), variant('moss', 'Moss')]
const from = (variantId: string, path: string, digest: string): Provider => ({
  variantId,
  path,
  digest: digest.repeat(64),
  bytes: 2048,
})
const file = (path: string, providers: Provider[], more: Partial<PreviewFile> = {}) => ({
  key: path.toLowerCase(),
  path,
  providers,
  winnerId: providers.at(-1)!.variantId,
  reason: providers.length > 1 ? ('priority' as const) : ('single' as const),
  operation: null,
  beforeDigest: null,
  ...more,
})
const STONE = 'Textures/STONE.dds'
const stone = (more: Partial<PreviewFile> = {}) =>
  file(STONE, [from('oak', 'textures/stone.dds', 'a'), from('snow', STONE, 'b')], more)
const tree = (more: Partial<PreviewFile> = {}) =>
  file('meshes/oak.nif', [from('oak', 'meshes/oak.nif', 'c')], more)
const bark = (more: Partial<PreviewFile> = {}) =>
  file(
    'textures/bark.dds',
    [
      from('oak', 'textures/bark.dds', 'd'),
      from('snow', 'textures/bark.dds', 'd'),
      from('moss', 'textures/bark.dds', 'd'),
    ],
    more,
  )
const demo = () => [tree(), bark(), stone()]

let root: Root
let props: ExplorerProps
let calls: [string, string | null][]
async function show(next: Partial<ExplorerProps> = {}) {
  props = { ...props, ...next }
  await act(async () => root.render(<ConflictExplorer {...props} />))
}
const showFiles = (files: PreviewFile[], blockers?: Parameters<typeof resultOf>[0]['blockers']) =>
  show(resultOf({ files, blockers, variants }))
beforeEach(() => {
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  calls = []
  props = {
    ...resultOf({ files: demo(), variants }),
    variants,
    comparing: false,
    onOverride: (key, id) => calls.push([key, id]),
    onError: (e) => {
      throw e
    },
  }
})
afterEach(async () => {
  await act(async () => root.unmount())
})
function query<T extends HTMLElement = HTMLElement>(css: string): T {
  const el = document.querySelector<T>(css)
  if (!el) throw Error('Missing ' + css + ' in ' + document.body.textContent)
  return el
}
const options = () => Array.from(document.querySelectorAll<HTMLElement>('[role=option]'))
const names = () => options().map((o) => o.querySelector('b')!.textContent)
const details = () => query('.cx-details')
const count = () => query('[role=status]').textContent
function button(label: string) {
  const found = Array.from(document.querySelectorAll('button')).find(
    (b) => b.getAttribute('aria-label') === label || b.textContent?.trim() === label,
  )
  if (!found) throw Error('Missing button ' + label + ' in ' + document.body.textContent)
  return found
}
// Focus first, as a real click or key press would.
async function click(label: string) {
  await act(async () => {
    button(label).focus()
    button(label).click()
  })
}
async function open(name: string) {
  await act(async () => options()[names().indexOf(name)].click())
}
async function search(value: string) {
  const el = query<HTMLInputElement>('input[type=search]')
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(el, value)
    el.dispatchEvent(new Event('input', { bubbles: true }))
  })
}
async function press(key: string, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })
  await act(async () => {
    query('[role=listbox]').dispatchEvent(event)
  })
  return event
}
const current = () => query('[role=option][aria-selected=true] b').textContent

test('lists every winner, including single and identical files, and explains each one', async () => {
  await show()
  expect(names()).toEqual(['oak.nif', 'bark.dds', 'STONE.dds'])
  expect(options().map((o) => o.querySelector('.cx-winner')!.textContent)).toEqual([
    'Oak 1.0 Only source',
    'Moss 1.0 Identical in 3 mods',
    'Snow 1.0 Wins over Oak 1.0',
  ])
  expect(count()).toBe('3 files')
  expect(details().textContent).toContain('Oak 1.0 wins. No other enabled mod provides this file.')
  expect(details().querySelector('button')).toBeNull()
  await open('bark.dds')
  expect(details().textContent).toContain(
    'after the other 2 mods in the mod order, and later mods win',
  )
  expect(details().textContent).toContain('All 3 copies are identical')
  await open('STONE.dds')
  expect(details().querySelector('code')!.textContent).toBe(STONE)
  const providers = Array.from(details().querySelectorAll('li'), (li) => li.textContent)
  expect(providers).toHaveLength(2)
  expect(providers[0]).toMatch(/^1Oak 1\.0Oak author · 2\.0 KiB · Different content/)
  expect(providers[0]).toContain('Packed as textures/stone.dds')
  expect(providers[1]).toMatch(/^2Snow 1\.0.*Winner$/)
})

test('a chosen winner is a request until props change, then reverts to the mod order', async () => {
  await show()
  await open('STONE.dds')
  await click('Winner: Snow 1.0')
  expect(calls).toEqual([])
  await click('Use this file from Oak 1.0')
  expect(calls).toEqual([['textures/stone.dds', 'oak']])
  expect(details().textContent).toContain('Snow 1.0 wins.')
  await showFiles([tree(), bark(), stone({ winnerId: 'oak', reason: 'override' })])
  expect(details().textContent).toContain(
    'Oak 1.0 wins. You chose it for this file. The mod order would use Snow 1.0.',
  )
  expect(document.activeElement).toBe(button('Winner: Oak 1.0'))
  expect(options()[2].textContent).toContain('Your choice over Snow 1.0')
  await click('Use mod order')
  expect(calls.at(-1)).toEqual(['textures/stone.dds', null])
  expect(document.activeElement).toBe(details())
})

test('an override that matches the mod order, or has one provider left, can still be cleared', async () => {
  await showFiles([stone({ reason: 'override' }), tree({ reason: 'override' })])
  expect(details().textContent).toContain('The mod order gives the same result.')
  await click('Use mod order')
  await open('oak.nif')
  expect(options()[1].textContent).toContain('Your choice')
  await click('Use mod order')
  expect(calls).toEqual([
    ['textures/stone.dds', null],
    ['meshes/oak.nif', null],
  ])
})

test('search covers paths in either slash style and losing mods, then clears', async () => {
  await show()
  await search('  TEXTURES\\stone ')
  expect(names()).toEqual(['STONE.dds'])
  expect(count()).toBe('1 of 3 files')
  await search('snow')
  expect(names()).toEqual(['bark.dds', 'STONE.dds'])
  await search('zzz')
  expect(document.body.textContent).toContain('No path or mod name contains “zzz”.')
  await click('Show all files')
  expect(names()).toHaveLength(3)
  expect(document.activeElement).toBe(query('input[type=search]'))
})

test('filters carry counts, combine with search and explain an empty result', async () => {
  await show()
  const filters = () =>
    Array.from(document.querySelectorAll('[aria-label="Filter by source"] button'), (b) =>
      b.textContent!.trim(),
    )
  expect(filters()).toEqual([
    'All files 3',
    'Conflicts 1',
    'Identical 1',
    'Single source 1',
    'Your choices 0',
  ])
  await click('Conflicts 1')
  expect(button('Conflicts 1').getAttribute('aria-pressed')).toBe('true')
  expect(names()).toEqual(['STONE.dds'])
  await search('bark')
  expect(document.body.textContent).toContain('contains “bark” with these filters')
  await click('Clear')
  await click('Identical 1')
  expect(names()).toEqual(['bark.dds'])
  await click('Your choices 0')
  expect(document.body.textContent).toContain('Every file follows the mod order.')
})

test('comparison shows results, hashes and blockers without claiming anything was applied', async () => {
  const before = 'f'.repeat(64)
  const files = [
    tree({ operation: 'add' }),
    bark({ operation: 'unchanged', beforeDigest: 'd'.repeat(64) }),
    stone({ operation: 'replace', beforeDigest: before }),
    file('notes.txt', [from('oak', 'notes.txt', 'e')], { operation: 'blocked' }),
    file('late.txt', [from('oak', 'late.txt', 'e')]),
  ]
  const blockers = [
    { code: 'LINKED_PARENT', path: 'Notes.TXT', message: 'This path is a link.' },
    { code: 'ORDER_CYCLE', path: '', message: 'Oak and Snow must each load last.' },
  ]
  await showFiles(files, blockers)
  expect(document.querySelector('.cx-operation')).toBeNull()
  expect(document.querySelector('.cx-result')).toBeNull()
  await show({ comparing: true })
  expect(options().map((o) => o.querySelector('.cx-operation')!.textContent!.trim())).toEqual([
    'Add',
    'Unchanged',
    'Replace',
    'Blocked',
    'Not compared',
  ])
  expect(details().querySelector('dl')!.textContent).toBe('In folderNo fileWinner' + 'c'.repeat(64))
  await click('Changes 2')
  expect(names()).toEqual(['oak.nif', 'STONE.dds'])
  await open('STONE.dds')
  expect(details().querySelector('dl')!.textContent).toBe(
    'In folder' + before + 'Winner' + 'b'.repeat(64),
  )
  await click('Use this file from Oak 1.0')
  expect(calls).toEqual([['textures/stone.dds', 'oak']])
  await click('Identical 1')
  expect(document.body.textContent).toContain('No file matches both filters.')
  // The blocked file is filtered out here, so showing it has to widen the view.
  await click('Show file Notes.TXT')
  expect(current()).toBe('notes.txt')
  expect(document.activeElement).toBe(details())
  expect(details().textContent).toContain('This path is a link.')
  expect(details().textContent).toContain('In folderNot available')
  expect(details().textContent).not.toContain('Oak and Snow must')
  expect(query('.cx-blockers').textContent).toContain('2 blockers')
  expect(document.querySelectorAll('.cx-blockers button')).toHaveLength(1)
  expect(document.body.textContent).toContain('Atrium has not changed any files.')
  expect(document.body.textContent).not.toMatch(/\b(applied|deployed|was replaced|was added)\b/i)
  await click('Changes 2')
  await show({ comparing: false })
  expect(names()).toHaveLength(5)
})

test('long blocker lists stay short until asked', async () => {
  const blockers = Array.from({ length: 60 }, (_, i) => ({
    code: 'UNSAFE',
    path: 'missing/' + i,
    message: 'Unsafe path',
  }))
  await showFiles(demo(), blockers)
  expect(document.querySelectorAll('.cx-blockers li')).toHaveLength(5)
  await click('Show more (55 left)')
  expect(document.querySelectorAll('.cx-blockers li')).toHaveLength(55)
})

test('selection follows its file across refreshes and filters', async () => {
  await show()
  await open('bark.dds')
  await showFiles([stone(), bark(), tree()])
  expect(current()).toBe('bark.dds')
  await showFiles([stone(), tree()])
  expect(current()).toBe('STONE.dds')
  await showFiles(demo())
  expect(current()).toBe('bark.dds')

  const chosen = [tree(), bark(), stone({ winnerId: 'oak', reason: 'override' })]
  await showFiles(chosen)
  await click('Your choices 1')
  // Nothing was picked in this filter, so the details still show the earlier file.
  expect(details().textContent).toContain('outside the current filters')
  await open('STONE.dds')
  await click('Use mod order')
  await showFiles(demo())
  expect(options()).toHaveLength(0)
  expect(details().textContent).toContain(STONE)
  expect(document.activeElement).toBe(details())
  await act(async () => details().querySelector<HTMLButtonElement>('.cx-note button')!.click())
  expect(current()).toBe('STONE.dds')
})

test('acting on the default selection keeps that file open when it leaves the filter', async () => {
  const files = [
    stone({ winnerId: 'oak', reason: 'override' }),
    bark({ winnerId: 'oak', reason: 'override' }),
  ]
  await showFiles(files)
  await click('Your choices 2')
  await click('Use mod order')
  await showFiles([stone(), files[1]])
  expect(names()).toEqual(['bark.dds'])
  expect(details().querySelector('h2')!.textContent).toBe('STONE.dds')
})

test('keyboard browsing works through thousands of files while rendering a few', async () => {
  const files = Array.from({ length: 5000 }, (_, i) =>
    file(`meshes/${i}.nif`, [from('oak', `meshes/${i}.nif`, 'a')]),
  )
  await showFiles(files)
  const list = query('[role=listbox]')
  const active = () => document.getElementById(list.getAttribute('aria-activedescendant')!)
  expect(list.tabIndex).toBe(0)
  expect(options().length).toBeLessThan(60)
  await press('ArrowDown')
  expect(active()).toBe(query('[aria-selected=true]'))
  expect(current()).toBe('1.nif')
  await press('PageDown')
  expect(current()).toBe('11.nif')
  expect((await press('End')).defaultPrevented).toBe(true)
  expect(current()).toBe('4999.nif')
  expect(active()!.getAttribute('aria-posinset')).toBe('5000')
  expect(options().length).toBeLessThan(60)
  await press('ArrowDown')
  expect(current()).toBe('4999.nif')
  expect((await press('ArrowUp', { altKey: true })).defaultPrevented).toBe(false)
  // Wheel scrolling moves the window without touching the selection.
  await act(async () => {
    list.scrollTop = 52 * 2000
    list.dispatchEvent(new Event('scroll', { bubbles: true }))
  })
  expect(names()).toContain('2000.nif')
  expect(list.getAttribute('aria-activedescendant')).toBeNull()
  expect(details().textContent).toContain('meshes/4999.nif')
  // A refresh that shrinks the list still leaves rows on screen.
  await showFiles(files.slice(0, 30))
  expect(names()).toContain('29.nif')
  await press('Home')
  expect(current()).toBe('0.nif')
})

// Holds back what the backend says until the test lets one answer through.
function slowly({ summary, api }: ReturnType<typeof resultOf>) {
  const asked: FileQuery[] = []
  const waiting: ((fail?: unknown) => void)[] = []
  const files: ExplorerProps['api']['files'] = async (id, question) => {
    asked.push(question)
    const fail = await new Promise<unknown>((resolve) => waiting.push(resolve))
    if (fail) throw fail
    return api.files(id, question)
  }
  const answer = (fail?: unknown) => act(async () => waiting.shift()!(fail))
  return { props: { summary, api: { files } }, asked, waiting, answer }
}
const many = (count: number) =>
  Array.from({ length: count }, (_, i) => {
    const path = `meshes/${String(i).padStart(4, '0')}.nif`
    return file(path, [from('oak', path, 'a'), from('snow', path, 'b')])
  })

test('asks for rows only when they are needed, one question at a time', async () => {
  const { props, asked, waiting, answer } = slowly(resultOf({ files: many(5000), variants }))
  await show(props)
  expect(document.querySelector('.cx-panes')).toBeNull()
  await answer()
  for (let i = 0; i < 20; i++) await press('ArrowDown')
  expect(current()).toBe('0020.nif')
  expect(asked).toHaveLength(1)

  // Far rows are empty until they arrive. The details keep the last file until then.
  await press('End')
  const loading = () => options().filter((o) => o.getAttribute('aria-label') === 'Loading…')
  expect(loading()).toHaveLength(options().length)
  expect(query('[aria-selected=true]').getAttribute('aria-posinset')).toBe('5000')
  expect(details().textContent).toContain('meshes/0020.nif')
  await answer()
  expect(loading()).toHaveLength(0)
  expect(current()).toBe('4999.nif')
  expect(details().textContent).toContain('meshes/4999.nif')
  expect(asked).toHaveLength(2)

  // Keys pressed during a question do not start more, and its answer is still used.
  await press('Home')
  for (let i = 0; i < 5; i++) await press('ArrowDown')
  expect(asked).toHaveLength(3)
  await answer()
  expect(current()).toBe('0005.nif')
  expect(details().textContent).toContain('meshes/4999.nif')
  await answer()
  expect(details().textContent).toContain('meshes/0005.nif')
  expect(asked).toHaveLength(4)
  expect(waiting).toHaveLength(0)
})

test('rows from before a change stay visible, but nothing can be chosen from them', async () => {
  await show()
  await open('STONE.dds')
  const next = slowly(resultOf({ files: [stone(), tree()], variants }))
  await show(next.props)
  expect(names()).toHaveLength(3)
  await click('Use this file from Oak 1.0')
  expect(calls).toEqual([])
  await next.answer()
  expect(names()).toEqual(['STONE.dds', 'oak.nif'])
  expect(current()).toBe('STONE.dds')
  await click('Use this file from Oak 1.0')
  expect(calls).toEqual([['textures/stone.dds', 'oak']])
})

test('reports a failed question, unless a newer result has replaced it', async () => {
  const failed: unknown[] = []
  const onError = (e: unknown) => failed.push(e)
  const first = slowly(resultOf({ files: demo(), variants }))
  await show({ ...first.props, onError })
  await show(resultOf({ files: [tree()], variants }))
  await first.answer({ code: 'STALE_PREVIEW' })
  expect(failed).toEqual([])
  expect(names()).toEqual(['oak.nif'])

  const second = slowly(resultOf({ files: demo(), variants }))
  await show(second.props)
  await second.answer({ code: 'WORKER_ERROR' })
  expect(failed).toEqual([{ code: 'WORKER_ERROR' }])
  // It does not repeat a failed question by itself.
  expect(second.asked).toHaveLength(1)
  await search('bark')
  await second.answer()
  expect(names()).toEqual(['bark.dds'])
})

test('handles missing versions, top level files and very long paths', async () => {
  const long = 'textures/' + 'deeply-nested-folder/'.repeat(20) + 'stone.dds'
  await show({ variants: [] })
  await showFiles([
    file('readme.txt', [from('removed', 'readme.txt', 'a')]),
    file(long, [from('oak', long, 'a')]),
  ])
  expect(options()[0].textContent).toContain('Top level')
  expect(details().textContent).toContain('Unknown mod removed wins.')
  await open('stone.dds')
  expect(details().querySelector('code')!.textContent).toBe(long)
})

test('an empty profile says what to do next and still reports blockers', async () => {
  await showFiles([], [{ code: 'NO_TARGET', path: '', message: 'Folder missing.' }])
  expect(document.body.textContent).toContain('Enable a mod in this profile’s mod list.')
  expect(query('.cx-blockers').textContent).toContain('Folder missing.')
  expect(document.querySelector('input, [role=listbox]')).toBeNull()
})
