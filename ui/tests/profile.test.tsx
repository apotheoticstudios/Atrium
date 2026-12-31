import { act } from 'react'
import { expect, test, vi } from 'vitest'
import type { Plugin, PluginLine } from '../preview'
import {
  add,
  app,
  button,
  column,
  dispatch,
  field,
  key,
  labelled,
  link,
  load,
  mount,
  press,
  profile,
  query,
  rightClick,
  saved,
  text,
  twoMods,
  type,
  visit,
  wait,
} from './app'
import { previewOf } from './bridge'

const mods = () => column('> .name')
const order = async (id?: string) => {
  const { variants } = await load()
  return (await profile(id)).rows.map(
    (r) => variants.find((v) => v.id === r.variantId)!.name + (r.enabled ? '' : ' off'),
  )
}
/** False if the page asks before a reload, which would lose what is not saved. */
const mayReload = () => window.dispatchEvent(new Event('beforeunload', { cancelable: true }))

test('changes save themselves, survive a restart and can be undone', async () => {
  const rows = [...(await twoMods()), await add('Fir', 3)]
  await dispatch({ type: 'save', target: { id: 'default', revision: 2 }, rows })
  await mount()
  expect(mods()).toEqual(['Oak', 'Snow', 'Fir'])
  await press('Oak')
  await key(labelled('Move Oak'), 'ArrowDown', { altKey: true })
  expect(mods()).toEqual(['Snow', 'Oak', 'Fir'])
  expect(text('main [role=status]')).toBe('Oak moved to position 2 of 3')
  await key(labelled('Move Oak'), 'End', { altKey: true })
  // Nothing is lost if the window closes right away.
  expect(mayReload()).toBe(false)
  const close = vi.fn()
  await act(async () => expect(app.guard!(close)).toBe(true))
  await wait()
  expect(close).toHaveBeenCalledOnce()
  expect(await order()).toEqual(['Snow', 'Fir', 'Oak off'])
  expect(app.guard!(close)).toBe(false)
  expect(mayReload()).toBe(true)

  await key(document.body, 'z', { ctrlKey: true })
  await key(document.body, 'z', { ctrlKey: true })
  await saved()
  expect(await order()).toEqual(['Oak off', 'Snow', 'Fir'])
  await rightClick(labelled('Snow'))
  await press('Remove from profile')
  await saved()
  await mount()
  expect(mods()).toEqual(['Oak', 'Fir'])
  expect(labelled('Oak').getAttribute('aria-checked')).toBe('false')
})

test('the arrow keys go through the mods, on the same kind of button', async () => {
  await twoMods()
  await mount()
  await visit('mods')
  const at = () => document.activeElement!.getAttribute('aria-label')
  labelled('Oak').focus()
  await key(document.activeElement!, 'ArrowDown')
  expect(at()).toBe('Snow')
  await key(document.activeElement!, 'ArrowUp')
  await key(document.activeElement!, 'ArrowUp')
  expect(at()).toBe('Oak')
  labelled('Move Oak').focus()
  await key(document.activeElement!, 'End')
  expect(at()).toBe('Move Snow')
  // With Alt they still move the mod itself.
  await key(document.activeElement!, 'Home', { altKey: true })
  await saved()
  expect(mods()).toEqual(['Snow', 'Oak'])
})

test('a mod held at the edge of the list keeps the list scrolling until it is dropped', async () => {
  await twoMods()
  await mount()
  await visit('mods')
  const list = query('.at-modlist')
  const [first, second] = list.querySelectorAll('.at-mod')
  const by: number[] = []
  // The page in tests has no sizes: the list ends at 100, and the pointer is always over Snow.
  list.getBoundingClientRect = () => new DOMRect(0, 0, 300, 100)
  list.scrollBy = ((_: number, y: number) => void by.push(y)) as typeof list.scrollBy
  document.elementFromPoint = () => second
  const grip = first.querySelector<HTMLElement>('.at-grip')!
  grip.setPointerCapture = () => {}
  const point = (type: string, clientY: number) => {
    const event = new MouseEvent(type, { bubbles: true, clientY })
    return act(async () => {
      grip.dispatchEvent(Object.assign(event, { isPrimary: true }))
    })
  }
  await point('pointerdown', 60)
  await point('pointermove', 60)
  await wait(100)
  expect(by).toEqual([])
  await point('pointermove', 95)
  await wait(200)
  expect(by.length).toBeGreaterThan(2)
  expect(Math.min(...by)).toBeGreaterThanOrEqual(0)
  expect(second.className).toContain('landing')

  await point('pointerup', 95)
  const count = by.length
  await wait(100)
  expect(by).toHaveLength(count)
  await saved()
  expect(mods()).toEqual(['Snow', 'Oak'])
})

