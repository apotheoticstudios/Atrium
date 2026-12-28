import { act } from 'react'
import { expect, test } from 'vitest'
import { parts, plain } from '../features/loot'
import type { AppProps } from '../App'
import type { Plugin } from '../preview'
import {
  app,
  button,
  column,
  desk,
  dispatch,
  labelled,
  launcher,
  mount,
  press,
  profile,
  query,
  text,
  twoMods,
  type,
  visit,
  wait,
} from './app'
import { previewOf } from './bridge'
import { madeUpLoot, plugin, shelf } from './loot'

/** The bridge has no plugins, no LOOT and no Skyrim. */
async function open(list: Plugin[], more: Parameters<typeof madeUpLoot>[1] = {}) {
  await twoMods()
  const own = shelf(list)
  const loot = madeUpLoot(own.get, more)
  const props: Partial<AppProps> = {
    preview: { ...previewOf(app.dir), plugins: (_, __, order) => own.plugins(order) },
    loot,
    launcher: async (target, action) => {
      const state = await launcher(target, action)
      const game = { folder: 'C:\\Skyrim', runtime: '1.6.1170', skse: true, valid: true }
      return state && { ...state, game: { ...game, source: 'steam' } }
    },
  }
  await mount(props)
  await visit('plugins')
  await wait()
  return { own, loot, props }
}
const names = () => column('> .name')
const list = () => [
  plugin('Skyrim.esm', { fixed: true, index: '00' }),
  plugin('Roads.esp', { index: '01' }),
  plugin('Off.esp', { enabled: false, modOff: true }),
  plugin('Caverns.esp', { index: '02' }),
  plugin('Lights.esp', { index: 'FE:000', light: true }),
]
const after = { group: null, after: ['Caverns.esp'] }
const roads = { name: 'Roads.esp', group: 'default', messages: [], rule: null, collected: [] }

test('the order of LOOT counts only once it is applied', async () => {
  const { own, loot } = await open(list())
  // Nothing moves yet.
  expect(button('Sorted')).toBeTruthy()
  await loot.ask(0, { id: '', revision: 0 }, { type: 'rule', plugin: 'Roads.esp', ...after })
  await press('Refresh')
  await wait(900)
  await press('Sort')
  expect(own.saves).toEqual([])
  expect(names()).toEqual(['Skyrim.esm', 'Caverns.esp', 'Off.esp', 'Roads.esp', 'Lights.esp'])
  expect(column('> :nth-child(3)')).toEqual(['00', '01', '', '02', 'FE:000'])
  const sign = query('[aria-label="Moves from 2 to 4"], [aria-label="Moves from 4 to 2"]')
  expect(sign.closest('.at-mod')).toBeTruthy()
  await press('1 plugin moves')
  expect(names()).toHaveLength(1)
  await press('1 plugin moves')
  await press('Discard')
  expect(names()[1]).toBe('Roads.esp')
  expect(own.saves).toEqual([])

  await press('Sort')
  await press('Apply sorted order')
  // The plugins of disabled mods are not part of it.
  expect(own.saves.at(-1)!.map((line) => line.name)).toEqual([
    'Caverns.esp',
    'Roads.esp',
    'Lights.esp',
  ])
  await wait(900)
  expect(button('Sorted')).toBeTruthy()
  await press('Undo')
  expect(own.saves.at(-1)!.map((line) => line.name)[0]).toBe('Roads.esp')
})

test('sorting by itself waits for a yes too, and stops with Discard', async () => {
  const { own, loot } = await open(list())
  await press('Autosort')
  await loot.ask(0, { id: '', revision: 0 }, { type: 'rule', plugin: 'Roads.esp', ...after })
  await press('Lights.esp')
  expect(own.saves).toHaveLength(1)
  await wait(900)
  expect(button('Apply sorted order')).toBeTruthy()
  expect(own.saves).toHaveLength(1)
  await press('Discard')
  expect(button('Autosort')!.getAttribute('aria-pressed')).toBe('false')
})

