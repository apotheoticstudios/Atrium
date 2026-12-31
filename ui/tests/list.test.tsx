import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { keepFocus } from '../features/focus'
import { Guard } from '../features/Guard'
import { Lines } from '../features/Lines'
import { useList, type Column } from '../features/List'

let box: HTMLElement
let root: Root
const draw = (what: ReactNode) => act(async () => root.render(what))
beforeEach(() => {
  box = document.body.appendChild(document.createElement('div'))
  root = createRoot(box)
})
afterEach(async () => {
  await act(async () => root.unmount())
  box.remove()
})

test('the focus stays on a line that moves, or goes to the one in its place', async () => {
  const lines = (names: string[]) =>
    draw(
      <Lines heights={names.map(() => 32)}>
        {(at, placed) => (
          <div key={names[at]} {...placed}>
            <button>{names[at]}</button>
          </div>
        )}
      </Lines>,
    )
  const names = Array.from({ length: 200 }, (_, i) => 'Line ' + i)
  const now = () => document.activeElement!.textContent
  await lines(names)
  await act(async () => box.querySelectorAll('button')[3].focus())
  await lines(['New', ...names])
  expect(now()).toBe('Line 3')
  // Too far away to be drawn.
  await lines(['New', ...names.filter((name) => name !== 'Line 3'), 'Line 3'])
  expect(now()).toBe('Line 4')
  // Nobody loses the focus of something else to a list.
  await act(async () => (document.activeElement as HTMLElement).blur())
  await lines(names)
  expect(document.activeElement).toBe(document.body)
})

test('a list goes back to its place once its rows are there, and keeps its last order', async () => {
  const columns: Column<string>[] = [
    { label: 'Name', home: true },
    { label: 'Size', value: Number },
  ]
  function Sizes({ items, part }: { items: string[]; part?: boolean }) {
    const list = useList('sizes', columns, items, String, 'sizes', part)
    return (
      <div className="sizes">
        {list.head}
        <p>{list.shown.join()}</p>
      </div>
    )
  }
  const all = ['2', '3', '1']
  const table = () => box.querySelector('.sizes')!
  await draw(<Sizes items={all} />)
  table().scrollTop = 40
  await draw(null)
  await draw(<Sizes items={[]} />)
  expect(table().scrollTop).toBe(0)
  await draw(<Sizes items={all} />)
  expect(table().scrollTop).toBe(40)
  // The order counts too if it was chosen while a filter was on.
  await draw(<Sizes items={all} part />)
  const size = [...box.querySelectorAll('button')].find((one) => one.textContent === 'Size')!
  await act(async () => size.click())
  await draw(null)
  await draw(<Sizes items={all} />)
  expect(box.querySelector('p')!.textContent).toBe('1,2,3')
  expect(table().scrollTop).toBe(0)
})

test('what fails while it is hidden leaves the open page alone', async () => {
  const report = console.error
  console.error = () => {}
  const Odd = () => {
    throw new TypeError('t is not iterable')
  }
  const both = (page: string) =>
    draw(
      <Guard page={page}>
        {page === 'mods' && <p>Oak</p>}
        <Guard page="browse" hidden={page !== 'browse'}>
          <Odd />
        </Guard>
      </Guard>,
    )
  await both('mods')
  expect(box.textContent).toBe('Oak')
  await both('browse')
  expect(box.textContent).toContain('Something on this page went wrong.')
  console.error = report
})

test('a button that was locked while it worked has the focus again afterwards', async () => {
  const stop = keepFocus()
  await draw(<button>Save</button>)
  const button = box.querySelector('button')!
  const locked = async (yes: boolean) => act(async () => void (button.disabled = yes))
  const focus = vi.spyOn(button, 'focus')
  try {
    button.focus()
    await locked(true)
    // The browser does this a moment later, without an event.
    vi.spyOn(document, 'activeElement', 'get').mockReturnValue(document.body)
    expect(focus).toHaveBeenCalledTimes(1)
    await locked(false)
    expect(focus).toHaveBeenCalledTimes(2)
    // Somebody who left it or pressed something else meanwhile stays there.
    const press = (on: Element) => on.dispatchEvent(new Event('pointerdown', { bubbles: true }))
    press(button)
    await locked(true)
    press(document.body)
    await locked(false)
    expect(focus).toHaveBeenCalledTimes(2)
    button.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
    await locked(true)
    button.dispatchEvent(new FocusEvent('focusout', { bubbles: true }))
    await locked(false)
    expect(focus).toHaveBeenCalledTimes(2)
  } finally {
    vi.restoreAllMocks()
    stop()
  }
})