test('a search or another order hides the handles and changes nothing', async () => {
  await twoMods()
  await mount()
  await press('Name')
  await press('Name')
  expect(mods()).toEqual(['Snow', 'Oak'])
  await key(labelled('Move Oak'), 'Home', { altKey: true })
  expect(query('.at-modlist').className).toContain('resorted')
  await type(labelled('Search mods'), 'sno')
  expect(mods()).toEqual(['Snow'])
  await type(labelled('Search mods'), 'zzz')
  expect(text('.at-none')).toBe('No mods match.')
  await saved()
  expect(await order()).toEqual(['Oak', 'Snow'])
})

test('a profile that changed elsewhere is not overwritten', async () => {
  await twoMods()
  await mount()
  await dispatch({ type: 'rename', target: { id: 'default', revision: 2 }, name: 'Renamed' })
  await press('Oak')
  await saved()
  expect(text('.at-note')).toContain('Not saved')
  expect(await order()).toEqual(['Oak', 'Snow'])
  await press('Reload')
  expect(text('.at-who')).toContain('Renamed')
  await press('Oak')
  await saved()
  expect(await order()).toEqual(['Oak off', 'Snow'])
})

test('a change that is still on its way never lands in the profile that opens next', async () => {
  await twoMods()
  const { selectedId: other } = await dispatch({ type: 'create', name: 'Other' })
  await dispatch({ type: 'select', id: 'default' })
  let release: (() => void) | undefined
  await mount({
    dispatch: async (action) => {
      if (action.type === 'select' && action.id === other && !release)
        await new Promise<void>((resolve) => (release = resolve))
      return dispatch(action)
    },
  })
  await visit('profiles')
  await press('Switch to Other')
  // Atrium still shows the old profile here.
  await visit('mods')
  await act(async () => {
    labelled('Oak').click()
    release!()
  })
  await saved()
  expect(await order()).toEqual(['Oak off', 'Snow'])
  expect(await order(other!)).toEqual([])
  expect(text('.at-who')).toContain('Other')
  expect((await load()).selectedId).toBe(other)
})

test('details tell what a mod has and does', async () => {
  await twoMods()
  await mount()
  await rightClick(labelled('Oak'))
  await press('Details')
  const dialog = () => text('dialog')
  expect(dialog()).toContain('Pines v1.0.zip')
  expect(dialog()).toContain('Default')
  await press('Files1')
  expect(dialog()).toContain('1 file')
  await press('Conflicts1')
  expect(dialog()).toContain('UnresolvedSnow1 file')
  await press('Show in Conflicts')
  expect(document.querySelector('dialog')).toBeNull()
  expect(labelled<HTMLInputElement>('Search mods').value).toBe('Oak')
})

test('a pair has no winner until someone picks one, and Undo takes it back', async () => {
  await twoMods()
  await mount()
  await visit('conflicts')
  expect(column('.set')).toEqual(['Unresolved'])
  await press('Oak')
  await saved()
  const { variants } = await load()
  const [oak, snow] = ['Oak', 'Snow'].map((name) => variants.find((v) => v.name === name)!)
  expect((await profile()).policy.rules).toEqual([{ before: snow.modId, after: oak.modId }])
  expect(column('.set')).toEqual(['Resolved'])
  // The sidebar is not red any more.
  expect(link('conflicts').className).not.toContain('alert')

  // One file can go to the other mod.
  await press('1')
  await press('Oak')
  await press('Snow1 B')
  await saved()
  expect((await profile()).policy.overrides).toEqual({ 'pine.txt': snow.id })
  await press('Undo')
  await saved()
  expect((await profile()).policy.overrides).toEqual({})
  await press('Mods')
  await press('Undo')
  await saved()
  expect((await profile()).policy.rules).toEqual([])

  await press('Use mod order')
  await saved()
  expect((await profile()).policy.rules).toEqual([{ before: oak.modId, after: snow.modId }])
  await press('Start over')
  await press('Clear all winners')
  await saved()
  expect((await profile()).policy.rules).toEqual([])
})

test('a mod that leaves takes its winners along', async () => {
  await twoMods()
  await mount()
  await visit('conflicts')
  await press('Oak')
  await visit('mods')
  await rightClick(labelled('Oak'))
  await press('Remove from profile')
  await saved()
  expect((await profile()).policy.rules).toEqual([])
  await visit('conflicts')
  expect(text('main')).toContain('No conflicts')
})

