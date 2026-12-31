import { mkdirSync, mkdtempSync, realpathSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach } from 'vitest'
import { App, type AppProps } from '../App'
import type { DeploymentApi } from '../deployment'
import { BESIDE, type LauncherApi, type LaunchState } from '../launcher'
import type { LogsApi } from '../logs'
import type { Page } from '../features/Sidebar'
import type { ProblemsApi } from '../problems'
import type { Desk } from '../requests'
import type { Dispatch, DropResult, LibraryApi, NexusSource, Offer } from '../types'
import { bridge as ask, previewOf } from './bridge'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
// What jsdom does not have.
HTMLDialogElement.prototype.showModal = function () {
  this.open = true
}
HTMLDialogElement.prototype.close = function () {
  this.open = false
}
/** All that is there is on the screen. */
globalThis.IntersectionObserver ??= class {
  constructor(private seen: (all: { isIntersecting: boolean }[]) => void) {}
  observe() {
    this.seen([{ isIntersecting: true }])
  }
  disconnect() {}
} as never
// Newer versions of Node have an empty one of their own, which hides the one of jsdom.
Object.defineProperty(globalThis, 'localStorage', {
  configurable: true,
  value: (globalThis as unknown as { jsdom: { window: Window } }).jsdom.window.localStorage,
})
globalThis.CSS ??= { escape: (text: string) => text.replace(/["\\]/g, '\\$&') } as typeof CSS

/** The whole app on a real library in a temporary folder. */
export const app = {
  dir: '',
  /** Whether it has the tools that came with Atrium. */
  own: false,
  guard: undefined as ((close: () => void) => boolean) | undefined,
  drop: (_: DropResult) => {},
}
let root: Root | undefined
/** What the test waits for, and whether it is over. */
let pause = Promise.resolve()
let over = false
export const bridge = (request: unknown) => ask(request, app.dir, 'library')
export const dispatch: Dispatch = async (action) => bridge(action)
export const load = () => dispatch({ type: 'load' })
export const profile = async (id = 'default') =>
  (await load()).profiles.find((p) => p.id === id || p.name === id)!

/** A ZIP that the bridge makes: it has only pine.txt, with this number in it. */
export const offerOf = (token: number, filename = `Pines v${token}.0.zip`): Offer => ({
  token,
  filename,
  bytes: 100,
})
export const library: LibraryApi = {
  choose: async () => [offerOf(1)],
  drop: async (listener) => {
    app.drop = listener
    return () => {}
  },
  progress: async () => () => {},
  prepare: async () => {},
  importZip: async (fixture, details, _, nexus) => bridge({ fixture, details, nexus }),
  installer: async () => null,
  pages: async () => Promise.reject(Error('no installer')),
  image: async () => Promise.reject(Error('no installer')),
  closeInstaller: async () => {},
  cancel: async () => {},
  files: async (inspect) => bridge({ inspect }),
  remove: async (remove) => bridge({ remove }),
  open: async () => {},
  reinstall: async (id) => {
    const { variants } = await load()
    const { filename, bytes } = variants.find((v) => v.id === id)!.archive!
    // The bridge names its ZIPs after their number.
    return { ...offerOf(Number(/\d+/.exec(filename)![0]), filename), bytes }
  },
}
const send = async (deployment: unknown) => bridge({ deployment })
export const deployment: DeploymentApi = {
  status: () => send({ type: 'status' }),
  choose: () => send({ type: 'choose' }),
  preview: (target) => send({ type: 'preview', target }),
  apply: (id) => send({ type: 'apply', id }),
  resolve: (id, path, action) => send({ type: 'resolve', id, path, action }),
  recover: (id) => send({ type: 'recover', id }),
  forget: () => send({ type: 'forget' }),
  progress: async () => () => {},
  cancel: async () => {},
}
/** Atrium adds its own tools by itself, so most tests do not have them. */
export const launcher: LauncherApi = async (target, action) => {
  const state = bridge({ target, launcher: action }) as LaunchState | null
  if (app.own || !state) return state
  return { ...state, offers: state.offers?.filter(({ kind }) => !(kind in BESIDE)) }
}

const answer = async (request: unknown) => bridge({ request })
let held: { type: string; end: Promise<void> } | undefined
/** Keeps back the answers to these requests until the function that it returns is called. A slow
 * computer could otherwise miss what the page shows in between. */
export function hold(type: string) {
  let go = () => {}
  held = { type, end: new Promise((resolve) => (go = resolve)) }
  return () => go()
}
/** The bridge answers every dialog of the system with the folder or file `picked`. */
export const desk: Desk = {
  ask: async (type, more) => {
    const found = bridge({ request: { type, ...more } })
    if (type === held?.type) await held.end
    return found
  },
  progress: async () => () => {},
  cancel: async () => {},
  runs: async () => () => {},
  edited: async () => () => {},
  inbox: async () => ({ repository: null, problem: null }),
  release: async () => {},
  saves: async (_, target) => bridge({ saves: target }),
  backups: async () => [],
  restore: async () => {},
  find: async () => false,
}
export const problems: ProblemsApi = {
  list: (target) => answer({ type: 'problems', target }),
  silence: (target, key, silent) => answer({ type: 'silence', target, key, silent }),
  explain: (target, variantId) => answer({ type: 'explainMod', target, variantId }),
  needs: () => answer({ type: 'needs' }),
  setNeeds: (modId, needs) => answer({ type: 'setNeeds', modId, needs }),
  clashes: () => answer({ type: 'clashes' }),
  setClash: (one, other, on) => answer({ type: 'setClash', one, other, on }),
  // Nexus Mods is not in the bridge.
  sources: async () =>
    (await load()).variants.flatMap(({ id, archive }) =>
      archive?.nexus ? [{ variantId: id, modId: archive.nexus.modId }] : [],
    ),
  learn: () => problems.sources(),
  ask: async () => {},
  stop: async () => {},
  progress: async () => () => {},
  ended: async () => () => {},
}

/** Adds a mod to the library, whose pine.txt says `n`, and returns its row. */
export async function add(name: string, n: number, version = '1.0', nexus?: NexusSource) {
  const details = { name, version, category: '', author: '' }
  return { variantId: (await library.importZip(n, details, null, nexus)).variantId, enabled: true }
}
/** Oak and Snow both have pine.txt. Snow is lower, so it wins for now. */
export async function twoMods() {
  const rows = [await add('Oak', 1), await add('Snow', 2)]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows })
  return rows
}

/** Without a line. */
const logs: LogsApi = {
  files: async () => ({ entries: [], cursor: {} }),
  page: async () => ({ entries: [], next: null }),
  added: async () => () => {},
}
export async function mount(props: Partial<AppProps> = {}) {
  await act(async () => root?.unmount())
  document.body.innerHTML = '<div id="root"></div>'
  root = createRoot(document.getElementById('root')!)
  await act(async () =>
    root!.render(
      <App
        dispatch={dispatch}
        library={library}
        preview={previewOf(app.dir)}
        deployment={deployment}
        launcher={launcher}
        problems={problems}
        desk={desk}
        logs={logs}
        onCloseGuard={(guard) => {
          app.guard = guard
          return () => {
            app.guard = undefined
          }
        }}
        {...props}
      />,
    ),
  )
  await wait()
}
beforeEach(() => {
  over = false
  held = undefined
  localStorage.clear()
  localStorage.setItem('atrium.started', 'true')
  // Windows may give a shortened path here, such as C:\Users\RUNNER~1. Atrium shows the full one.
  app.dir = realpathSync.native(mkdtempSync(join(tmpdir(), 'atrium-ui-')))
  mkdirSync(join(app.dir, 'test-data'))
})
afterEach(async () => {
  // A test that ran out of time would go on, and press buttons in the ones after it.
  over = true
  await pause
  await act(async () => root?.unmount())
  root = undefined
  rmSync(app.dir, { recursive: true, force: true })
})

/** Lets promises, frames and the like finish. */
export async function wait(ms = 30) {
  pause = Promise.resolve(
    act(async () => {
      await new Promise((resolve) => setTimeout(resolve, ms))
    }),
  )
  await pause
  if (over) throw Error('The test ran out of time')
}
/** For what takes longer on a slow computer. */
export async function until(done: () => unknown) {
  for (let i = 0; i < 300 && !done(); i++) await wait()
}
/** Changes save themselves a moment after the last one. */
export const saved = () => wait(400)
/** Until all archives are in the library, and in the profile. */
export async function installed() {
  await wait()
  for (let i = 0; i < 300 && document.querySelector('.at-adding'); i++) await wait()
  await saved()
}
export const text = (css: string) => document.querySelector(css)?.textContent ?? ''
export function query<T extends HTMLElement = HTMLElement>(css: string): T {
  const found = document.querySelector<T>(css)
  if (!found) throw Error('Missing ' + css + ' in ' + document.body.textContent)
  return found
}
export const labelled = <T extends HTMLElement = HTMLElement>(label: string) =>
  query<T>(`[aria-label="${label}"]`)
/** Whatever can be pressed under this name. The last one is in front, as in a dialog. */
export const button = (label: string) =>
  [...document.querySelectorAll<HTMLButtonElement>('button')]
    .reverse()
    .find((b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === label)
/** Some of these can still have the focus, because they say why they cannot be used. */
export const isOff = (one: HTMLButtonElement) =>
  one.disabled || one.getAttribute('aria-disabled') === 'true'
export async function press(label: string) {
  const found = button(label)
  if (!found || isOff(found)) throw Error('Missing or disabled button ' + label)
  await act(async () => found.click())
  await wait()
}
/** Opens a page from the sidebar. */
export const link = (page: Page) => query(`nav a[href="#${page}"]`)
export async function visit(page: Page, category?: string) {
  await act(async () => link(page).click())
  await wait()
  if (!category) return
  const tabs = [...document.querySelectorAll<HTMLElement>('main [role=tab]')]
  await act(async () => tabs.find((tab) => tab.textContent === category)!.click())
  await wait()
}
export async function type(el: HTMLElement, value: string) {
  const isSelect = el instanceof HTMLSelectElement
  // The one of the element itself, not the one that React puts in front of it.
  const { set } = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), 'value')!
  await act(async () => {
    set!.call(el, value)
    el.dispatchEvent(new Event(isSelect ? 'change' : 'input', { bubbles: true }))
  })
}
/** The field with this label. */
export const field = (label: string) => {
  const own = [...document.querySelectorAll('label')].find((l) => l.textContent!.trim() === label)
  return document.getElementById(own!.htmlFor) as HTMLInputElement
}
export async function key(el: Element, key: string, more: KeyboardEventInit = {}) {
  await act(async () => {
    el.dispatchEvent(
      new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...more }),
    )
  })
  await wait()
}
export async function rightClick(el: Element) {
  await act(async () => {
    el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
  })
}
/** What the menu Runs in Logs lists, the newest first. */
export const runs = () =>
  [...document.querySelectorAll('#at-runs button > :first-child')].map((el) => el.textContent)
/** Opens the newest event with this title from there. */
export async function openRun(title: string) {
  await visit('logs')
  await press('Runs')
  const all = [...document.querySelectorAll<HTMLElement>('#at-runs button')]
  const found = all.find((el) => el.firstElementChild!.textContent === title)
  if (!found) throw Error(`Missing run ${title} in ${runs().join('; ')}`)
  await act(async () => found.click())
  await wait(100)
}
/** The text of a column, from top to bottom. */
export const column = (css: string) =>
  [...document.querySelectorAll('main .at-mod ' + css)].map((el) => el.textContent)