test('rules and groups can be added and removed, for one profile alone too', async () => {
  const collected = [{ collection: 'Winter', group: null, after: ['Lights.esp'] }]
  const { loot } = await open(list(), { plugins: [{ ...roads, collected }] })
  const rules = () => column2('dialog li')
  await press('Rules')
  expect(rules()).toEqual(['Roads.esp loads after Lights.espWinter'])
  await type(labelled('Plugin'), 'roads.esp')
  expect(button('Add')!.disabled).toBe(true)
  await type(labelled('Other plugin'), 'Caverns.esp')
  await press('Add')
  expect(loot.asked.at(-1)).toEqual({ type: 'rule', plugin: 'Roads.esp', ...after })
  expect(rules()[0]).toBe('Roads.esp loads after Caverns.esp')

  // The opposite would be a circle, so it goes away again.
  await type(labelled('Plugin'), 'Caverns.esp')
  await type(labelled('Other plugin'), 'Roads.esp')
  await press('Add')
  expect(text('dialog [role=alert]')).toContain('contradict each other')
  expect(rules()).toHaveLength(2)
  expect(loot.asked.at(-1)).toMatchObject({ plugin: 'Caverns.esp', group: null, after: [] })

  await press('This profile')
  expect(loot.asked.at(-1)).toEqual({ type: 'own', on: true })
  await press('All profiles')
  expect(loot.asked.at(-1)).toEqual({ type: 'own', on: true })
  await press('Use shared rules')
  expect(loot.asked.at(-1)).toEqual({ type: 'own', on: false })
  await press('Done')
  await press('With rules1')
  expect(names()).toEqual(['Roads.esp'])
  await press('All5')

  await press('Groups')
  await type(labelled('Group, or a new one'), 'Mine')
  await type(labelled('Other group'), 'late loaders')
  await press('Add')
  expect(rules()).toEqual(['Mine loads after Late Loaders', 'Late Loaders loads after defaultLOOT'])
  await press('Done')
  await act(async () => query('[data-id="Lights.esp"]').click())
  await press('Set group')
  await press('Mine')
  expect(column('> :nth-child(6)').at(-1)).toBe('Mine')
  await press('1 selected')
  const group = [...document.querySelectorAll('.at-tools button')].find(
    (b) => b.textContent === 'Group',
  ) as HTMLElement
  await act(async () => group.click())
  await press('Mine')
  expect(names()).toEqual(['Lights.esp'])
  await press('Mine')
  expect(names()).toHaveLength(5)

  await press('Rules')
  await press('Remove: Lights.esp is in Mine')
  await press('Done')
  await press('Reset rules')
  expect(text('dialog p')).toBe('This removes 1 rule and 1 group that your profiles share.')
  await press('Reset')
  expect(loot.asked.at(-1)).toEqual({ type: 'reset' })
  expect(button('Reset rules')!.disabled).toBe(true)
})
const column2 = (css: string) => [...document.querySelectorAll(css)].map((el) => el.textContent)

test('what LOOT says shows at the plugin and all together', async () => {
  const messages = [
    { level: 'warning' as const, text: 'Clean **this** with `xEdit`.' },
    {
      level: 'say' as const,
      text: 'See [its page](https://www.nexusmods.com/skyrimspecialedition/mods/266).',
    },
  ]
  await open(list(), {
    plugins: [{ ...roads, messages }],
    messages: [{ level: 'error', text: 'Something is off.' }],
  })
  await press('Warnings, 1')
  expect(names()).toEqual(['Roads.esp'])
  expect(query('.at-mod .warning').dataset.hint).toBe('Clean this with xEdit.')
  await press('Messages3')
  expect(column2('dialog section > b')).toEqual(['Your setup', 'Roads.esp'])
  expect(text('dialog section:last-child')).toContain('See its page.')
  expect(plain('a [b](https://x.y/z) \\*c\\* snake_case_name')).toBe('a b *c* snake_case_name')
  expect(parts('[b](javascript:alert(1))')).toEqual([{ text: '[b](javascript:alert(1))' }])
})

test('without Skyrim LOOT rests, and a failure can be tried again', async () => {
  const { loot, props } = await open(list())
  const asked = loot.asked.length
  await mount({ ...props, launcher })
  await visit('plugins')
  expect(loot.asked).toHaveLength(asked)
  expect(button('Sort')!.disabled).toBe(true)
  expect(button('Sort')!.dataset.hint).toContain('Settings')

  const failure = { code: 'USERLIST', message: 'LOOT cannot read your own rules.' }
  let broken = true
  await mount({
    ...props,
    loot: {
      update: async () => Promise.reject({ message: 'Can’t reach the server.' }),
      ask: (...all) => (broken ? Promise.reject(failure) : loot.ask(...all)),
    },
  })
  await visit('plugins')
  await wait()
  expect(text('.at-fail')).toBe(failure.message)
  expect(button('Rules')!.disabled).toBe(true)
  // This also works when the file with the rules is damaged.
  expect(button('Reset rules')!.disabled).toBe(false)
  await press('Update masterlist')
  expect(text('.at-note')).toContain('Can’t reach the server.')
  broken = false
  await press('Sort')
  await wait(900)
  expect(document.querySelector('.at-fail')).toBeNull()
  expect(button('Sorted')).toBeTruthy()
})

test('a profile can be backed up and brought back', async () => {
  await open(list())
  await press('Back up')
  await type(query<HTMLInputElement>('#at-backup'), 'Before the trip')
  await press('Back up')
  const before = (await profile()).rows
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows: [before[1]] })
  await mount({ desk })
  await visit('plugins')
  await press('Restore')
  expect(text('dialog p')).toContain('mods, rules and load order')
  expect(button('Restore')!.disabled).toBe(true)
  const backup = [...document.querySelectorAll<HTMLElement>('.at-moment')][0]
  expect(backup.textContent).toContain('Before the trip')
  await act(async () => backup.click())
  await wait()
  expect(column2('.at-differ li')).toEqual(['Mods added 1Oak 1.0'])
  await press('Restore')
  expect(document.querySelector('dialog')).toBeNull()
  expect((await profile()).rows).toEqual(before)
  await visit('mods')
  expect(names()).toEqual(['Oak', 'Snow'])
})