test('plugins show what is missing, and turning one off takes along what needs it', async () => {
  const [{ variantId }] = await twoMods()
  const plugin = (name: string, more: Partial<Plugin> = {}): Plugin => ({
    ...{ name, enabled: true, index: null, master: false, light: false, fixed: false },
    ...{ masters: [], missing: [], variantId, problem: null, modOff: false },
    ...more,
  })
  let list = [
    plugin('Skyrim.esm', { fixed: true, variantId: null }),
    plugin('Base.esp', { masters: ['Skyrim.esm'] }),
    plugin('Patch.esp', { masters: ['Base.esp'] }),
    plugin('Lost.esp', { missing: ['Gone.esm'] }),
  ]
  const sent: (PluginLine[] | null)[] = []
  await mount({
    preview: {
      ...previewOf(app.dir),
      plugins: async (_, __, order) => {
        sent.push(order)
        const on = new Map(order?.map((line) => [line.name, line.enabled]))
        list = list.map((p) => ({ ...p, enabled: on.get(p.name) ?? p.enabled }))
        return list
      },
    },
  })
  await visit('plugins')
  const states = () => column('.at-state')
  expect(labelled<HTMLButtonElement>('Skyrim.esm').disabled).toBe(true)
  expect(labelled('Active full plugins').getAttribute('aria-valuenow')).toBe('4')
  await press('Errors, 1')
  expect(column('> .name')).toEqual(['Lost.esp'])
  expect(query('.at-mod .cross').dataset.hint).toContain('Needs Gone.esm.')
  await press('All4')
  await press('Base.esp')
  expect(states()).toEqual(['Active', 'Disabled', 'Disabled', 'Active'])
  expect(sent.at(-1)).toEqual([
    { name: 'Base.esp', enabled: false },
    { name: 'Patch.esp', enabled: false },
    { name: 'Lost.esp', enabled: true },
  ])
  await press('Patch.esp')
  expect(states()).toEqual(['Active', 'Active', 'Active', 'Active'])
  await press('Undo')
  await press('Undo')
  expect(states()).toEqual(['Active', 'Active', 'Active', 'Active'])
})

test('plugins of a disabled mod show as disabled and cannot be turned on', async () => {
  const [{ variantId }] = await twoMods()
  const plugin = (name: string, more: Partial<Plugin> = {}): Plugin => ({
    ...{ name, enabled: true, index: '00', master: false, light: false, fixed: false },
    ...{ masters: [], missing: [], variantId, problem: null, modOff: false },
    ...more,
  })
  const off = { enabled: false, index: null, modOff: true }
  const list = [plugin('Off.esm', off), plugin('Base.esp'), plugin('More.esp', off)]
  const sent: (PluginLine[] | null)[] = []
  await mount({
    preview: {
      ...previewOf(app.dir),
      plugins: async (_, __, order) => {
        sent.push(order)
        return list
      },
    },
  })
  await visit('plugins')
  expect(column('> .name')).toEqual(['Off.esm', 'Base.esp', 'More.esp'])
  expect(column('.at-state')).toEqual(['Disabled', 'Active', 'Disabled'])
  const state = labelled<HTMLButtonElement>('Off.esm')
  expect(state.disabled).toBe(true)
  expect(labelled('Active full plugins').getAttribute('aria-valuenow')).toBe('1')
  // The hint shows after a moment, for a disabled button too.
  const rest = Object.assign(new Event('animationstart', { bubbles: true }), {
    animationName: 'at-hint',
  })
  await act(async () => state.dispatchEvent(rest))
  expect(text('.at-hint')).toBe('Enable Oak in Mods to use this plugin')
  await key(document.body, 'Escape')
  expect(document.querySelector('.at-hint')).toBeNull()
  await press('Base.esp')
  expect(sent.at(-1)).toEqual([{ name: 'Base.esp', enabled: false }])
})

test('profiles can be made, copied, renamed and deleted', async () => {
  await twoMods()
  await mount()
  await visit('profiles')
  await rightClick(query('.at-card'))
  expect(button('Delete')!.disabled).toBe(true)
  await key(query('[role=menu]'), 'Escape')

  await press('New profile')
  await type(field('Name'), 'default')
  expect(text('dialog [role=alert]')).toBe('Another profile has this name.')
  expect(button('Create')!.disabled).toBe(true)
  await type(field('Name'), 'Alpine')
  await type(field('Copy mods from'), 'default')
  await press('Create')
  expect(text('.at-who')).toContain('Alpine')
  expect(await order('Alpine')).toEqual(['Oak', 'Snow'])

  // A change to the copy leaves the first one alone.
  await visit('mods')
  await press('Oak')
  await visit('profiles')
  await press('Edit Alpine')
  await type(field('Name'), 'Summit')
  await press('Save')
  expect(await order('Summit')).toEqual(['Oak off', 'Snow'])
  expect(await order()).toEqual(['Oak', 'Snow'])

  await press('Switch to Default')
  expect(text('.at-who')).toContain('Default')
  await press('Edit Summit')
  await press('Delete')
  await press('Delete')
  expect((await load()).profiles.map((p) => p.name)).toEqual(['Default'])
})

test('the keyboard keeps its place when the view or the profile changes', async () => {
  await twoMods()
  await dispatch({ type: 'create', name: 'Other', source: { id: 'default', revision: 2 } })
  await dispatch({ type: 'select', id: 'default' })
  await mount()
  await visit('conflicts')
  const tab = () => query('[role=tablist] [aria-selected=true]')
  expect(tab().textContent).toBe('Mods')
  await act(async () => tab().focus())
  for (const now of ['Files', 'Archives', 'Mods']) {
    await key(document.activeElement!, 'ArrowRight')
    expect(tab().textContent).toBe(now)
    expect(document.activeElement).toBe(tab())
  }
  await visit('profiles')
  await act(async () => button('Switch to Other')!.focus())
  await press('Switch to Other')
  expect(document.activeElement).toBe(button('Edit Other'))
})
