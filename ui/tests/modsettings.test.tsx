import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, type ComponentProps } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, test } from 'vitest'
import { codeOf, keyName } from '../features/keys'
import { settingsIn } from '../features/ModDetails'
import {
  harmOf,
  helpOf,
  ModSettings as ModSettingsWindow,
  groupOf,
  nameOf,
} from '../features/ModSettings'
import {
  type InSaves,
  type ModMenu,
  type ModSetting,
  type ModSettings,
  type Needs,
  type Saves,
  type SettingsMod,
  type Theirs,
  type Value,
  wanting,
} from '../modsettings'
import type { Problem } from '../problems'
import type { Desk } from '../requests'
import type { LibraryFile } from '../types'
import {
  app,
  bridge,
  button,
  desk,
  dispatch,
  labelled,
  library,
  mount,
  press,
  problems,
  profile,
  query,
  rightClick,
  text,
  twoMods,
  type,
  until,
  visit,
  wait,
} from './app'

app.own = true

const own = (more: Partial<ModSetting> & Pick<ModSetting, 'id' | 'kind'>) =>
  ({ group: '', title: more.id, help: '', place: 'file', default: null, ...more }) as ModSetting
const MODS: ModSettings = {
  problems: ['Odd.toml: It is not UTF-8.'],
  game: [
    { title: 'Magic', key: 25 },
    { title: 'Sneak', key: 29 },
  ],
  mods: [
    {
      name: 'Lamp',
      title: "<font color='#ffcc00'>Magic Lamp</font>",
      shared: true,
      pages: [
        {
          title: '',
          settings: [
            own({ id: 'bOn', kind: 'toggle', title: 'Lamp burns', value: true, default: true }),
            own({
              ...{ id: 'fSize', kind: 'slider', title: 'Size', value: 1.5, default: 1 },
              ...{ min: 0, max: 2.5, step: 0.5, group: 'Light', help: 'Of the light' },
            }),
            own({
              ...{ id: 'iShape', kind: 'list', title: 'Shape', value: 1 },
              ...{ options: ['$R', '$S'], labels: ['Round', 'Square'] },
            }),
            own({ id: 'iGlow', kind: 'color', title: 'Glow', value: '#ff8000' }),
            own({ id: 'iKey', kind: 'key', title: 'Lamp key', value: 38, place: 'hotkeys' }),
            own({ id: 'bFollow', kind: 'toggle', title: 'Follows', value: null, place: 'game' }),
          ],
        },
        { title: 'Names', settings: [own({ id: 'sName', kind: 'text', value: 'Old Lamp' })] },
      ],
    },
    {
      name: 'Rain.ini',
      title: 'Quiet Rain',
      shared: false,
      pages: [
        {
          title: '',
          settings: [
            own({
              ...{ id: 'iDrops:Main', kind: 'number', whole: true, title: 'iDrops' },
              ...{ place: 'plugin', value: 3, default: 5 },
            }),
            own({ id: 'iRainKey', kind: 'key', title: 'Rain key', value: 25 }),
          ],
        },
      ],
    },
  ],
}

type Sent = { name: string; id: string; value: string | null; missing?: true }
/** These keep their settings in the save. */
const FROST: ModMenu = {
  ...{ name: 'FrostMenu', title: 'Frost', shared: false },
  pages: [
    {
      title: '',
      settings: [
        own({
          ...{
            id: 'a\tb\tCold',
            kind: 'toggle',
            title: 'Cold hurts',
            place: 'save',
            group: 'Rules',
          },
          ...{ value: true, default: false, kept: true },
        }),
        own({
          ...{ id: 'a\tb\tIce', kind: 'toggle', title: 'Ice', place: 'save', group: 'Rules' },
          ...{ value: true, default: false, kept: true, failed: 'The menu did not take it.' },
        }),
        own({
          ...{ id: 'a\tb\tSnow', kind: 'toggle', title: 'Snow', place: 'save', group: 'Rules' },
          ...{ value: false, default: false },
        }),
        own({
          ...{ id: 'a\tb\tTwin', kind: 'toggle', title: 'Twin', place: 'game', value: null },
          why: 'The menu has two settings with this name.',
        }),
      ],
    },
  ],
}
const SAVES: Saves = {
  ...{ engine: 'on', lacks: [], on: true },
  ...{ take: false, seen: true, others: [] },
}
/** A deployed profile whose mods have these settings. If it is slow, each change takes until `answer`. */
async function open(
  more: {
    slow?: boolean
    /** Why the program refuses each value. */
    refuse?: string
    /** Why it did nothing at all. */
    fail?: string
    list?: () => Promise<void>
    mods?: ModSettings
    made?: () => SettingsMod
    /** Those of the other profiles, by their names. */
    others?: Record<string, Theirs[]>
    /** What these wait for. */
    theirs?: () => Promise<void> | void
    /** Without it, a change is in the list afterwards, as in the files. */
    asIs?: boolean
    /** What the page Problems has. */
    wrong?: Problem[]
    /** What each mod in the library has. */
    files?: string[]
  } = {},
) {
  await dispatch({ type: 'load' })
  bridge({ deployment: { type: 'choose' } })
  const { revision } = await profile()
  const { id } = bridge({
    deployment: { type: 'preview', target: { id: 'default', revision } },
  }) as { id: string }
  bridge({ deployment: { type: 'apply', id } })
  const others = new Map<string, Theirs[]>()
  for (const [name, theirs] of Object.entries(more.others ?? {})) {
    const { selectedId } = await dispatch({ type: 'create', name })
    others.set(selectedId!, theirs)
  }
  if (others.size) await dispatch({ type: 'select', id: 'default' })
  const mods = more.mods ?? structuredClone(MODS)
  const sent: Sent[] = []
  const saves: InSaves[] = []
  const order: string[] = []
  const waiting: (() => void)[] = []
  let [lists, checks] = [0, 0]
  const ask = (async (type: string, body: Sent) => {
    if (type === 'modSettings') {
      if (lists++) await more.list?.()
      return structuredClone(mods)
    }
    if (type === 'setInSaves' || type === 'setModSettings') order.push(type)
    if (type === 'saveModSettings') return more.made!()
    if (type === 'otherSettings') await more.theirs?.()
    if (type === 'otherSettings')
      return others.get((body as unknown as { profileId: string }).profileId)
    if (type === 'setInSaves')
      return void saves.push((body as unknown as { change: InSaves }).change)
    if (type !== 'setModSettings') return desk.ask(type as never, body)
    const { changes } = body as unknown as { changes: Sent[] }
    sent.push(...changes.map(({ name, id, value, missing }) => ({ name, id, value, missing })))
    if (more.slow) await new Promise<void>((done) => waiting.push(done))
    if (more.fail) throw { code: 'MOD_SETTINGS', message: more.fail }
    return changes.map(({ name, id, value }) => {
      if (more.refuse) return more.refuse
      if (more.asIs) return null
      const { pages } = mods.mods.find((menu) => menu.name === name)!
      const one = pages.flatMap(({ settings }) => settings).find((setting) => setting.id === id)!
      if (value === null) one.value = one.default
      else if (typeof one.value === 'number') one.value = Number(value)
      else one.value = typeof one.value === 'boolean' ? value === 'true' : value
      return null
    })
  }) as Desk['ask']
  const list = async () => {
    checks++
    return more.wrong ?? []
  }
  const files = more.files?.map((path) => ({ path, bytes: 1 }))
  await mount({
    desk: { ...desk, ask },
    problems: { ...problems, list },
    library: files ? { ...library, files: async () => files as LibraryFile[] } : library,
  })
  await wait(200)
  await openMenus()
  await wait(100)
  return {
    sent,
    saves,
    order,
    answer: () => act(async () => waiting.shift()!()),
    lists: () => lists,
    checks: () => checks,
  }
}
async function openMenus() {
  await visit('tools')
  await until(() => button('Run Mod settings'))
  await press('Run Mod settings')
}
const row = (name: string) =>
  [...document.querySelectorAll<HTMLElement>('.at-mcm li[data-id]')].find(
    (li) => li.querySelector('label')!.textContent === name,
  )!
/** The lines at the left for the mods. */
const lines = () =>
  [...document.querySelectorAll<HTMLElement>('.at-bench .ln')].filter(
    (ln) =>
      !/^(All keys|In every save|New from|Changed|Earlier|From another)/.test(ln.textContent!),
  )
const lineOf = (name: string) =>
  [...document.querySelectorAll<HTMLElement>('.at-bench .ln')].find((ln) =>
    ln.textContent!.startsWith(name),
  )
const changed = () => lineOf('Changed')
const mods = () => lines().map((ln) => ln.textContent)
/** The headlines at the right, each with its settings. */
const groups = () =>
  [...document.querySelectorAll('.at-mcm > :not(.at-keys, [role=status])')].flatMap((group) => {
    const all: (string | null | undefined)[][] = []
    for (const one of group.querySelectorAll('h3, label'))
      if (one.tagName === 'H3') all.push([one.textContent])
      else if (all.length) all.at(-1)!.push(one.textContent)
      else all.push([undefined, one.textContent])
    return all.length ? all : [[undefined]]
  })
/** What stands above the settings that share a key. */
const above = (name: string) => row(name).closest('section')!.querySelector('header')!.textContent
/** Types into a field and leaves it. */
async function enter(el: HTMLElement, value: string) {
  await act(async () => el.focus())
  await type(el, value)
  await act(async () => el.blur())
  await wait()
}
/** Searches in the open mod. */
const seek = (words: string) => type(query('.at-logbar [type=search]'), words)
const saveAll = async () => {
  await press('Save')
  await wait()
}
const status = () => text('.at-bench footer [role=status]')
const settle = async (el: HTMLElement, value: string) => {
  await type(el, value)
  await act(async () => el.dispatchEvent(new Event('change', { bubbles: true })))
  await wait()
}

test('every kind of setting is saved with one button, as the program takes it', async () => {
  const { sent } = await open()
  expect(mods()).toEqual(['Magic Lamp7', 'Quiet Rain2'])
  expect(text('.at-logbar h2')).toBe('Magic Lamp')
  expect(text('.at-mcm h3')).toBe('Light')
  const said = labelled('Size, as a number').getAttribute('aria-describedby')!
  expect(document.getElementById(said)!.textContent).toBe('Of the light')
  expect(row('Follows').textContent).toBe('FollowsOnly in the game')
  expect(row('Follows').querySelector('button, input')).toBeNull()

  await press('Lamp burns')
  expect(labelled('Lamp burns').getAttribute('aria-checked')).toBe('false')
  await settle(row('Size').querySelector('[type=range]')!, '2')
  await enter(labelled('Size, as a number'), '0,5')
  await type(row('Shape').querySelector('select')!, '0')
  await settle(row('Glow').querySelector('[type=color]')!, '#00ff00')
  await press('Names')
  expect(button('Save')!.disabled).toBe(false)
  await enter(row('Name').querySelector('input')!, 'a = "b"')
  expect(sent).toEqual([])
  expect(status()).toBe('5 changes. Save to use them from the next launch.')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['bOn', 'false'],
    ['fSize', '0.5'],
    ['iShape', '0'],
    ['iGlow', '#00ff00'],
    ['sName', 'a = "b"'],
  ])
  expect(status()).toBe('Saved for the next launch.')
  expect(button('Save')!.disabled).toBe(true)
  expect(button('Undo changes')).toBeUndefined()
  // Leaving a field as it was is no change.
  await enter(row('Name').querySelector('input')!, 'a = "b"')
  expect(button('Save')!.disabled).toBe(true)
})

test('a change can be undone, and an older one goes back to the default', async () => {
  const { sent } = await open()
  expect(button('Reset Lamp burns')).toBeUndefined()
  expect(button('Reset Shape')).toBeUndefined()
  await press('Lamp burns')
  expect(row('Lamp burns').dataset.changed).toBe('true')
  await press('Undo Lamp burns')
  expect(row('Lamp burns').dataset.changed).toBeUndefined()
  await press('Reset Size')
  expect(labelled<HTMLInputElement>('Size, as a number').value).toBe('1')
  await act(async () => lines()[1].click())
  // Only Atrium knows what the file of a plugin had at first.
  await press('Reset Drops')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['fSize', null],
    ['iDrops:Main', '5'],
  ])
})

test('all settings that are not as the mods brought them are on one page', async () => {
  const { sent } = await open()
  // A setting without a known default is not one of them.
  expect(changed()!.textContent).toBe('Changed2')
  await press('Lamp burns')
  expect(changed()!.textContent).toBe('Changed3')
  await act(async () => changed()!.click())
  expect(text('.at-logbar h2')).toBe('Changed')
  const all = [
    ['Share your settings'],
    ['Magic Lamp', 'Lamp burns'],
    ['Magic Lamp · Light', 'Size'],
    ['Quiet Rain', 'Drops'],
  ]
  expect(groups()).toEqual(all)
  await press('Reset Drops')
  await press('Undo Lamp burns')
  // Both stay below the mouse, but they do not count any more.
  expect(groups()).toEqual(all)
  expect(changed()!.textContent).toBe('Changed1')
  await saveAll()
  expect(groups()).toEqual(all)
  expect(sent.map(({ name, value }) => [name, value])).toEqual([['Rain.ini', '5']])
  await type(query<HTMLInputElement>('.at-bench [type=search]'), 'rain')
  expect(changed()).toBeUndefined()
  expect(text('.at-logbar h2')).toBe('Quiet Rain')
})

test('all changes that are not saved can go back at once', async () => {
  const { sent } = await open()
  const marks = () => lines().map((ln) => ln.classList.contains('own'))
  expect(marks()).toEqual([true, true])
  expect(text('.at-bench > footer')).not.toContain('Undo')
  await press('Reset Size')
  expect(button('Undo changes')).toBeDefined()
  expect(marks()).toEqual([false, true])
  await type(row('Shape').querySelector('select')!, '0')
  await act(async () => lines()[1].click())
  await enter(row('Drops').querySelector('input')!, '9')
  await press('Undo changes')
  expect(row('Drops').querySelector('input')!.value).toBe('3')
  expect(text('.at-bench > footer')).not.toContain('Undo')
  expect(marks()).toEqual([true, true])
  expect(status()).toBe('2 settings changed, all saved.')
  expect(button('Save')!.disabled).toBe(true)
  expect(sent).toEqual([])
})

test('Ctrl+Z takes back one change after the other, Ctrl+S saves, and Ctrl+F searches', async () => {
  const { sent } = await open()
  const hold = async (key: string) => {
    const event = new KeyboardEvent('keydown', {
      key,
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    })
    await act(async () => void (document.activeElement ?? document.body).dispatchEvent(event))
    return event.defaultPrevented
  }
  const shape = () => row('Shape').querySelector('select')!
  const before = shape().value
  await press('Reset Size')
  await type(shape(), '0')
  await press('Undo changes')
  expect(status()).toBe('2 settings changed, all saved.')
  // Also what was taken back all at once.
  await hold('z')
  expect(shape().value).toBe('0')
  expect(status()).toContain('2 changes.')
  await hold('z')
  expect(shape().value).toBe(before)
  expect(status()).toContain('1 change.')
  await hold('z')
  await hold('z')
  expect(status()).toBe('2 settings changed, all saved.')
  await hold('s')
  expect(sent).toEqual([])

  const search = labelled('Search all settings')
  expect(await hold('f')).toBe(true)
  expect(document.activeElement).toBe(search)
  // What somebody types is taken back by the field itself.
  expect(await hold('z')).toBe(false)

  const size = labelled('Size, as a number') as HTMLInputElement
  await act(async () => size.focus())
  await type(size, '2')
  await hold('s')
  expect(sent).toHaveLength(1)
  expect(document.activeElement).toBe(size)
})

test('without a change there is nothing to save', async () => {
  const mods = structuredClone(MODS)
  for (const { pages } of mods.mods)
    for (const setting of pages.flatMap(({ settings }) => settings)) setting.default = setting.value
  await open({ mods })
  expect(changed()!.textContent).toBe('Changed0')
  expect(status()).toBe('Nothing changed yet.')
  expect(button('Save')!.dataset.hint).toBe('Change a setting first')
})

test('a refused value says why, and waits for a better one', async () => {
  const { sent } = await open({ refuse: 'fSize must be a number from 0 to 2.5.' })
  await enter(labelled('Size, as a number'), 'big')
  await saveAll()
  expect(sent).toEqual([{ name: 'Lamp', id: 'fSize', value: 'big' }])
  const says = () => row('Size').querySelector('[role=alert]')?.textContent
  expect(says()).toBe('Size must be a number from 0 to 2.5.')
  expect(status()).toBe('Not saved: “Size” of Magic Lamp. The reason is beside it.')
  expect(labelled<HTMLInputElement>('Size, as a number').value).toBe('big')
  expect(button('Save')!.disabled).toBe(false)
  // The next one is a number again, and what was right before is no change.
  await enter(labelled('Size, as a number'), '1.5')
  expect(says()).toBeUndefined()
  expect(row('Size').dataset.changed).toBeUndefined()
  expect(button('Save')!.disabled).toBe(true)
})

test('what changes while it saves waits for the next time', async () => {
  const { sent, answer, lists } = await open({ slow: true })
  const size = (value: string) => settle(row('Size').querySelector('[type=range]')!, value)
  await size('0')
  await press('Lamp burns')
  const part = () =>
    document.querySelector('.at-bench [role=progressbar]')?.getAttribute('aria-valuenow')
  expect(part()).toBeUndefined()
  await press('Save')
  await wait()
  expect(status()).toBe('Saving 2 changes')
  // Nobody knows yet how long one of them takes.
  expect(part()).toBeNull()
  expect([button('Save')!.disabled, button('Undo changes')!.disabled]).toEqual([true, true])
  // They are on their way, and somebody wants both as they were.
  await size('1.5')
  await press('Lamp burns')
  // A list from before the end takes nothing back.
  const before = lists()
  await act(async () => window.dispatchEvent(new Event('focus')))
  await wait()
  expect(lists()).toBe(before + 1)
  await answer()
  await wait()
  expect(part()).toBeUndefined()
  expect(sent.map(({ value }) => value)).toEqual(['0', 'false'])
  expect(status()).toBe('2 changes. Save to use them from the next launch.')
  expect(labelled<HTMLInputElement>('Size, as a number').value).toBe('1.5')
  expect(labelled('Lamp burns').getAttribute('aria-checked')).toBe('true')
})

test('hundreds of changes go in parts, and each has its own answer', async () => {
  const mods = structuredClone(MODS)
  const ids = Array.from({ length: 150 }, (_, n) => 'n' + n)
  mods.mods[0].pages[0].settings.push(
    ...ids.map((id) => own({ id, kind: 'number', title: id, value: 1, default: 1 })),
  )
  mods.mods[0].presets = [{ title: 'Many', values: ids.map((id) => [id, 2]) }]
  const more = { mods, slow: true, fail: '' }
  const { sent, answer } = await open(more)
  await press('Many')
  await press('Save')
  await wait()
  expect(sent).toHaveLength(100)
  more.fail = 'Skyrim is running.'
  await answer()
  await wait()
  expect(sent).toHaveLength(150)
  const part = document.querySelector('.at-bench [role=progressbar]')!
  expect(part.getAttribute('aria-valuenow')).toBe('66')
  more.fail = ''
  await answer()
  await wait()
  expect(status()).toBe('Not saved: 100 changes. The reason is beside it.')
  expect(row('n0').querySelector('[role=alert]')!.textContent).toBe('Skyrim is running.')
  await press('Save')
  await answer()
  await wait()
  expect(sent).toHaveLength(250)
  expect(status()).toBe('Saved for the next launch.')
})

test('a list from before saving does not take it back', async () => {
  let arrive = () => {}
  let first = true
  const mods = structuredClone(MODS)
  const old = structuredClone(MODS)
  const { sent } = await open({
    mods,
    list: () => (first ? new Promise((done) => (arrive = done)) : undefined!),
  })
  await act(async () => window.dispatchEvent(new Event('focus')))
  first = false
  await press('Lamp burns')
  await saveAll()
  expect(sent).toHaveLength(1)
  expect(status()).toBe('Saved for the next launch.')
  // The slow one comes now, as it was.
  const now = structuredClone(mods.mods)
  mods.mods = old.mods
  await act(async () => arrive())
  expect(labelled('Lamp burns').getAttribute('aria-checked')).toBe('false')
  // The next one is newer, and what Skyrim wrote counts.
  await act(async () => window.dispatchEvent(new Event('focus')))
  await wait()
  expect(labelled('Lamp burns').getAttribute('aria-checked')).toBe('true')
  mods.mods = now
})

test('a window that opens while the last one saves waits for it', async () => {
  const { sent, answer } = await open({ slow: true })
  await press('Lamp burns')
  await enter(labelled('Size, as a number'), '2')
  await press('Save')
  await press('Close')
  expect(document.querySelector('.at-note')).toBeNull()
  await openMenus()
  await wait(100)
  expect(status()).toBe('Saving')
  expect(button('Save')!.disabled).toBe(true)
  // This one does not bring the others back.
  await type(row('Shape').querySelector('select')!, '0')
  await answer()
  await wait(100)
  expect(sent).toHaveLength(2)
  expect(status()).toBe('1 change. Save to use it from the next launch.')
  const left = JSON.parse(localStorage.getItem('atrium.unsaved-settings')!) as object
  expect(left).toEqual({ default: { 'lamp\nishape': { value: 0 } } })
  expect(lineOf('Earlier changes')!.textContent).toBe('Earlier changes2')
  expect(labelled<HTMLInputElement>('Size, as a number').value).toBe('2')
})

test('a change that the files have by now does not come back later', async () => {
  const mods = structuredClone(MODS)
  const [on] = mods.mods[0].pages[0].settings
  await open({ mods })
  await press('Lamp burns')
  const again = async (value: boolean) => {
    on.value = value
    await act(async () => window.dispatchEvent(new Event('focus')))
    await wait()
  }
  await again(false)
  expect(status()).toBe('3 settings changed, all saved.')
  // The player turns it on in the game.
  await again(true)
  expect(labelled('Lamp burns').getAttribute('aria-checked')).toBe('true')
  expect(button('Save')!.disabled).toBe(true)
})

test('what is off for every save stays off, and what the menu lacks can be left out', async () => {
  const mods = { ...MODS, mods: [...MODS.mods, structuredClone(FROST)], saves: { ...SAVES } }
  mods.saves.on = false
  Object.assign(mods.mods[2].pages[0].settings[1], { place: 'game' })
  const { saves } = await open({ mods })
  await act(async () => lineOf('In every save')!.click())
  // To take a save turns everything on, so it goes with the switch.
  await press('In every save')
  await press('Use the next save I load')
  await press('Ice in every save')
  expect(status()).toBe('3 changes. Save to use them from the next launch.')
  await press('In every save')
  expect(status()).toBe('1 change. Save to use it from the next launch.')
  await saveAll()
  expect(saves).toEqual([{ kind: 'keep', name: 'FrostMenu', id: 'a\tb\tIce', on: false }])
})

test('changes that are not saved are still there the next time', async () => {
  const { sent } = await open()
  await press('Lamp burns')
  await act(async () => lines()[1].click())
  await press('Reset Drops')
  await press('Close')
  expect(text('.at-note')).toContain('2 changes not saved')
  await openMenus()
  await wait(100)
  expect(status()).toBe('2 changes. Save to use them from the next launch.')
  // Also one that is at its default again.
  await act(async () => changed()!.click())
  expect(groups().slice(1)).toEqual([
    ['Magic Lamp', 'Lamp burns'],
    ['Magic Lamp · Light', 'Size'],
    ['Quiet Rain', 'Drops'],
  ])
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['bOn', 'false'],
    ['iDrops:Main', '5'],
  ])
  await press('Close')
  await openMenus()
  await wait(100)
  expect(status()).toBe('2 settings changed, all saved.')
})

test('a mod whose file only has the changes says so', async () => {
  const mods = structuredClone(MODS)
  mods.mods[1].partly = true
  await open({ mods })
  expect(text('.at-mcm')).not.toContain('only has what you changed')
  await act(async () => lines()[1].click())
  expect(text('.at-mcm')).toContain('Its file only has what you changed.')
})

test('a key is pressed, and says what else it does', async () => {
  const { sent } = await open()
  const hit = (code: string) =>
    act(async () => {
      const event = new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true })
      row('Lamp key').querySelector('button')!.dispatchEvent(event)
    })
  const says = () => {
    const key = row('Lamp key').querySelector('button')!
    return (key.querySelector('kbd') ?? key).textContent
  }
  expect(says()).toBe('L')
  await hit('KeyP')
  expect(sent).toEqual([])
  await act(async () => row('Lamp key').querySelector('button')!.click())
  await hit('BrowserBack')
  expect(says()).toBe('Skyrim lacks this key')
  await hit('Escape')
  expect(says()).toBe('L')
  await act(async () => row('Lamp key').querySelector('button')!.click())
  expect(says()).toBe('Press a key, or Esc')
  // The same key again is no change.
  await hit('KeyL')
  expect(sent).toEqual([])
  await act(async () => row('Lamp key').querySelector('button')!.click())
  await hit('KeyP')
  await saveAll()
  expect(sent).toEqual([{ name: 'Lamp', id: 'iKey', value: '25' }])
  expect(says()).toBe('P')
  const also = 'Also used by Skyrim (“Magic”) and Quiet Rain (“Rain key”)'
  expect(row('Lamp key').textContent).toContain(also)
})

test('all keys are on one page, and those that do two things come first', async () => {
  const mods = structuredClone(MODS)
  const [lamp, rain] = mods.mods.map(({ pages }) => pages[0].settings)
  lamp.push(own({ id: 'iOther', kind: 'key', title: 'Other key', value: 25 }))
  lamp.push(own({ id: 'iNone', kind: 'key', title: 'No key yet', value: 0 }))
  lamp.push(own({ id: 'iGame', kind: 'key', title: 'In the game', value: null, place: 'game' }))
  rain.push(own({ id: 'iNo', kind: 'key', title: 'None either', value: -1 }))
  rain.push(own({ id: 'iEarly', kind: 'key', title: 'Early key', value: 34 }))
  mods.game.push({ title: 'Map', key: 35 })
  const { sent } = await open({ mods })
  const line = [...document.querySelectorAll<HTMLElement>('.at-bench .ln')][0]
  expect(line.textContent).toBe('All keysA key does two things6')
  const sheet = query('.at-mcm')
  await act(async () => line.click())
  // Another page starts at its top.
  expect(query('.at-mcm')).not.toBe(sheet)
  expect(text('.at-logbar h2')).toBe('All keys')
  const before = [
    ['“P” does 3 things', 'Other key', 'Rain key'],
    ['Other keys', 'Early key', 'Lamp key'],
    ['Without a key', 'No key yet', 'None either'],
  ]
  expect(groups()).toEqual(before)
  // What stands below the same key does not name each other.
  expect(above('Rain key')).toContain('Skyrim uses it for “Magic”.')
  expect(row('Rain key').textContent).not.toContain('Also')
  // Each line says which mod it is from.
  expect(row('Rain key').textContent).toContain('Quiet Rain')
  expect(row('No key yet').textContent).not.toContain('Also')
  await act(async () => row('Rain key').querySelector('button')!.click())
  await act(async () => {
    const event = new KeyboardEvent('keydown', { code: 'KeyB', bubbles: true, cancelable: true })
    row('Rain key').querySelector('button')!.dispatchEvent(event)
  })
  await wait()
  expect(sent).toEqual([])
  // It stays where it is, so that Undo is still below the mouse.
  const [[, ...same], ...rest] = before
  expect(groups()).toEqual([['“P” does 2 things', ...same], ...rest])
  expect(row('Rain key').textContent).not.toContain('Free')
  // G and H are used too, and now B.
  expect(row('Other key').textContent).toContain('Free: VNU')
  // Now it shares a key that stands elsewhere.
  await press('Use V for Other key')
  expect(groups()[0][0]).toBe('“P” does one thing now')
  await press('Undo Other key')
  await press('Undo Rain key')
  await wait()
  expect(groups()).toEqual(before)
  expect(row('Rain key').textContent).toContain('Free: ')
  await type(labelled('Search all settings'), 'key')
  expect(text('.at-logbar h2')).toBe('Magic Lamp')
})

test('keys that are held with another one belong to it', async () => {
  const mods = structuredClone(MODS)
  const [lamp, rain] = mods.mods.map(({ pages }) => pages[0].settings)
  const number = { kind: 'number', whole: true, place: 'plugin' } as const
  const key = { kind: 'key', place: 'plugin' } as const
  // O with Shift, which other settings say.
  const held: ModSetting['with'] = [
    ['openShift', [[1, 42]]],
    ['openCtrl', [[1, 29]]],
  ]
  lamp.push(own({ ...key, id: 'open', title: 'Open', value: 24, default: 24, with: held }))
  lamp.push(own({ ...number, id: 'openShift', title: 'With Shift', value: 1, default: 1 }))
  lamp.push(own({ ...number, id: 'openCtrl', title: 'With Ctrl', value: 0, default: 0 }))
  // Both as one text.
  rain.push(own({ ...key, id: 'pour', title: 'Pour', value: '54+24', combo: true }))
  rain.push(own({ ...key, id: 'stop', title: 'Stop', value: 24 }))
  // Only the game can change this one, but it still does something.
  rain.push(own({ ...key, id: 'dry', title: 'Dry', value: 38, place: 'game' }))
  const { sent } = await open({ mods })
  // The key says it, so its mod shows it only once. Who looks for it still finds it.
  await act(async () => lineOf('Magic Lamp')!.click())
  expect(text('.at-mcm')).toContain('Open')
  expect(text('.at-mcm')).not.toContain('With Shift')
  await type(labelled('Search all settings'), 'with shift')
  expect(text('.at-mcm')).toContain('With Shift')
  await type(labelled('Search all settings'), '')
  await act(async () => lineOf('All keys')!.click())
  const says = (name: string) => row(name).querySelector('kbd')?.textContent
  // Which of the two Shift keys it is does not matter.
  expect(groups()).toEqual([
    ['“L” does 2 things', 'Lamp key', 'Dry'],
    ['“Left Shift + O” does 2 things', 'Open', 'Pour'],
    ['“P” does 2 things', 'Rain key'],
    ['Other keys', 'Stop'],
  ])
  expect([says('Open'), says('Pour'), says('Stop')]).toEqual([
    'Left Shift + O',
    'Right Shift + O',
    'O',
  ])
  expect(row('Open').textContent).toContain('On the same key: O is “Stop” in Quiet Rain.')
  expect(row('Open').querySelector('.back')).toBeNull()
  expect(row('Stop').textContent).not.toContain('Also used')
  expect(row('Stop').textContent).toContain(
    'Left Shift + O is “Open” in Magic Lamp and Right Shift + O is “Pour” in Quiet Rain',
  )
  const hit = (name: string, code: string, type = 'keydown') =>
    act(async () => {
      const event = new KeyboardEvent(type, { code, bubbles: true, cancelable: true })
      row(name).querySelector('button')!.dispatchEvent(event)
    })
  const start = (name: string) => act(async () => row(name).querySelector('button')!.click())
  await start('Open')
  await hit('Open', 'ControlRight')
  expect(row('Open').querySelector('button')!.textContent).toBe('Right Ctrl + …')
  await hit('Open', 'KeyV')
  expect(says('Open')).toBe('Left Ctrl + V')
  await press('Undo Open')
  expect(says('Open')).toBe('Left Shift + O')
  expect(status()).toContain('all saved.')
  await start('Open')
  await hit('Open', 'KeyV')
  expect(says('Open')).toBe('V')
  await act(async () => changed()!.click())
  expect(row('Open').textContent).toContain('Was Left Shift + O. Default: Left Shift + O')
  await act(async () => lineOf('All keys')!.click())
  await start('Pour')
  await hit('Pour', 'ControlLeft')
  await hit('Pour', 'ShiftLeft')
  await hit('Pour', 'F5')
  expect(says('Pour')).toBe('Left Ctrl + Left Shift + F5')
  // Shift alone, and nothing is held with a key that can only be one.
  await start('Pour')
  await hit('Pour', 'ShiftLeft')
  await hit('Pour', 'ShiftLeft', 'keyup')
  expect(says('Pour')).toBe('Left Shift')
  await start('Stop')
  await hit('Stop', 'ShiftLeft')
  expect(says('Stop')).toBe('Left Shift')
  await start('Pour')
  await hit('Pour', 'ShiftLeft')
  await hit('Pour', 'KeyB')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['open', '47'],
    ['openShift', '0'],
    ['stop', '42'],
    ['pour', '42+48'],
  ])
})

test('a double key can be fine, and is a warning again with another key', async () => {
  localStorage.removeItem('atrium.fine-keys')
  const mods = structuredClone(MODS)
  await open({ mods })
  const isWarned = () => !!lineOf('All keys')!.querySelector('.warning')
  expect(isWarned()).toBe(true)
  await act(async () => lineOf('All keys')!.click())
  const before = groups()
  expect(before[0]).toEqual(['“P” does 2 things', 'Rain key'])
  await act(async () => button('This is fine for P')!.focus())
  await press('This is fine for P')
  // The button to take it back is in its place, and has the keyboard.
  expect(document.activeElement).toBe(button('Warn again about P'))
  expect(isWarned()).toBe(false)
  expect(row('Rain key').textContent).not.toContain('Free')
  expect(above('Rain key')).toContain('You said that this is fine.')
  // It only moves once the page is opened again.
  expect(groups()).toEqual(before)
  await act(async () => lines()[0].click())
  await act(async () => lineOf('All keys')!.click())
  expect(groups()).toEqual([['Other keys', 'Lamp key', 'Rain key']])
  const change = async (code: string) => {
    await act(async () => row('Rain key').querySelector('button')!.click())
    await act(async () => {
      const event = new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true })
      row('Rain key').querySelector('button')!.dispatchEvent(event)
    })
  }
  await change('KeyL')
  expect(isWarned()).toBe(true)
  await change('KeyP')
  expect(isWarned()).toBe(false)
  await press('Warn again about the key of Rain key')
  expect(isWarned()).toBe(true)
  expect(localStorage.getItem('atrium.fine-keys')).toBe('[]')
})

test('all keys are ready for the printer, and only on their page', async () => {
  const sheet = () => document.querySelector('.at-paper')
  // The mods are there by name.
  await open({ mods: { ...MODS, mods: [...MODS.mods].reverse() } })
  expect(sheet()).toBeNull()
  await act(async () => lineOf('All keys')!.click())
  expect([...sheet()!.querySelectorAll('h2, li')].map((one) => one.textContent)).toEqual([
    'Skyrim',
    'P Magic',
    'Left Ctrl Sneak',
    'Magic Lamp',
    'L Lamp key',
    'Quiet Rain',
    'P Rain key',
  ])
  expect(button('Print')).toBeTruthy()
  await act(async () => lines()[0].click())
  expect(sheet()).toBeNull()
})

test('a picture of the keyboard shows what is used, and a key in it shows only what it does', async () => {
  const mods = structuredClone(MODS)
  const lamp = mods.mods[0].pages[0].settings
  lamp.push(own({ id: 'x', kind: 'key', title: 'Far', value: '42+34', combo: true }))
  await open({ mods })
  await act(async () => lineOf('All keys')!.click())
  const key = (name: string) =>
    [...document.querySelectorAll<HTMLButtonElement>('.at-keys button')].find(
      (one) => one.textContent === name,
    )!
  expect(['L', 'G', 'P', 'Ctrl', 'H'].map((name) => key(name).dataset.by)).toEqual([
    'mods',
    'mods',
    'twice',
    'game',
    undefined,
  ])
  expect(key('H').disabled).toBe(true)
  expect(key('P').dataset.hint).toBe('P\nMagic, in Skyrim\nRain key, in Quiet Rain')
  expect(key('G').dataset.hint).toBe('G\nLeft Shift + G: Far, in Magic Lamp')
  await act(async () => key('P').click())
  expect(groups()).toEqual([['“P” does 2 things', 'Rain key']])
  expect(above('Rain key')).toContain('Skyrim uses it for “Magic”.')
  await act(async () => key('G').click())
  expect(groups()).toEqual([['Other keys', 'Far']])
  await press('Show all keys')
  expect(groups()).toHaveLength(2)
  // Every row has the same width, or the picture falls apart.
  const sums = [...document.querySelectorAll('.at-keys > div:not(:has(> span))')].map((part) =>
    [...part.querySelectorAll<HTMLElement>('button, i')].reduce(
      (sum, one) => sum + Number(one.style.gridColumn.match(/\d+/)![0]),
      0,
    ),
  )
  expect(sums).toEqual([6 * 60, 6 * 30])
})

test('the keys of ENB are in the picture, and say so if a mod has them too', async () => {
  const mods = structuredClone(MODS)
  const lamp = mods.mods[0].pages[0].settings
  lamp.push(own({ id: 'x', kind: 'key', title: 'Far', value: '54+88', combo: true }))
  lamp.push(own({ id: 'y', kind: 'key', title: 'Near', value: 28 }))
  mods.game.push(
    { title: 'Turn it on or off', key: '42+88', by: 'ENB' },
    { title: 'Open its window', key: '42+28', by: 'ENB' },
    { title: 'Show the frame rate', key: 55, by: 'ENB' },
  )
  await open({ mods })
  await act(async () => lineOf('All keys')!.click())
  const key = (name: string) =>
    [...document.querySelectorAll<HTMLButtonElement>('.at-keys button')].find(
      (one) => one.textContent === name,
    )!
  expect(['F12', 'Enter', '*'].map((name) => key(name).dataset.by)).toEqual([
    'twice',
    'mods',
    'mods',
  ])
  expect(key('Enter').dataset.hint).toBe(
    'Enter\nLeft Shift + Enter: Open its window, in ENB\nNear, in Magic Lamp',
  )
  // Both Shift keys are the same to ENB. Enter alone is another key.
  expect(above('Far')).toContain('ENB uses it for “Turn it on or off”.')
  expect(row('Near').textContent).not.toContain('Also used by')
  await act(async () => key('F12').click())
  expect(groups()).toEqual([['“Right Shift + F12” does 2 things', 'Far']])
  await act(async () => key('Enter').click())
  expect(text('.at-mcm')).toContain('ENB uses Left Shift + Enter for “Open its window”.')
  const paper = [...document.querySelectorAll('.at-paper h2')].map((one) => one.textContent)
  expect(paper).toEqual(['Skyrim', 'ENB', 'Magic Lamp', 'Quiet Rain'])
})

test('a text with known words is a choice, and a clear colour keeps how clear it is', async () => {
  const mods = structuredClone(MODS)
  const lamp = mods.mods[0].pages[0].settings
  const words = ['Hold', 'Press', 'OFF']
  lamp.push(own({ id: 'mode', kind: 'text', title: 'Mode', value: 'HOLD', words }))
  lamp.push(own({ id: 'tint', kind: 'color', title: 'Tint', value: '#918a81ad' }))
  lamp.push(own({ id: 'none', kind: 'color', title: 'None', value: '#00000000' }))
  const { sent } = await open({ mods })
  const select = () => row('Mode').querySelector('select')!
  expect([...select().options].map((one) => one.text)).toEqual([...words, 'Another text'])
  expect(select().selectedOptions[0].text).toBe('Hold')
  const choose = (value: string) =>
    act(async () => {
      select().value = value
      select().dispatchEvent(new Event('change', { bubbles: true }))
    })
  await choose('Press')
  const picker = row('Tint').querySelector<HTMLInputElement>('[type=color]')!
  expect(picker.value).toBe('#918a81')
  await settle(picker, '#102030')
  await settle(row('None').querySelector<HTMLInputElement>('[type=color]')!, '#102030')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['mode', 'Press'],
    ['tint', '#102030ad'],
    ['none', '#102030ff'],
  ])
  await choose('')
  expect(row('Mode').querySelector('input')).toBeTruthy()
})

test('a value that its author warns about says so', async () => {
  const says = (help: string, value: Value, brought: Value, title = 'x') =>
    harmOf(
      own({ id: 'x', kind: 'number', whole: false, title, help, value, default: brought }),
      value,
    )
  const fix = 'fixes the game crashing on startup'
  expect(says(fix, false, true)).toBe('This is off, but it fixes a crash.')
  expect(says(fix, false, null)).toBe('This is off, but it fixes a crash.')
  expect(says(fix, false, false)).toBeUndefined()
  expect(says(fix, true, false)).toBeUndefined()
  expect(says('fixes typo that may cause a crash', true, false)).toBeUndefined()
  const low = 'Slows menus. Values lower than 0.25-0.3 can cause problems and are not recommended.'
  expect(says(low, 0.1, 0.5)).toBe(
    'Its author says: “Values lower than 0.25-0.3 can cause problems and are not recommended.”',
  )
  expect(says(low, 0.4, 0.5)).toBeUndefined()
  // The mod itself came with it, or nobody knows what it came with.
  expect(says(low, 0.1, 0.1)).toBeUndefined()
  expect(says(low, 0.1, null)).toBeUndefined()
  for (const help of [
    'It’s recommended to leave this on auto',
    'this can and will cause crashes with broken plugins',
    'If anything, it might induce lags or crash your game',
    'WARNING: things might stop when you switch windows',
    'Do not change this',
    'Experimental',
  ])
    expect(says(help, 2, 1)).toBe(`Its author says: “${help}”`)
  for (const help of [
    'Followers don’t use torches',
    'How often a lock will break',
    'Enemies can freeze',
    'Prints a line for each crash',
    'Recommended: 60',
  ])
    expect(says(help, 2, 1)).toBeUndefined()

  const mods = structuredClone(MODS)
  const more = { value: true, default: true, help: 'Fixes a crash with lamps' }
  mods.mods[0].pages[1].settings.push(own({ id: 'bFix', kind: 'toggle', ...more, title: 'Fix' }))
  await open({ mods })
  expect(lines()[0].querySelector('.warning')).toBeNull()
  await press('Names')
  await press('Fix')
  expect(row('Fix').textContent).toContain('This is off, but it fixes a crash.')
  expect(lines()[0].querySelector('.warning')!.textContent).toBe('Its author warns about a value')
  expect(lines()[1].querySelector('.warning')).toBeNull()
})

test('two keys that the author of a mod made the same are no mistake', async () => {
  const mods = structuredClone(MODS)
  const lamp = mods.mods[0].pages[0].settings
  const one = { kind: 'key', value: 34, default: 34 } as const
  lamp.push(own({ ...one, id: 'iNext', title: 'Next page' }))
  lamp.push(own({ ...one, id: 'iLarge', title: 'Larger' }))
  const two = { kind: 'key', value: 35 } as const
  lamp.push(own({ ...two, id: 'iOld', title: 'Old key', default: 35 }))
  lamp.push(own({ ...two, id: 'iNew', title: 'New key', default: 36 }))
  lamp.push(own({ ...two, id: 'iA', title: 'Key A', value: 46, default: null }))
  lamp.push(own({ ...two, id: 'iB', title: 'Key B', value: 46, default: null }))
  // Two authors did not ask each other.
  lamp.push(own({ ...two, id: 'iC', title: 'Key C', value: 47, default: 47 }))
  const rain = mods.mods[1].pages[0].settings
  rain.push(own({ ...two, id: 'iD', title: 'Key D', value: 47, default: 47 }))
  await open({ mods })
  await act(async () => lineOf('All keys')!.click())
  expect(groups().slice(0, 4)).toEqual([
    ['“C” does 2 things', 'Key A', 'Key B'],
    ['“H” does 2 things', 'Old key', 'New key'],
    ['“P” does 2 things', 'Rain key'],
    ['“V” does 2 things', 'Key C', 'Key D'],
  ])
  expect(row('Larger').textContent).not.toContain('Also')
  // With a third one from another mod, all of them are named.
  const change = async (name: string, code: string) => {
    await act(async () => row(name).querySelector('button')!.click())
    await act(async () => {
      const event = new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true })
      row(name).querySelector('button')!.dispatchEvent(event)
    })
    await wait()
  }
  await change('Rain key', 'KeyG')
  const all = 'Also used by Magic Lamp (“Next page”) and Magic Lamp (“Larger”)'
  expect(row('Rain key').textContent).toContain(all)
  expect(row('Larger').textContent).toContain('Also used by Quiet Rain (“Rain key”).')
  // Somebody who changes one to the other can have made a mistake.
  await change('Rain key', 'KeyB')
  await change('Lamp key', 'KeyG')
  expect(row('Larger').textContent).toContain('Also used by Magic Lamp (“Lamp key”)')
})

test('no key is called free if those of Skyrim are not known', async () => {
  const mods = structuredClone({ ...MODS, game: [] })
  mods.mods[0].pages[0].settings.push(own({ id: 'iB', kind: 'key', title: 'Other key', value: 25 }))
  await open({ mods })
  await act(async () => lineOf('All keys')!.click())
  expect(groups()[0]).toEqual(['“P” does 2 things', 'Other key', 'Rain key'])
  expect(row('Rain key').textContent).not.toContain('Free')
})

test('the search looks through all mods', async () => {
  await open()
  await type(labelled('Search all settings'), 'DROPS')
  expect(mods()).toEqual(['Quiet Rain1'])
  expect(document.querySelectorAll('.at-mcm li')).toHaveLength(1)
  // The name of a mod finds all of its settings, on every page.
  await type(labelled('Search all settings'), 'magic')
  expect(mods()).toEqual(['Magic Lamp7'])
  expect(document.querySelectorAll('.at-mcm li')).toHaveLength(7)
  // Its name and a setting together.
  await type(labelled('Search all settings'), 'lamp size')
  expect(mods()).toEqual(['Magic Lamp1'])
  await type(labelled('Search all settings'), 'nothing has this')
  expect(text('.at-bench')).toContain('No settings match.')
  await type(labelled('Search all settings'), '')
  expect(mods()).toHaveLength(2)
  expect(text('.at-bench nav > p')).toBe('1 file cannot be read')
  expect(text('.at-mcm')).toContain('Same in all profiles.')
})

test('a mod is found by the name that its menu has, the one in Atrium, and the one of its file', async () => {
  const mods = structuredClone(MODS)
  const one = mods.mods[0]!
  mods.mods = [
    { ...one, name: 'cookery_mcm', title: 'CACO', from: 'Complete Cooking' },
    { ...one, name: 'po3_Tweaks.ini', title: 'Tweaks of a friend' },
    { ...one, name: 'Moss', title: 'Moss' },
  ]
  await open({ mods })
  const find = document.querySelector<HTMLInputElement>('.at-lograil input')!
  const names = () =>
    [...document.querySelectorAll('.cats .ln > span')].map((name) => name.textContent)
  for (const [query, expected] of [
    ['caco', 'CACO'],
    ['complete cook', 'CACO'],
    ['po3_tweaks.ini', 'Tweaks of a friend'],
  ]) {
    await type(find, query!)
    expect(names()).toEqual([expected])
  }
  await type(find, 'cookery_mcm')
  expect(names()).toEqual([])
  await type(find, '')
  expect(lineOf('CACO')!.dataset.hint).toBe('From the mod “Complete Cooking”')
  expect(lineOf('Tweaks of a friend')!.dataset.hint).toBe('po3_Tweaks.ini')
  expect(lineOf('Moss')!.dataset.hint).toBeUndefined()
})

test('many mods can be looked at by their category in Library, and the search finds it', async () => {
  const mods = structuredClone(MODS)
  const [lamp, rain] = mods.mods
  const more = Array.from({ length: 11 }, (_, i) => ({
    ...{ ...rain, name: `Moss${i}.ini`, title: `Moss ${i}` },
    category: i < 9 ? 'Immersion' : undefined,
  }))
  const names = () => lines().map((ln) => ln.querySelector('span')!.textContent)
  const choice = () => document.querySelector<HTMLSelectElement>('.at-lograil select')
  const choose = (name: string) =>
    act(async () => {
      choice()!.value = name
      choice()!.dispatchEvent(new Event('change', { bubbles: true }))
    })
  mods.mods = [{ ...lamp, category: 'Lamps and Light' }, { ...rain, category: 'Weather' }, ...more]
  await open({ mods })
  expect([...choice()!.options].map((one) => one.text)).toEqual([
    ...['All mods', 'Immersion (9)', 'Lamps and Light (1)', 'Weather (1)', 'Other (2)'],
  ])
  await act(async () => lineOf('Magic Lamp')!.click())
  await choose('Weather')
  expect(names()).toEqual(['Quiet Rain'])
  expect(text('.at-logbar h2')).toBe('Quiet Rain')
  // What is there for all mods does not go.
  expect(lineOf('Changed')).toBeTruthy()
  await type(labelled('Search all settings'), 'lamp key')
  expect(text('.at-mcm')).toBe('Nothing in “Weather” matches, but 1 other mod does.')
  await type(labelled('Search all settings'), '')
  // The one that was open before is open again.
  await choose('')
  expect(text('.at-logbar h2')).toBe('Magic Lamp')
  // The category comes after names, and before what only an explanation has.
  await type(labelled('Search all settings'), 'light')
  expect(names()).toEqual(['Magic Lamp'])
  await type(labelled('Search all settings'), 'weather key')
  expect(names()).toEqual(['Quiet Rain'])
  expect(document.querySelectorAll('.at-mcm li')).toHaveLength(1)
  await type(labelled('Search all settings'), 'immersion')
  expect(names()).toHaveLength(9)
})

test('a few mods need no choice of a category', async () => {
  const mods = structuredClone(MODS)
  mods.mods[0].category = 'Weather'
  await open({ mods })
  expect(document.querySelector('.at-lograil select')).toBeNull()
})

test('what has the name that somebody searches is above what only mentions it', async () => {
  const mods = structuredClone(MODS)
  mods.mods[1].pages[0].settings[0].title = 'Light at night'
  await open({ mods })
  await type(labelled('Search all settings'), 'light')
  const lines = [...document.querySelectorAll('.at-bench .cats .ln')]
  expect(lines.map((line) => line.textContent)).toEqual(['Quiet Rain1', 'Magic Lamp1'])
  expect(text('.at-mcm')).toContain('Light at night')
})

test('changed settings can be saved as a mod', async () => {
  let made: () => SettingsMod = () => ({
    name: 'Settings of Default',
    files: 2,
    lists: [],
    private: [],
  })
  await open({ made: () => made() })
  await press('Lamp burns')
  await act(async () => changed()!.click())
  // It would not have what is not saved.
  expect(button('Make a mod')!.dataset.hint).toBe('Save your changes first')
  expect(button('Make a mod')!.disabled).toBe(true)
  await press('Undo changes')
  await press('Make a mod')
  // The window stays open and says it itself, because nothing behind it can be pressed.
  expect(text('.at-bench .at-note')).toContain('Made the mod “Settings of Default”')
  const where = 'It is in your list of mods now, with 2 files with changed settings.'
  expect(text('.at-bench .at-note')).toContain(where)
  expect(document.querySelectorAll('.at-note')).toHaveLength(1)
  expect(text('body')).not.toContain('Not in it')
  expect(button('Show files')).toBeUndefined()
  made = () => ({ name: 'Mine', files: 1, lists: [], private: ['SKSE/Plugins/Talk.ini'] })
  await press('Make a mod')
  expect(text('body')).toContain('Not in it: SKSE/Plugins/Talk.ini, because of a key')
  expect(button('Show files')).toBeUndefined()
  made = () => ({
    name: 'Mine',
    files: 1,
    lists: [],
    private: ['1.ini', '2.ini', '3.ini', '4.ini'],
  })
  await press('Make a mod')
  expect(text('body')).toContain('Not in it: 1.ini, 2.ini and 2 more, because of a key')
  expect(button('Show files')).toBeTruthy()
  made = () => ({ name: 'Mine', files: 0, lists: ['outfits', 'clothing', 'looks'], private: [] })
  await press('Make a mod')
  const three = 'Outfit builder, NPC clothing and NPC looks'
  expect(text('body')).toContain(`now, with your choices in ${three}.`)
  expect(text('body')).not.toContain('0 files')
  made = () => ({ name: 'Mine', files: 1, lists: ['looks'], private: [] })
  await press('Make a mod')
  expect(text('body')).toContain('1 file with changed settings and your choices in NPC looks.')
  made = () => {
    throw { code: 'NO_CHANGED_SETTINGS', message: 'All settings are as the mods brought them.' }
  }
  await press('Make a mod')
  expect(text('.at-bench')).toContain('All settings are as the mods brought them.')
  expect(button('Make a mod')!.disabled).toBe(false)
  await act(async () => lineOf('Magic Lamp')!.click())
  await press('Lamp burns')
  expect(status()).toBe('1 change. Save to use it from the next launch.')
})

test('it is a window that Tools and its pin open, and that closes without losing anything', async () => {
  const { sent, answer } = await open({ slow: true, refuse: 'iDrops: From 0 to 9.' })
  await act(async () => lines()[1].click())
  const field = row('Drops').querySelector('input')!
  await act(async () => field.focus())
  await type(field, '99')
  const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
  await act(async () => field.dispatchEvent(escape))
  // The dialog stays, and only the text goes back.
  expect([escape.defaultPrevented, field.value]).toEqual([true, '3'])
  await enter(field, '99')
  await press('Save')
  await wait()
  await press('Close')
  expect(document.querySelector('.at-bench')).toBeNull()
  expect(sent).toHaveLength(1)
  await answer()
  await wait()
  expect(text('.at-note')).toContain('Not everything is saved in Mod settings')
  expect(text('.at-note')).toContain('From 0 to 9.')

  await press('Pin Mod settings')
  const pins = () =>
    [...document.querySelectorAll('.at-pins button')].map((pin) => pin.getAttribute('aria-label'))
  expect(pins()).toEqual(['Purge mods', 'Run Mod settings'])
  await visit('mods')
  await press('Run Mod settings')
  expect(row('Lamp burns')).toBeTruthy()
  await press('Close')
  await visit('tools')
  await press('Pin Purge mods')
  expect(pins()).toEqual(['Run Mod settings'])
})

test('what was changed before can still be undone after the window was closed', async () => {
  const mods = structuredClone(MODS)
  const [lamp] = mods.mods.map(({ pages }) => pages[0].settings)
  const { sent } = await open({ mods })
  const early = () =>
    [...document.querySelectorAll<HTMLElement>('.at-bench .ln')].find((ln) =>
      ln.textContent!.startsWith('Earlier changes'),
    )
  const again = async () => {
    await press('Close')
    await openMenus()
    await wait(100)
  }
  await act(async () => lines()[1].click())
  await enter(row('Drops').querySelector('input')!, '4')
  await enter(row('Drops').querySelector('input')!, '6')
  await act(async () => lines()[0].click())
  await press('Lamp burns')
  // Until they are saved, the window itself has Undo for these.
  expect(early()).toBeUndefined()
  await saveAll()
  expect(early()!.textContent).toBe('Earlier changes2')
  await again()
  expect(early()!.textContent).toBe('Earlier changes2')
  await act(async () => early()!.click())
  expect(text('.at-logbar h2')).toBe('Earlier changes')
  expect(groups()).toEqual([[undefined, 'Lamp burns', 'Drops']])
  expect(row('Lamp burns').textContent).toMatch(/Magic Lamp\s*Was On until \d+ \w+, \d\d:\d\d/)
  // What it was before the first of both changes.
  expect(row('Drops').textContent).toContain('Was 3 until')
  sent.length = 0
  await press('Undo Drops')
  // It stays below the mouse, but there is nothing left to undo.
  expect(row('Drops').querySelector('input')!.value).toBe('3')
  expect(button('Undo Drops')).toBeUndefined()
  expect(early()!.textContent).toBe('Earlier changes1')
  await saveAll()
  expect(sent).toEqual([{ name: 'Rain.ini', id: 'iDrops:Main', value: '3' }])
  // One whose mod is gone, and one of another profile, cannot be undone here.
  lamp.shift()
  const kept = JSON.parse(localStorage.getItem('atrium.changed-settings')!) as object[]
  kept.push({ ...kept[0], profile: 'other', value: 8 })
  localStorage.setItem('atrium.changed-settings', JSON.stringify(kept))
  await again()
  await act(async () => early()!.click())
  expect(groups()).toEqual([[undefined, 'Drops']])
  expect(row('Drops').textContent).toContain('Was 6 until')
})

test('what the game changed can be undone too', async () => {
  const mods = structuredClone(MODS)
  mods.mods.push(structuredClone(FROST))
  const [lamp, rain] = mods.mods.map(({ pages }) => pages[0].settings)
  const [burns, size, shape] = lamp
  const { sent } = await open({ mods })
  const play = async (change: () => void) => {
    await press('Close')
    change()
    await openMenus()
    await wait(100)
  }
  expect(lineOf('Earlier changes')).toBeUndefined()
  await play(() => {
    burns.value = false
    shape.value = 0
    // The next save has other values anyway.
    mods.mods.at(-1)!.pages[0].settings[0].value = false
  })
  expect(lineOf('Earlier changes')!.textContent).toBe('Earlier changes2')
  await act(async () => lineOf('Magic Lamp')!.click())
  await enter(row('Size').querySelectorAll('input')[1], '2')
  await saveAll()
  await act(async () => lineOf('Earlier changes')!.click())
  expect(groups()).toEqual([
    ['In the game, or by hand', 'Shape', 'Lamp burns'],
    ['In Atrium', 'Size'],
  ])
  expect(row('Shape').querySelector('span.muted')!.textContent).toBe('Magic Lamp\nWas Square')
  sent.length = 0
  await press('Undo Lamp burns')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([['bOn', 'true']])
  // A new version of a mod brings new values, and nobody changed these.
  await play(() => {
    size.default = 2.5
    shape.value = 1
    rain[0].value = rain[0].value === 5 ? 6 : 5
  })
  await act(async () => lineOf('Earlier changes')!.click())
  expect(groups()[0]).toEqual(['In the game, or by hand', 'Drops'])
  // Something that changes in each game is only one line.
  for (const value of [7, 8]) await play(() => (rain[0].value = value))
  await act(async () => lineOf('Earlier changes')!.click())
  expect(groups()[0]).toEqual(['In the game, or by hand', 'Drops'])
  expect(row('Drops').textContent).toContain('Was 7')
})

test('nobody changed a number that Atrium knows as a switch now', async () => {
  const one = { id: 'iOn:Main', title: 'Glow', place: 'plugin' as const, default: null }
  const mods = only([own({ ...one, kind: 'number', value: 1 })])
  await open({ mods })
  for (const [value, expected] of [
    [true, undefined],
    [false, 'Earlier changes1'],
  ] as const) {
    await press('Close')
    mods.mods[0].pages[0].settings = [own({ ...one, kind: 'toggle', value })]
    await openMenus()
    await wait(100)
    expect(lineOf('Earlier changes')?.textContent).toBe(expected)
  }
  await act(async () => lineOf('Earlier changes')!.click())
  expect(row('Glow').textContent).toContain('Was On')
})

test('nobody changed a text that Atrium knows as a colour or a number now', async () => {
  const one = { id: 'a', title: 'Glow', group: 'Lamp', place: 'plugin' as const, default: null }
  const two = { ...one, id: 'b', title: 'Size' }
  const text = { kind: 'text', value: '0xFF8000' } as const
  const mods = only([own({ ...one, ...text }), own({ ...two, ...text, value: '0x1F' })])
  await open({ mods })
  for (const [value, expected] of [
    ['#ff8000', undefined],
    ['#ff0000', 'Earlier changes1'],
  ]) {
    await press('Close')
    mods.mods[0].pages[0].settings = [
      own({ ...one, kind: 'color', value: value! }),
      own({ ...two, kind: 'number', whole: true, value: 31 }),
    ]
    await openMenus()
    await wait(100)
    expect(lineOf('Earlier changes')?.textContent).toBe(expected)
  }
  await act(async () => lineOf('Earlier changes')!.click())
  expect(row('Glow').textContent).toContain('Lamp\nWas #ff8000')
})

test('settings of another profile can be taken over', async () => {
  const there: Theirs[] = [
    { name: 'lamp', id: 'bOn', value: false },
    { name: 'Lamp', id: 'fSize', value: 1.5 },
    { name: 'Lamp', id: 'iShape', value: 0 },
    // Only the game can change this one, and nobody here has that mod.
    { name: 'Lamp', id: 'bFollow', value: true },
    { name: 'Snow', id: 'bOn', value: true },
    { name: 'Rain.ini', id: 'iDrops:Main', value: 9 },
  ]
  const mods = structuredClone(MODS)
  mods.mods[0].pages[0].settings.at(-1)!.value = false
  const { sent } = await open({ mods, others: { Quest: there } })
  const line = () => lineOf('From another profile')
  await act(async () => line()!.click())
  await wait()
  expect(text('.at-mcm h3')).toBe('3 settings of Quest are different')
  expect(groups().slice(1)).toEqual([
    ['Magic Lamp', 'Lamp burns', 'Shape'],
    ['Quiet Rain', 'Drops'],
  ])
  expect(row('Shape').querySelector('.kept')!.textContent).toBe('Use Round')
  await press('Use Off for Lamp burns')
  // It stays below the mouse, and can go back.
  expect(text('.at-mcm h3')).toBe('2 settings of Quest are different')
  expect(labelled('Use Off for Lamp burns')).toHaveProperty('disabled', true)
  await press('Undo Lamp burns')
  await press('Use all')
  await wait()
  expect(text('.at-mcm h3')).toBe('As in Quest now')
  expect(button('Use all')).toHaveProperty('disabled', true)
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['bOn', 'false'],
    ['iShape', '0'],
    ['iDrops:Main', '9'],
  ])
  await type(query<HTMLInputElement>('.at-bench [type=search]'), 'rain')
  expect(line()).toBeUndefined()
})

test('what an update changed and nobody chose can be taken over', async () => {
  const mods = structuredClone(MODS)
  const [on, size] = mods.mods[0].pages[0].settings
  Object.assign(on, { default: false, stale: true })
  Object.assign(size, { default: 2, stale: true })
  // Only the game can change it, so nothing here can take its new value.
  Object.assign(mods.mods[0].pages[0].settings.at(-1)!, { default: true, stale: true })
  Object.assign(mods.mods[1].pages[0].settings[0], { stale: true })
  const { sent } = await open({ mods })
  const line = () => lineOf('New from updates')!
  expect(line().textContent).toBe('New from updates3')
  await act(async () => line().click())
  expect(text('.at-mcm h3')).toBe('3 settings with a new default')
  expect(groups().slice(1)).toEqual([
    ['Magic Lamp', 'Lamp burns'],
    ['Magic Lamp · Light', 'Size'],
    ['Quiet Rain', 'Drops'],
  ])
  expect(row('Size').textContent).not.toContain('Reset')
  await press('Use 2 for Size')
  expect(line().textContent).toBe('New from updates2')
  await press('Use all')
  await wait()
  expect(text('.at-mcm h3')).toBe('All new defaults are in use')
  expect(button('Use all')).toHaveProperty('disabled', true)
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['bOn', 'false'],
    ['fSize', '2'],
    ['iDrops:Main', '5'],
  ])
  // After the next look into the files, there is nothing new any more.
  for (const setting of mods.mods.flatMap(({ pages }) => pages[0].settings)) delete setting.stale
  await act(async () => dispatchEvent(new Event('focus')))
  await wait(50)
  expect(line()).toBeUndefined()
})

test('a setting that does nothing now is off, and says which switch it needs', async () => {
  const mods = structuredClone(MODS)
  const [, size, , glow, key, follows] = mods.mods[0].pages[0].settings
  size.needs = 'bOn'
  glow.needs = { not: 'bOn' }
  key.needs = 'bOn'
  follows.needs = { not: 'bOn' }
  // The other mod uses the same key.
  Object.assign(mods.mods[1].pages[0].settings[1], { value: 38 })
  await open({ mods })
  await act(async () => lineOf('Magic Lamp')!.click())
  const control = (name: string) => row(name).querySelector('input, button') as HTMLInputElement
  const off = () => ['Lamp burns', 'Size', 'Glow', 'Lamp key'].map((name) => control(name).disabled)
  expect(off()).toEqual([false, false, true, false])
  expect(row('Glow').textContent).toContain('Only with “Lamp burns” off')
  expect(row('Follows').textContent).not.toContain('Only with')
  expect(row('Lamp key').textContent).toContain('Also used by Quiet Rain (“Rain key”)')
  await press('Lamp burns')
  expect(off()).toEqual([false, true, false, true])
  expect(row('Size').textContent).toContain('Only with “Lamp burns” on')
  const about = row('Size').querySelector('input')!.getAttribute('aria-describedby')!.split(' ')
  const said = about.map((id) => document.getElementById(id)!.textContent)
  expect(said).toEqual(['Of the light', 'Only with “Lamp burns” on'])
  // A key that does nothing is in nobody's way, but it can go back to its default.
  expect(row('Lamp key').textContent).not.toContain('Also')
  expect(button('Reset Size')).toHaveProperty('disabled', false)
})

test('a key that is off now is in nobody’s way, but nobody calls it free', async () => {
  const mods = structuredClone(MODS)
  const [lamp, rain] = mods.mods.map(({ pages }) => pages[0].settings)
  Object.assign(lamp[4], { value: 34, needs: { not: 'bOn' } })
  const one = { kind: 'key', needs: { not: 'bOn' } } as const
  lamp.push(own({ ...one, id: 'iMagic', title: 'Magic key', value: 29 }))
  rain.push(own({ id: 'iG', kind: 'key', title: 'Other key', value: 34 }))
  await open({ mods })
  await act(async () => lineOf('All keys')!.click())
  const before = groups()
  expect(before[0]).toEqual(['“P” does 2 things', 'Rain key'])
  expect(lineOf('All keys')!.textContent).toContain('A key does two things')
  // The switch of Magic Lamp is on, so its key G does nothing.
  expect(row('Rain key').textContent).toContain('Free: HVB')
  expect(row('Other key').textContent).not.toContain('Also')
  await act(async () => lineOf('Magic Lamp')!.click())
  await press('Lamp burns')
  await act(async () => lineOf('All keys')!.click())
  expect(row('Lamp key').textContent).toContain('Also used by Quiet Rain (“Other key”)')
  expect(row('Magic key').textContent).toContain('Also used by Skyrim (“Sneak”)')
  // Everything stays where it is until the window opens again.
  expect(groups()).toEqual(before)
})

test('a number whose file says what it means can be chosen by its name', async () => {
  const mods = structuredClone(MODS)
  const drops = mods.mods[1].pages[0].settings[0]
  const names: [number, string][] = [
    [1, 'Off'],
    [2, 'Only outside'],
    [3, 'Everywhere'],
  ]
  Object.assign(drops, { names, default: 2 })
  const { sent } = await open({ mods })
  await act(async () => lineOf('Quiet Rain')!.click())
  const list = () => row('Drops').querySelector('select')!
  const field = () => row('Drops').querySelector('input')
  const choose = (value: string) =>
    act(async () => {
      list().value = value
      list().dispatchEvent(new Event('change', { bubbles: true }))
    })
  expect(list().selectedOptions[0].text).toBe('Everywhere')
  expect(field()).toBeNull()
  await choose('1')
  expect(list().selectedOptions[0].text).toBe('Off')
  // The file does not have to know all of them.
  await choose('')
  expect(document.activeElement).toBe(field())
  await act(async () => field()!.blur())
  expect(list().selectedOptions[0].text).toBe('Off')
  await choose('')
  await type(field()!, '7')
  await act(async () => field()!.blur())
  expect(field()!.value).toBe('7')
  await saveAll()
  expect(sent.map(({ value }) => value)).toEqual(['7'])
  await press('Close')
  await openMenus()
  await wait(100)
  await act(async () => lineOf('Earlier changes')!.click())
  expect(row('Drops').textContent).toContain('Was Everywhere until')
  await press('Undo Drops')
  expect(list().selectedOptions[0].text).toBe('Everywhere')
})

test('a number whose file says its limits has a slider, but can be any other', async () => {
  const mods = structuredClone(MODS)
  Object.assign(mods.mods[1].pages[0].settings[0], { limits: { min: 0, max: 10, step: 1 } })
  const { sent } = await open({ mods })
  await act(async () => lineOf('Quiet Rain')!.click())
  const slider = () => row('Drops').querySelector<HTMLInputElement>('[type=range]')
  const field = () => row('Drops').querySelector<HTMLInputElement>('.t-path')!
  expect([slider()!.min, slider()!.max, slider()!.value]).toEqual(['0', '10', '3'])
  await act(async () => field().focus())
  await type(field(), '12')
  await act(async () => field().blur())
  expect(field().value).toBe('12')
  expect(slider()).toBeNull()
  await act(async () => field().focus())
  await type(field(), '-1')
  await act(async () => field().blur())
  expect(slider()).toBeNull()
  await saveAll()
  expect(sent.map(({ value }) => value)).toEqual(['-1'])
})

test('a long explanation opens on demand, and lines cut by hand are joined', async () => {
  const mods = structuredClone(MODS)
  const [drops, key] = mods.mods[1].pages[0].settings
  const line = 'How many drops there are in one second of rain, if it rains'
  drops.help = line + '\nat all.\n1 = few\n2 = many'
  const list = 'Where it rains, one line for each of these places here'
  drops.help += '\n' + list + '\nWindhelm\nor nowhere'
  key.help = (line + '.\n').repeat(9)
  await open({ mods })
  await act(async () => lineOf('Quiet Rain')!.click())
  expect(row('Drops').textContent).toContain(
    line + ' at all.\n1 = few\n2 = many\n' + list + '\nWindhelm\nor nowhere',
  )
  expect(row('Drops').querySelector('.more')).toBeNull()
  // As in the game, the page has no room for it. The line below has.
  expect(row('Rain key').querySelector('.more')).toBeNull()
  await type(labelled('Search all settings'), 'rain')
  const short = () => row('Rain key').querySelector('[data-short]')
  expect(short()).not.toBeNull()
  await press('More about Rain key')
  expect(short()).toBeNull()
  await press('Less about Rain key')
  expect(short()).not.toBeNull()
})

test('what a setting needs is said in few words', () => {
  const switches: Record<string, Value> = { a: false, b: true, c: false, d: null }
  const of = (id: string) => (id in switches ? { title: id, value: switches[id] } : undefined)
  const not = (needs: Needs): Needs => ({ not: needs })
  const all = (...needs: Needs[]): Needs => not({ any: needs.map(not) })
  const cases: [Needs, string | undefined][] = [
    ['a', 'Only with “a” on'],
    ['b', undefined],
    [not('b'), 'Only with “b” off'],
    [not('a'), undefined],
    [{ any: ['a', 'c'] }, 'Only with “a” on or “c” on'],
    [{ any: ['a', 'b'] }, undefined],
    // Only those that are missing.
    [all('a', 'b', 'c'), 'Only with “a” on and “c” on'],
    [all('b', not('b')), 'Only with “b” off'],
    [all('b', { any: ['a', 'c'] }), 'Only with “a” on or “c” on'],
    // Nobody knows the last ones.
    [all('a', 'd', null, 'gone'), 'Only with “a” on'],
    [all('b', 'd'), undefined],
    [{ any: ['a', 'd'] }, undefined],
    [null, undefined],
    [not('gone'), undefined],
    [false, 'Its mod has switched it off'],
    [true, undefined],
  ]
  for (const [needs, words] of cases) expect(wanting(needs, of)).toBe(words)
  expect(wanting(undefined, of)).toBeUndefined()
})

test('whoever went back to the old value is not asked again', async () => {
  const mods = structuredClone(MODS)
  const [on, size] = mods.mods[0].pages[0].settings
  Object.assign(on, { default: false, stale: true })
  Object.assign(size, { default: 2, stale: true })
  Object.assign(mods.mods[1].pages[0].settings[0], { stale: true })
  const { name } = mods.mods[0]
  const before = (id: string, value: unknown, profile = 'default') => ({
    at: 1,
    profile,
    id: name + '\n' + id,
    value,
  })
  const log = [
    before(on.id, on.value),
    // The new value of an earlier update was taken over here.
    before(size.id, 0.5),
    { ...before('iDrops:Main', 3, 'other'), id: mods.mods[1].name + '\niDrops:Main' },
  ]
  localStorage.setItem('atrium.changed-settings', JSON.stringify(log))
  await open({ mods })
  const line = lineOf('New from updates')!
  await act(async () => line.click())
  expect(groups().slice(1)).toEqual([
    ['Magic Lamp · Light', 'Size'],
    ['Quiet Rain', 'Drops'],
  ])
})

test('with more than two profiles, somebody says which one is meant', async () => {
  const one = (value: number) => [{ name: 'Rain.ini', id: 'iDrops:Main', value }]
  let slow: Promise<void> | undefined
  await open({ others: { Quest: one(3), Winter: one(8) }, theirs: () => slow })
  await act(async () => lineOf('From another profile')!.click())
  expect(text('.at-mcm .t-body')).toContain('Choose a profile')
  await press('Quest')
  await wait()
  expect(text('.at-mcm > .t-body')).toBe('Nothing is different in Quest.')
  await press('Winter')
  await wait()
  expect(button('Winter')!.getAttribute('aria-pressed')).toBe('true')
  expect(row('Drops').querySelector('.kept')!.textContent).toBe('Use 8')
  // What one of them has does not stay there for the other.
  let go = () => {}
  slow = new Promise((resolve) => (go = resolve))
  await press('Quest')
  expect(text('.at-mcm > .t-body')).toBe('Reading the settings of Quest')
  expect(document.querySelector('.at-mcm > [role=progressbar]')).not.toBeNull()
  expect(row('Drops')).toBeUndefined()
  await act(async () => go())
})

/** Only the window, with these settings, at this place. */
async function alone(mods: ModSettings, at: string, off?: string) {
  await open()
  const host = document.body.appendChild(document.createElement('div'))
  const ask = (async () => structuredClone(mods)) as Desk['ask']
  const nothing = () => {}
  const same = async () => ({ id: 'default', revision: 0 })
  const shown = { profile: await profile(), installed: { deployed: { id: 'default' } } }
  const window = (
    <ModSettingsWindow
      {...(shown as unknown as Pick<
        ComponentProps<typeof ModSettingsWindow>,
        'profile' | 'installed'
      >)}
      {...{
        save: same,
        refresh: same,
        tell: nothing,
        close: nothing,
        supply: () => null,
        repaired: nothing,
      }}
      deploy={{ off, go: nothing }}
      others={[]}
      desk={{ ...desk, ask }}
      at={at}
    />
  )
  await act(async () => createRoot(host).render(window))
  await wait(100)
  return host
}

test('it opens with the search for one setting', async () => {
  const host = await alone(MODS, 'iDrops:Main')
  expect(host.querySelector<HTMLInputElement>('input[type=search]')!.value).toBe('iDrops:Main')
  const names = [...host.querySelectorAll('.at-mcm li label')].map((label) => label.textContent)
  expect(names).toEqual(['Drops'])
  host.remove()
})

test('new settings of an update are marked, and go into the file with the others', async () => {
  const mods = structuredClone(MODS)
  const fresh = { kind: 'number', whole: true, place: 'plugin', missing: true } as const
  const rain = mods.mods[1].pages[0].settings
  rain.push(own({ ...fresh, id: 'iWind', value: 4, default: 4 }))
  rain.push(own({ ...fresh, id: 'iFog', value: 1, default: 1 }))
  const { sent, lists } = await open({
    mods,
    list: async () => rain.forEach((setting) => delete setting.missing),
  })
  await act(async () => lines()[1].click())
  const marked = () =>
    ['Drops', 'Wind', 'Fog'].map((name) => row(name).textContent!.includes('New in this version'))
  expect(marked()).toEqual([false, true, true])
  await enter(row('Drops').querySelector('input')!, '4')
  await enter(row('Wind').querySelector('input')!, '7')
  expect(lists()).toBe(1)
  await saveAll()
  expect(sent.map(({ id, missing }) => [id, missing])).toEqual([
    ['iDrops:Main', undefined],
    ['iWind', true],
  ])
  expect(lists()).toBe(2)
  expect(marked()).toEqual([false, false, false])
})

test('while Skyrim runs, changes wait, and the window needs a deploy', async () => {
  await open()
  const live = { id: 1, game: true, subject: 'Skyrim', hung: false, processes: [] }
  const ask = (async (type: string, body: object) => {
    if (type === 'modSettings') return MODS
    if (type === 'openRuns') return [live]
    return desk.ask(type as never, body as never)
  }) as Desk['ask']
  await mount({ desk: { ...desk, ask } })
  await wait(200)
  await openMenus()
  await wait(100)
  await press('Lamp burns')
  expect(row('Lamp burns').dataset.changed).toBe('true')
  expect(status()).toBe('Close Skyrim to save your changes.')
  expect(button('Save')!.disabled).toBe(true)
  await press('Close')

  const { id } = bridge({ deployment: { type: 'preview', target: null } }) as { id: string }
  bridge({ deployment: { type: 'apply', id } })
  await mount({ desk: { ...desk, ask } })
  await openMenus()
  expect(text('.at-bench')).toContain('Deploy Default to see its settings.')
  expect(button('Deploy')!.disabled).toBe(true)
})

test('it works with the library and a program, from the file and back into it', async () => {
  const details = { name: 'Quiet Rain', version: '1.0', category: '', author: '' }
  const files = [['SKSE/Plugins/Rain.ini', [...Buffer.from('iDrops=3')]]]
  const { variantId } = bridge({ fixture: 1, details, files }) as { variantId: string }
  await dispatch({
    type: 'save',
    target: { id: 'default', revision: 1 },
    rows: [{ variantId, enabled: true }],
  })
  const { folder } = bridge({ deployment: { type: 'choose' } }) as { folder: string }
  mkdirSync(join(folder, 'MCM', 'Settings'), { recursive: true })
  writeFileSync(join(folder, 'MCM', 'Settings', 'Oak.ini'), 'bLeaves=0')
  await mount()
  await wait(200)
  await openMenus()
  // It deploys first and is back with the settings.
  await press('Deploy')
  await until(() => document.querySelector('.at-mcm'))
  expect(mods()).toEqual(['Oak1', 'Quiet Rain1'])
  await act(async () => lines()[1].click())
  await enter(row('Drops').querySelector('input')!, '9')
  await press('Save')
  await wait(500)
  const file = join(folder, 'SKSE', 'Plugins', 'Rain.ini')
  expect(readFileSync(file, 'utf8')).toBe('iDrops=9')
  await act(async () => changed()!.click())
  await press('Make a mod')
  await wait(300)
  expect(text('body')).toContain('2 files with changed settings')
  const { variants } = await dispatch({ type: 'load' })
  expect(variants.map(({ name }) => name).sort()).toEqual(['Quiet Rain', 'Settings of Default'])
  expect((await profile()).rows.at(-1)!.enabled).toBe(true)
  // It goes on with the profile as it is now.
  await openMenus()
  await wait(300)
  await act(async () => lines()[1].click())
  expect(row('Drops').querySelector('input')!.value).toBe('9')
  await enter(row('Drops').querySelector('input')!, 'refuse')
  await press('Save')
  await wait(500)
  expect(row('Drops').textContent).toContain('Not this value.')
  await press('Undo Drops')
  await press('Reset Drops')
  await press('Save')
  await wait(500)
  expect(readFileSync(file, 'utf8')).toBe('iDrops=3')

  // One press puts the part for the game into the profile, deploys it and comes back to its page.
  await act(async () => lineOf('In every save')!.click())
  await press('Turn on')
  await until(() => say().includes('Start Skyrim and load a save once.'))
  expect(lineOf('In every save')!.textContent).toBe('In every save0')
  expect(existsSync(join(folder, 'SKSE', 'Plugins', 'InGame.dll'))).toBe(true)
  await press('Use the next save I load')
  await press('Save')
  await wait(500)
  const wishes = join(folder, 'SKSE', 'Plugins', 'AtriumSettings.txt')
  expect(readFileSync(wishes, 'utf8')).toBe('take true\n')

  // In Mods, the ones that Atrium made say what they are for.
  await mount()
  await visit('mods')
  const said = [...document.querySelectorAll<HTMLElement>('.at-modlist .name[data-hint]')]
  expect(said.map((el) => el.dataset.hint).sort()).toEqual([
    'Mod settings Output\nMade by Atrium. It puts what you chose in Mod settings into every save.',
    'Quiet Rain',
    'Settings of Default\nMade by Atrium, to share what you changed in Mod settings.',
  ])
})

test('names from files become words, and all others stay as they are', () => {
  const words = {
    ...{ bShowNumbers: 'Show numbers', fMaxHP: 'Max HP', uHotkeyDXScanCode: 'Hotkey DX scan code' },
    ...{ max_size: 'Max size', MaxSize: 'Max size', strName: 'Name', enableAE: 'Enable AE' },
    ...{ lines: 'Lines', bHudShow: 'HUD show', show_npcs: 'Show NPCs', Ui_Scale: 'UI scale' },
    ...{ GamepadModifier1: 'Gamepad modifier 1', Slot12: 'Slot 12', iCost1H: 'Cost 1H' },
    ...{ LODObjectGamma: 'LOD object gamma', NPCsMakeMeals: 'NPCs make meals' },
    ...{ UILimitVSyncOff: 'UI limit VSync off', SUMMON_ANY_2: 'Summon any 2' },
    ...{ iDrawHoldMs: 'Draw hold (ms)', iCacheMB: 'Cache (MB)', fRestSec: 'Rest (seconds)' },
    ...{ fPixelsPerSec: 'Pixels per sec', bItems: 'Items', mUpscaleType: 'Upscale type' },
    ...{ 'fLevel0Distance:TerrainManager': 'Level 0 distance', 'iDrops:Main': 'Drops' },
    ...{
      npc: 'NPC',
      fSkillXPMult: 'Skill XP multiplier',
      dbMax: 'Max',
      b2HWeapon: '2H weapon',
      xp: 'XP',
      oil: 'Oil',
    },
    ...{ HdrUIBrightness: 'HDR UI brightness', bUseIDs: 'Use IDs' },
  }
  for (const [name, shown] of Object.entries(words))
    expect(nameOf({ title: name, id: 'x' })).toBe(shown)
  for (const name of ['Lamp burns', 'Size', 'HP', 'NPCs', 'AI', '$KEY', 'Größe', 'V1'])
    expect(nameOf({ title: name, id: 'x' })).toBe(name)
  expect(nameOf({ title: '', id: 'bOn' })).toBe('On')
  expect(nameOf({ title: 'Show lamps:', id: 'x' })).toBe('Show lamps')
  for (const [group, words] of Object.entries({
    'SkillMults\\BaseLevel\\HeavyArmor': 'Skill multipliers · Base level · Heavy armor',
    'MainMenu.UI': 'Main menu · UI',
    AUTOCLOSE: 'Autoclose',
    'MODULE HUD': 'Module HUD',
    HIDE: 'Hide',
    SKSE: 'SKSE',
    'For v1.5 and later': 'For v1.5 and later',
    'Lamp. Oil': 'Lamp. Oil',
    '"Skyrim.esm"': 'Skyrim.esm',
    "'Lamp.esp'": 'Lamp.esp',
    '': '',
  }))
    expect(groupOf({ group, place: 'plugin' })).toBe(words)
  expect(groupOf({ group: 'MainMenu.UI', place: 'save' })).toBe('MainMenu.UI')
})

test('each key of the keyboard has one number and one name', () => {
  // The scan codes of DirectInput, for keys whose number says something about their neighbours.
  const known = {
    ...{ Escape: 1, Digit1: 2, Digit0: 11, Equal: 13, Backspace: 14, Tab: 15, KeyQ: 16, KeyP: 25 },
    ...{ BracketRight: 27, Enter: 28, ControlLeft: 29, KeyA: 30, KeyL: 38, Backquote: 41 },
    ...{ ShiftLeft: 42, Backslash: 43, KeyZ: 44, KeyM: 50, Slash: 53, ShiftRight: 54 },
    ...{ NumpadMultiply: 55, AltLeft: 56, Space: 57, CapsLock: 58, F1: 59, F10: 68, NumLock: 69 },
    ...{ ScrollLock: 70, Numpad7: 71, NumpadSubtract: 74, NumpadAdd: 78, Numpad0: 82 },
    ...{ NumpadDecimal: 83, IntlBackslash: 86, F11: 87, F12: 88, NumpadEnter: 156 },
    ...{ ControlRight: 157, NumpadDivide: 181, PrintScreen: 183, AltRight: 184, Pause: 197 },
    ...{ Home: 199, ArrowUp: 200, PageUp: 201, ArrowLeft: 203, ArrowRight: 205, End: 207 },
    ...{ ArrowDown: 208, PageDown: 209, Insert: 210, Delete: 211 },
  }
  for (const [key, code] of Object.entries(known)) expect([key, codeOf(key)]).toEqual([key, code])
  expect(codeOf('BrowserBack')).toBeUndefined()
  const names = Array.from({ length: 282 }, (_, code) => keyName(code))
  const real = names.slice(1).filter((name) => !/^Key \d+$/.test(name))
  expect(new Set(real).size).toBe(real.length)
  expect([0, 1, 29, 38, 82, 200, 256, 265, 266, 276, 281, 300].map(keyName)).toEqual([
    ...['No key', 'Escape', 'Left Ctrl', 'L', 'Num 0', 'Up arrow', 'Left mouse button'],
    ...['Wheel down', 'D-pad up', 'A button', 'RT', 'Key 300'],
  ])
})

const facts = () =>
  [...document.querySelectorAll<HTMLElement>('.at-mcm .part')].map((part) => [
    part.querySelector('h3')!.textContent,
    ...[...part.querySelectorAll('li label')].map((label) => label.textContent),
  ])
const say = () => text('.at-mcm')

test('one page has what is set in every save, and what was not', async () => {
  const mods = { ...MODS, mods: [...MODS.mods, FROST], saves: { ...SAVES } }
  const { saves, sent, lists, order } = await open({ mods })
  const line = lineOf('In every save')!
  expect(line.textContent).toBe('In every saveSomething is not set2')
  await act(async () => line.click())
  expect(facts()).toEqual([
    ['Not set the last time', 'Ice'],
    ['From one save to all others'],
    ['Frost · Rules', 'Cold hurts'],
  ])
  expect(row('Ice').textContent).toContain('Not set. The menu did not take it.')

  // One setting, one save for all, and everything at once.
  await press('Cold hurts in every save')
  await press('Use the next save I load')
  await press('In every save')
  expect(saves).toEqual([])
  expect(say()).toContain('Off. Each save keeps its own settings.')
  await press('In every save')
  expect(labelled('Cold hurts in every save').getAttribute('aria-pressed')).toBe('false')
  // The next save would turn everything on again, so that went with the switch.
  expect(status()).toBe('1 change. Save to use it from the next launch.')
  await press('Use the next save I load')
  await saveAll()
  await press('In every save')
  await saveAll()
  const cold = { kind: 'keep', name: 'FrostMenu', id: 'a\tb\tCold', on: false }
  const none = { kind: 'keep', name: '', id: '', on: false }
  expect(saves).toEqual([{ kind: 'take', on: true }, cold, none])
  expect(lists()).toBe(3)

  // The mod has its own switch, and what is changed there is set in every save.
  await act(async () => lineOf('Frost')!.click())
  expect(button('Snow in every save')).toBeUndefined()
  await act(async () => labelled('Snow').click())
  // A new value goes into every save again, and leaving it to each save takes the value back.
  await act(async () => labelled('Ice').click())
  expect(labelled('Ice in every save').getAttribute('aria-pressed')).toBe('true')
  await press('Ice in every save')
  expect(labelled('Ice').getAttribute('aria-checked')).toBe('true')
  // It is off in the end, but a value cannot go into a mod that is off.
  await press('Frost in every save')
  await press('Undo Snow')
  await act(async () => labelled('Snow').click())
  expect(say()).toContain('Each save keeps its own settings.')
  order.length = 0
  await saveAll()
  expect(sent).toEqual([{ name: 'FrostMenu', id: 'a\tb\tSnow', value: 'true' }])
  expect(saves.slice(3)).toEqual([
    { ...cold, id: 'a\tb\tIce' },
    { kind: 'keep', name: 'FrostMenu', id: '', on: false },
  ])
  expect(order).toEqual(['setModSettings', 'setInSaves', 'setInSaves'])
  expect(row('Twin').textContent).toContain('Only in the game')
})

test('a key says what it is for, not how its file writes it', () => {
  const said = (help: string) =>
    helpOf(own({ id: 'Key', kind: 'key', title: 'Key', value: 36, help }))
  for (const [help, expected] of [
    ['DirectX scan codes, several with +, as in 0x1D+0x2F', ''],
    ['Opens the album. DirectX scan codes, several with +', 'Opens the album.'],
    ['Takes a picture (DirectX scan code)', 'Takes a picture'],
    ['Key to open the menu, 0x24 is Home. F1-F12 are 0x70 to 0x7B', 'Key to open the menu.'],
    ["One key, or several with a '+' sign.\nKeys are DX scan codes, see https://a.b", 'One key.'],
    ['For example, Left Shift+V would be: Keys=0x2A+0x2F', ''],
    ['210 = Insert.\nDefault: 57 is Space', ''],
    ['Magic Lamp\nHold it (two seconds) to stop.', 'Magic Lamp\nHold it (two seconds) to stop.'],
  ] as const)
    expect(said(help), help).toBe(expected)
  // Of another setting, the numbers are what somebody types.
  const number = own({ id: 'n', kind: 'number', title: 'n', value: 1, help: 'A scan code' })
  expect(helpOf(number)).toBe('A scan code')
})

test('a list of values and a switch do not say numbers', () => {
  const names: [number, string][] = [
    [0, 'None'],
    [1, 'Oil'],
  ]
  const said = (help: string) =>
    helpOf(own({ id: 'n', kind: 'number', title: 'n', value: 1, help, names }))
  expect(said('Hall\n0 - none\n1 - oil.\nFor one lamp.')).toBe('Hall\nFor one lamp.')
  expect(said('For one lamp:\n0=none, 1=oil')).toBe('For one lamp:')
  // One of them says more than the list.
  expect(said('0 = none\n1 = oil, or fat')).toBe('none\noil, or fat')
  const toggle = (help: string) =>
    helpOf(own({ id: 't', kind: 'toggle', title: 't', value: true, place: 'plugin', help }))
  expect(toggle('Syncs the tint\nDefault[1]')).toBe('Syncs the tint\nDefault: On')
  expect(toggle('Burns (default: false), and default is 10')).toBe(
    'Burns (default: Off), and default is 10',
  )
  expect(said('How many lamps. Default[6]')).toBe('How many lamps. Default: 6')
  expect(toggle('Smoke.\n1 = show a message')).toBe('Smoke.\nOn: show a message')
  expect(toggle('Smoke.\n0 = Disabled, 1 = Enabled.')).toBe('Smoke.')
  expect(toggle('Follows you, 0 = off, 1 = on\nNeeds oil')).toBe('Follows you\nNeeds oil')
  expect(toggle('Smoke (1: yes; 0: no).')).toBe('Smoke.')
  expect(toggle('0 = off, 1 = on. Turn it on for smoke')).toBe('Turn it on for smoke')
  expect(toggle('1 = on, 0 = off (no smoke at all)')).toBe('On: on, Off: off (no smoke at all)')
  expect(toggle('0 = far (as before)\n1 = near')).toBe('Off: far (as before)\nOn: near')
  expect(toggle('Near. 1 holds it, 0 lets go.')).toBe('Near. On: holds it, Off: lets go.')
  expect(toggle('Set to 0 to see it. If set to 1, it is far.')).toBe(
    'Turn this off to see it. If on, it is far.',
  )
  expect(toggle('Setting this to 1 will help, 1 seconds later.')).toBe(
    'Turning this on will help, 1 seconds later.',
  )
})

test('the arrows go through the mods, and Tab leaves them', async () => {
  await open()
  const all = [...document.querySelectorAll<HTMLElement>('.at-bench .scroll button')]
  const press = async (key: string, shiftKey = false) => {
    const event = new KeyboardEvent('keydown', { key, shiftKey, bubbles: true, cancelable: true })
    await act(async () => document.activeElement!.dispatchEvent(event))
    return [all.indexOf(document.activeElement as HTMLElement), event.defaultPrevented]
  }
  all[0].focus()
  expect(await press('Home')).toEqual([0, true])
  expect(await press('ArrowUp')).toEqual([0, true])
  expect(await press('ArrowDown')).toEqual([1, true])
  expect(await press('End')).toEqual([all.length - 1, true])
  expect(await press('ArrowUp')).toEqual([all.length - 2, true])
  // The browser goes on from the last or the first one.
  expect(await press('Tab')).toEqual([all.length - 1, false])
  expect(await press('Tab', true)).toEqual([0, false])
  // And comes back to the one that is open.
  await act(async () => lineOf('Quiet Rain')!.click())
  document.querySelector<HTMLElement>('.at-bench input')!.focus()
  all[0].focus()
  expect(document.activeElement).toBe(lineOf('Quiet Rain'))
})

test('a mod that brings no values can still be set, and what only the game knows cannot', async () => {
  const mods = structuredClone(MODS)
  const lamp = mods.mods[0].pages[0].settings
  lamp.push(own({ id: 'bNew', kind: 'toggle', title: 'New lamp', value: null }))
  const { sent } = await open({ mods })
  await act(async () => lines()[0].click())
  expect(row('New lamp').textContent).toContain('?')
  expect(text('.at-told')).toBe(
    '“?” and “Not known”: Only the game knows it yet. You can still set it.',
  )
  expect(row('Follows').textContent).toContain('Only in the game')
  await act(async () => row('New lamp').querySelector<HTMLElement>('[role=switch]')!.click())
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([['bNew', 'true']])
})

test('a damaged file says so, and gives way to the one of the mod', async () => {
  const mods = structuredClone(MODS)
  const rain = mods.mods[1]
  const whole = structuredClone(rain)
  const damaged = 'SKSE/Plugins/Rain.ini: It is empty.'
  Object.assign(rain, { pages: [], damaged })
  const wrong: Problem = {
    ...{ key: 'DAMAGED_SETTINGS:Rain.ini', level: 'warning', title: 'Damaged', text: '' },
    ...{ files: [], mods: [], fix: null, silenced: false },
  }
  const { sent, lists, checks } = await open({ mods, asIs: true, wrong: [wrong] })
  expect(lineOf('Quiet Rain')!.textContent).toBe('Quiet RainIts settings file is damaged')
  // Problems leads here too.
  await press('Close')
  await visit('problems')
  await until(() => button('Open Mod settings'))
  await press('Open Mod settings')
  await until(() => document.querySelector('.at-mcm h3'))
  expect(say()).toContain(damaged)
  expect(text('.at-mcm h3')).toBe('Its settings file is damaged')
  const before = lists()
  const checked = checks()
  Object.assign(rain, whole, { damaged: undefined })
  await press('Use the file of the mod')
  await wait()
  expect(sent).toEqual([{ name: 'Rain.ini', id: '', value: null, missing: false }])
  await until(() => checks() > checked)
  expect(lists()).toBe(before + 1)
  expect(groups()[0]).toContain('Drops')
  expect(lineOf('Quiet Rain')!.textContent).toBe('Quiet Rain' + whole.pages[0].settings.length)
})

test('a mod brings ready choices, which only change what they name', async () => {
  const mods = structuredClone(MODS)
  mods.mods[0].presets = [
    {
      title: 'Bright',
      values: [
        ['fSize', 2],
        ['bOn', true],
        ['bFollow', true],
        ['gone', 1],
      ],
    },
    {
      title: 'high_quality',
      values: [
        ['fSize', 2.5],
        ['bOn', false],
      ],
    },
  ] as ModMenu['presets']
  const { sent } = await open({ mods })
  await act(async () => lineOf('Magic Lamp')!.click())
  const choices = () =>
    [...document.querySelectorAll<HTMLElement>('.at-mcm .presets button')].map((one) => [
      one.textContent,
      one.getAttribute('aria-pressed'),
      one.dataset.hint,
    ])
  expect(choices()).toEqual([
    ['Bright', 'false', 'Changes 1 setting'],
    ['High quality', 'false', 'Changes 2 settings'],
  ])
  await press('High quality')
  await press('Bright')
  expect(choices()).toEqual([
    ['Bright', 'true', 'In use'],
    ['High quality', 'false', 'Changes 2 settings'],
  ])
  expect(sent).toEqual([])
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([['fSize', '2']])
})

test('the page counts what is set, and forgets the settings of a mod that is gone', async () => {
  const gone = [
    { name: 'OldLamps', title: 'Old Lamps', settings: 4 },
    { name: 'Tents', title: 'Tents', settings: 1 },
  ]
  const mods = { ...MODS, mods: [...MODS.mods, FROST], saves: { ...SAVES, gone } }
  const { saves } = await open({ mods })
  await act(async () => lineOf('In every save')!.click())
  expect(say()).toContain(
    '2 settings of 1 mod count in every save. 1 could not be set the last time.',
  )
  const waiting = () =>
    [...document.querySelectorAll<HTMLElement>('.at-mcm .part')]
      .find((part) => part.textContent!.startsWith('Waiting for their mods'))!
      .querySelectorAll('li')
  expect([...waiting()].map((li) => li.textContent)).toEqual([
    'Old Lamps4 settingsForget',
    'Tents1 settingForget',
  ])
  await press('Forget the settings of Old Lamps')
  expect(waiting()[0]!.textContent).toBe('Old LampsForgotten when you saveKeep')
  await press('Keep the settings of Old Lamps')
  expect(waiting()[0]!.textContent).toContain('4 settings')
  await press('Forget the settings of Old Lamps')
  await saveAll()
  expect(saves).toEqual([{ kind: 'forget', name: 'OldLamps' }])
})

test('settings in saves say what is missing', async () => {
  const mods: ModSettings = { ...MODS, saves: { ...SAVES, engine: 'ready', seen: false } }
  await open({ mods, list: async () => {} })
  await act(async () => lineOf('In every save')!.click())
  expect(lineOf('In every save')!.textContent).toContain('Off')
  expect(say()).toContain('A new character then starts without them')
  expect(button('Turn on')).toBeDefined()
  expect(document.querySelector('.at-bench [role=switch][aria-label="In every save"]')).toBeNull()
  const show = async (saves: Partial<Saves>, menu?: Partial<ModMenu>) => {
    mods.saves = { ...SAVES, ...saves }
    mods.mods = menu ? [{ ...FROST, pages: [], ...menu }] : MODS.mods
    await act(async () => dispatchEvent(new Event('focus')))
    await wait(50)
  }
  await show({ on: false })
  expect(say()).toContain('Off. Each save keeps its own settings.')
  const marked = () => lineOf('In every save')!.textContent!.includes('Something is not set')
  expect(marked()).toBe(false)
  await show({ others: ['MCM Memory'] })
  expect(marked()).toBe(true)
  await show({ engine: 'old' })
  expect(marked()).toBe(true)
  await show({ seen: false })
  expect(marked()).toBe(false)
  expect(say()).toContain('Start Skyrim and load a save once.')
  await show({}, { crashed: true, leftOut: true, pages: FROST.pages })
  expect(marked()).toBe(true)
  // Nothing of it is set, so nothing counts as not set.
  expect(say()).not.toContain('Not set the last time')
  expect(button('Try Frost again')).toBeDefined()
  expect(say()).toContain(
    'Frost: Skyrim closed twice while Atrium was at this mod, so it is left out.',
  )
  // Somebody turned it on again, and has not played yet.
  await show({}, { crashed: true })
  expect(marked()).toBe(false)
  expect(say()).not.toContain('Skyrim closed twice')
  await show({ take: true, others: ['MCM Memory'] }, { silent: true })
  expect(say()).toContain('MCM Memory does the same, so Atrium sets nothing.')
  expect(say()).toContain('The next save you load gives its settings to all others.')
  expect(say()).toContain('nothing was set: Frost')
  await show({ engine: 'old' }, { leftOut: true, silent: true })
  expect(say()).not.toContain('nothing was set')
  expect(button('Update')).toBeDefined()
  expect(say()).toContain('Each save keeps its own: Frost')
})

test('the page of a mod says whether its settings count in every save', async () => {
  const mods: ModSettings = { ...MODS, mods: [...MODS.mods, FROST], saves: { ...SAVES } }
  mods.mods[0].pages[0].settings[0].value = true
  const here = () => text('.at-bench .at-logbar')
  await open({ mods, list: async () => {} })
  await act(async () => lineOf('Magic Lamp')!.click())
  expect(here()).toBe('Magic LampSame in every save')
  await act(async () => lineOf('Frost')!.click())
  expect(here()).toBe('FrostIn every saveOn')
  await act(async () => lineOf('All keys')!.click())
  expect(here()).toBe('All keysPrint')
  // Without the part in the game, these stay as each save has them.
  mods.saves = { ...SAVES, on: false }
  await act(async () => dispatchEvent(new Event('focus')))
  await wait(50)
  await act(async () => lineOf('Frost')!.click())
  expect(here()).toBe('Frost')
})

test('a key can be taken away, in the way of its file', async () => {
  const mods = structuredClone(MODS)
  const lamp = mods.mods[0].pages[0].settings
  lamp.push(own({ id: 'uKey', kind: 'key', title: 'No sign', value: 30, place: 'file' }))
  lamp.push(own({ id: 'iKey2', kind: 'key', title: 'With sign', value: 31, place: 'file' }))
  lamp.push(own({ id: 'k3', kind: 'key', title: 'In a save', value: 32, place: 'save' }))
  Object.assign(mods.mods[1].pages[0].settings[1], { place: 'plugin' })
  const { sent } = await open({ mods })
  await act(async () => lineOf('Magic Lamp')!.click())
  for (const name of ['No sign', 'With sign', 'Lamp key']) {
    await press('No key for ' + name)
    await wait()
    expect(row(name).textContent).toContain('Set a key')
    expect(button('No key for ' + name)).toBeUndefined()
  }
  expect(button('No key for In a save')).toBeUndefined()
  await act(async () => lineOf('Quiet Rain')!.click())
  await press('No key for Rain key')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['uKey', '0'],
    ['iKey2', '-1'],
    ['iKey', '-1'],
    ['iRainKey', '0'],
  ])
})

test('where the search finds nothing, the pages for all mods are still there', async () => {
  await open()
  const find = document.querySelector<HTMLInputElement>(
    '.at-bench input[type=search], .find input',
  )!
  await type(find, 'drops')
  expect(lineOf('All keys')).toBeUndefined()
  await type(find, 'nothing like this')
  expect(text('.at-mcm')).toBe('No settings match.')
  await act(async () => lineOf('All keys')!.click())
  expect(find.value).toBe('')
  expect(text('.at-logbar h2')).toContain('All keys')
})

test('the page with the changes says what each setting was, and what the mod has', async () => {
  await open()
  await act(async () => lineOf('Changed')!.click())
  const about = (name: string) => row(name).querySelector('span.muted')?.textContent
  expect(about('Size')).toBe('Default: 1\nOf the light')
  await enter(row('Size').querySelectorAll('input')[1], '2')
  await wait()
  expect(about('Size')).toBe('Was 1.5. Default: 1\nOf the light')
  await press('Undo Size')
  await wait()
  expect(about('Size')).toBe('Default: 1\nOf the light')
  await act(async () => lineOf('Magic Lamp')!.click())
  await type(row('Shape').querySelector('select')!, '0')
  await wait()
  await act(async () => lineOf('Changed')!.click())
  // Nobody knows what the mod has there.
  expect(about('Shape')).toBe('Was Square')
  expect(row('Size').querySelector('input')!.dataset.hint).toBe('From 0 to 2.5')
})

test('all changes of a mod go back to its defaults at once, and Ctrl+Z brings them back', async () => {
  const mods = structuredClone(MODS)
  const settings = [
    own({ id: 'a', kind: 'toggle', title: 'Oil', value: true, default: false }),
    own({ id: 'b', kind: 'toggle', title: 'Wax', value: true, default: false }),
    own({ id: 'c', kind: 'toggle', title: 'Gas', value: true, default: null }),
    own({ id: 'd', kind: 'toggle', title: 'Tar', value: true, default: true }),
  ]
  const one = { ...mods.mods[0], pages: [{ title: '', settings }] }
  mods.mods = [
    { ...one, name: 'A', title: 'Lamp' },
    { ...one, name: 'B', title: 'Rain', pages: [{ title: '', settings: [{ ...settings[0] }] }] },
  ]
  const { sent } = await open({ mods })
  await act(async () => lineOf('Changed')!.click())
  // One alone has its own button.
  expect(button('Reset this mod: Rain')).toBeUndefined()
  await press('Reset this mod: Lamp')
  expect(button('Reset this mod: Lamp')!.disabled).toBe(true)
  expect(text('footer')).toContain('2 changes')
  await act(async () =>
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true })),
  )
  expect(text('footer')).not.toContain('2 changes')
  await press('Reset this mod: Lamp')
  await press('Save')
  await wait(200)
  expect(sent.map(({ name, id, value }) => [name, id, value])).toEqual([
    ['A', 'a', null],
    ['A', 'b', null],
  ])
})

test('the page for all saves says what it needs, and leads to it', async () => {
  const lacks: Saves['lacks'] = ['skyui', 'library', 'runtime']
  const saves: Saves = { ...SAVES, engine: 'ready', lacks, seen: false }
  await open({ mods: { ...MODS, saves } })
  expect(lineOf('In every save')!.textContent).toContain('Off')
  await act(async () => lineOf('In every save')!.click())
  // What it does comes first.
  expect(say()).toMatch(/A new character.*Needs SkyUI.*Needs Address Library.*Visual C\+\+/s)
  const names = () => [...document.querySelectorAll('.at-mcm button')].map((b) => b.textContent)
  expect(names()).toEqual(['Install', 'Install', 'Open Microsoft’s page', 'Turn on'])
  expect(button('Turn on')!.disabled).toBe(true)
  expect(button('Turn on')!.dataset.hint).toBe('Something is missing for it')
  expect(document.querySelector('.at-bench [role=switch][aria-label="In every save"]')).toBeNull()
})

test('what is missing for the page for all saves is also said when it is on', async () => {
  await open({ mods: { ...MODS, saves: { ...SAVES, lacks: ['skyrim'] } } })
  expect(lineOf('In every save')!.textContent).toContain('Something is not set')
  await act(async () => lineOf('In every save')!.click())
  expect(text('.at-mcm .first')).toBe('Needs Skyrim 1.6.1170 or newer. Yours is older.')
})

test('a key that was moved away takes its warning along', async () => {
  const mods = structuredClone(MODS)
  Object.assign(mods.mods[1].pages[0].settings[1], { value: 38 })
  await open({ mods })
  const marked = () => lineOf('All keys')!.textContent!.includes('A key does two things')
  await act(async () => lineOf('All keys')!.click())
  expect(marked()).toBe(true)
  expect(groups()[0]).toEqual(['“L” does 2 things', 'Lamp key', 'Rain key'])
  const change = async (code: string) => {
    await act(async () => row('Lamp key').querySelector('button')!.focus())
    await act(async () => row('Lamp key').querySelector('button')!.click())
    await act(async () => {
      const event = new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true })
      row('Lamp key').querySelector('button')!.dispatchEvent(event)
    })
    await wait()
  }
  await change('KeyG')
  expect(marked()).toBe(false)
  // The lines stay where they are, and so does the keyboard.
  expect(groups()[0]).toEqual(['“L” does one thing now', 'Lamp key', 'Rain key'])
  expect(row('Lamp key').contains(document.activeElement)).toBe(true)
  await change('KeyL')
  expect(marked()).toBe(true)
  expect(groups()[0][0]).toBe('“L” does 2 things')
})

test('without any settings, the page for all saves is still there', async () => {
  const saves: Saves = { ...SAVES, engine: 'ready', seen: false }
  await open({ mods: { mods: [], game: [], problems: [], saves } })
  expect(say()).toContain('A new character then starts without them')
  expect(button('Turn on')!.disabled).toBe(false)
})

test('while nothing can be deployed, the part in the game cannot be added', async () => {
  const saves: Saves = { ...SAVES, engine: 'ready', seen: false }
  const host = await alone({ mods: [], game: [], problems: [], saves }, '', 'A deployment runs')
  expect(host.querySelector<HTMLButtonElement>('.first button')!.disabled).toBe(true)
  host.remove()
})

test('the kind of a setting, a key and a colour are seen at a glance', async () => {
  const all = structuredClone(MODS)
  const { mods } = all
  const lamp = mods[0].pages[0].settings
  Object.assign(
    lamp.find(({ id }) => id === 'iGlow')!,
    { default: '#3366cc' },
  )
  Object.assign(
    lamp.find(({ id }) => id === 'iKey')!,
    { default: 24 },
  )
  lamp.push(own({ id: 'iNone', kind: 'key', title: 'No key yet', value: -1, default: 25 }))
  lamp.push(own({ id: 'iNew', kind: 'key', title: 'New key', value: 50, default: -1 }))
  lamp.push(own({ id: 'sLamp', kind: 'text', title: 'Lamp name', value: 'Old Lamp' }))
  await open({ mods: all })
  // A page as in the game has none, because the controls say it.
  expect(row('Shape').querySelector('.kind')).toBeNull()
  await seek('l')
  const sign = (name: string) => row(name).querySelector('.kind')!.innerHTML
  const kinds = ['Lamp burns', 'Size', 'Glow', 'Lamp key', 'Lamp name'].map(sign)
  expect(new Set(kinds).size).toBe(5)
  // The same kind has the same symbol, also if it can only be changed in the game.
  expect(sign('Follows')).toBe(kinds[0])
  await act(async () => lineOf('Changed')!.click())
  const keys = (name: string) =>
    [...row(name).querySelectorAll('kbd')].map((key) => key.textContent)
  expect(keys('Lamp key')).toEqual(['O', 'L'])
  // No key is not a key that says so.
  expect(keys('No key yet')).toEqual(['P'])
  expect(keys('New key')).toEqual(['M'])
  const patch = row('Glow').querySelector<HTMLElement>('.patch')!
  expect(patch.style.backgroundColor).toBe('rgb(51, 102, 204)')
  // The words are always there too.
  expect(row('Glow').textContent).toContain('Default: #3366cc')
  const about = row('Glow').querySelector('input')!.getAttribute('aria-describedby')!
  expect(document.getElementById(about.split(' ')[0])!.textContent).toBe('Default: #3366cc')
})

/** One mod with these settings. */
const only = (settings: ModSetting[], more: Partial<ModSettings> = {}): ModSettings => ({
  ...{ problems: [], game: [], ...more },
  mods: [{ name: 'Lamp', title: 'Lamp', shared: false, pages: [{ title: '', settings }] }],
})

test('a page has the two columns of the game, and rows without anything take no room', async () => {
  const at = (id: string, group: string, at: number, head?: number) =>
    own({ id, kind: 'toggle', group, value: true, at, head })
  const settings = [
    ...[at('One', 'Light', 2, 0), at('Two', 'Light', 8)],
    ...[at('Three', 'Oil', 3, 1), at('Four', 'Oil', 5)],
  ]
  await open({ mods: only(settings) })
  const place = (el: HTMLElement) => [el.style.gridRow, el.style.gridColumn]
  const heads = [...document.querySelectorAll<HTMLElement>('.at-mcm .headline')]
  expect(heads.map((head) => [head.textContent, ...place(head)])).toEqual([
    ['Light', '1', '1'],
    ['Oil', '1', '2'],
  ])
  const places = ['One', 'Two', 'Three', 'Four'].map((name) => place(row(name)))
  // The fourth row of the game is empty.
  expect(places).toEqual([
    ['2', '1'],
    ['4', '1'],
    ['2', '2'],
    ['3', '2'],
  ])
})

test('a long name goes on in the next line at one of its words', async () => {
  const mods = structuredClone(MODS)
  mods.mods = [{ ...mods.mods[0], title: 'SmoothCam' }]
  await open({ mods })
  expect(query('.at-logbar h2').innerHTML).toBe('Smooth<wbr>Cam')
})

test('the details of a mod lead to its settings', async () => {
  const has = (...files: string[]) => settingsIn(files)
  expect(has('SKSE/Plugins/Oil.dll', 'SKSE/plugins/oil.ini')).toBe('oil.ini')
  expect(has('SKSE/Plugins/Oil.ini', 'SKSE/Plugins/Oil/Wax.ini', 'Oil.ini')).toBe('')
  expect(has('SKSE/Plugins/A.dll', 'SKSE/Plugins/A.toml', 'MCM/Config/Oil/config.json')).toBe(
    'Oil\nA.toml',
  )
  expect(has('Scripts/Oil_MCMScript.pex', 'Scripts/Oil.pex')).toBe('oil_mcmscript')
  await twoMods()
  const mods = structuredClone(MODS)
  mods.mods[1].name = 'Oil.ini'
  await open({
    mods,
    files: ['Data/Scripts/MCM.pex', 'Data/SKSE/Plugins/Oil.dll', 'Data/SKSE/Plugins/Oil.ini'],
  })
  const title = mods.mods[1].title
  expect(text('.at-logbar h2')).not.toBe(title)
  await press('Close')
  await visit('mods')
  await rightClick(labelled('Oak'))
  await press('Details')
  await until(() => button('Mod settings'))
  const seen: string[] = []
  Element.prototype.scrollIntoView = function () {
    seen.push(this.textContent!)
  }
  await press('Mod settings')
  await until(() => document.querySelector('.at-mcm'))
  expect(document.querySelector('.at-details')).toBeNull()
  expect(text('.at-logbar h2')).toBe(title)
  // The list at the left shows it too, however long it is.
  expect(seen.at(-1)).toBe(lineOf(title)!.textContent)
  // @ts-expect-error jsdom has none.
  delete Element.prototype.scrollIntoView
})

// In one column, and in two if there is more to say about the settings.
test.each(['', 'Burns'])(
  'what a file says of a section is below its headline (%s)',
  async (help) => {
    const mods = structuredClone(MODS)
    const long = 'How it burns. '.repeat(30).trim()
    const settings = [
      own({ id: 'a', kind: 'toggle', title: 'Oil', group: 'Lamp', about: 'Light\nAt night', help }),
      own({ id: 'b', kind: 'toggle', title: 'Wax', group: 'Lamp' }),
      own({ id: 'c', kind: 'toggle', title: 'Gas', group: 'Street', about: long }),
    ]
    mods.mods = [{ ...mods.mods[0]!, pages: [{ title: '', settings }] }]
    await open({ mods })
    const all = [...document.querySelectorAll<HTMLElement>('.of-section')]
    expect(all.map((one) => one.textContent)).toEqual(['Light. At night', long])
    expect(all.map((one) => !!one.dataset.hint)).toEqual([false, true])
  },
)

test('a long page has its headlines at the left, and a press goes there', async () => {
  const mods = structuredClone(MODS)
  const place = 'plugin' as const
  const some = (group: string) =>
    [...Array(11).keys()].map((i) =>
      own({ id: group + i, kind: 'toggle', title: 'Lamp' + i, group, place }),
    )
  const settings = ['Rain', 'Snow', 'Snow:Ice', 'Fog'].flatMap(some)
  mods.mods = [{ ...mods.mods[0], pages: [{ title: '', settings }] }]
  // Each headline is 500 below the one before. The page ends 700 below its start.
  const real = Element.prototype.getBoundingClientRect
  Element.prototype.getBoundingClientRect = function () {
    const top = [...document.querySelectorAll('.headline')].indexOf(this)
    return { top: top < 0 ? 0 : top * 500 - query('.at-mcm').scrollTop } as DOMRect
  }
  await open({ mods })
  const now = () =>
    [...document.querySelectorAll('.pages button')].map(
      (one) => one.textContent + (one.getAttribute('aria-pressed') === 'true' ? ' *' : ''),
    )
  expect(now()).toEqual(['Rain *', 'Snow', 'Fog'])
  const scroll = (to: number) =>
    act(async () => {
      query('.at-mcm').scrollTop = to
      query('.at-mcm').dispatchEvent(new Event('scroll'))
    })
  await scroll(1100)
  expect(now()).toEqual(['Rain', 'Snow *', 'Fog'])
  await scroll(0)
  await act(async () => button('Fog')!.click())
  expect(query('.at-mcm').scrollTop).toBe(1484)
  // The page is too short for it, but the press counts until somebody scrolls.
  await scroll(700)
  expect(now()).toEqual(['Rain', 'Snow', 'Fog *'])
  await scroll(600)
  expect(now()).toEqual(['Rain', 'Snow *', 'Fog'])
  // From a search in the mod back to its page.
  await type(labelled('Search this mod'), 'lamp 3')
  expect(now()).toEqual(['Rain', 'Snow', 'Fog'])
  await act(async () => button('Snow')!.click())
  expect(query('.at-mcm').scrollTop).toBe(484)
  expect(now()).toEqual(['Rain', 'Snow *', 'Fog'])
  Element.prototype.getBoundingClientRect = real
  await type(labelled('Search all settings'), 'lamp')
  expect(now()).toEqual([])
})

test('the open mod is in sight with its pages when the search ends', async () => {
  const seen: string[] = []
  Element.prototype.scrollIntoView = function () {
    // The windows of earlier tests still listen.
    if (this.isConnected) seen.push(this.textContent!)
  }
  const mods = structuredClone(MODS)
  mods.mods[1].pages[0].title = 'Rain'
  mods.mods[1].pages.push({ ...mods.mods[1].pages[0], title: 'Puddles' })
  await open({ mods })
  await type(labelled('Search all settings'), 'rain')
  await act(async () => lineOf('Quiet Rain')!.click())
  seen.length = 0
  await type(labelled('Search all settings'), '')
  const line = lineOf('Quiet Rain')!.textContent
  expect(seen).toEqual([line + 'RainPuddles', line])
  seen.length = 0
  await act(async () => window.dispatchEvent(new Event('resize')))
  expect(seen).toEqual([line + 'RainPuddles', line])
  // @ts-expect-error jsdom has none.
  delete Element.prototype.scrollIntoView
})

test('a key of SkyUI that only counts in menus is no second use of it', async () => {
  const mods = structuredClone(MODS)
  const key = (id: string, title: string, value: number) =>
    own({ id, kind: 'key', title, value, default: value })
  const settings = [
    key('iSearchKey:Controls', 'Search', 25),
    key('iFavoriteGroupUseHotkey1:Controls', 'Group 1', 29),
  ]
  const pages = [{ title: 'Controls', settings }]
  mods.mods.push({ name: 'SkyUI_SE', title: 'SkyUI', shared: false, pages })
  await open({ mods })
  await act(async () => lineOf('All keys')!.click())
  expect(groups()).toEqual([
    ['“Left Ctrl” does 2 things', 'Group 1'],
    ['“P” does 2 things', 'Rain key'],
    ['Other keys', 'Lamp key', 'Search'],
  ])
  expect(row('Search').textContent).not.toContain('Magic')
})

test('a mod with few settings that explains none has no search and no hint', async () => {
  await open()
  expect(!!query('.at-logbar [type=search]')).toBe(true)
  await press('Quiet Rain2')
  expect(document.querySelector('.at-logbar [type=search]')).toBe(null)
  expect(text('.at-told')).toBe('')
})

test('if a mod says nothing about its settings, its page has the room', async () => {
  const mods = structuredClone(MODS)
  for (const setting of mods.mods[1].pages.flatMap(({ settings }) => settings))
    Object.assign(setting, { help: '', default: null, place: 'plugin' })
  await open({ mods })
  expect(document.querySelector('.at-told')).not.toBeNull()
  await press('Quiet Rain2')
  expect(document.querySelector('.at-told')).toBeNull()
})

test('a menu that only has buttons for the game says that there is nothing to set', async () => {
  const button = { kind: 'shown', place: 'game', value: 'Press it' } as const
  await open({ mods: only([own({ ...button, id: 'a\tb\tSave', title: 'Backup' })]) })
  expect(mods()).toEqual(['Lamp'])
  expect(text('.at-told')).toBe(
    'Nothing to set here. This menu only has buttons and texts for the game.',
  )
})

test('the line below a page says what the setting under the pointer is for', async () => {
  await open()
  const told = () => text('.at-told')
  expect(told()).toBe('Point at a setting to see what it is for.')
  const point = (name: string) =>
    act(async () => row(name).dispatchEvent(new Event('pointerover', { bubbles: true })))
  await point('Size')
  expect(told()).toBe('SizeDefault: 1Of the light')
  // Beside the settings, the last one stays.
  await act(async () => query('.at-mcm').dispatchEvent(new Event('pointerover', { bubbles: true })))
  expect(told()).toContain('Of the light')
  // But not below another mod.
  const [first, second] = mods()
  await act(async () => lineOf(second.replace(/\d+$/, ''))!.click())
  await act(async () => lineOf(first.replace(/\d+$/, ''))!.click())
  expect(told()).toBe('Point at a setting to see what it is for.')
  // The keyboard has it too.
  await act(async () => labelled('Lamp burns').focus())
  expect(told()).toBe('Lamp burnsDefault: On')
  await act(async () => changed()!.click())
  expect(document.querySelector('.at-told')).toBeNull()
})

test('a switch is a switch, also if its mod has numbers or two words for it', async () => {
  const settings = [
    own({
      ...{ id: 'iSave', kind: 'number', whole: true, title: 'Autosave', value: 1 },
      ...{ place: 'plugin', help: '1 = enabled, 2 = disabled', default: 1 },
      names: [
        [1, 'Enabled'],
        [2, 'Disabled'],
      ],
    }),
    own({
      ...{ id: 'iSmoke', kind: 'list', title: 'Smoke', value: 0 },
      ...{ options: ['Off', 'On'], labels: ['Off', 'On'] },
    }),
    own({
      ...{ id: 'a\tb\tOil', kind: 'list', title: 'Oil', value: 'Yes', place: 'save' },
      ...{ options: ['Yes', 'No'], labels: ['Yes', 'No'] },
    }),
    // The file has another number than its explanation.
    own({
      ...{ id: 'iOdd', kind: 'number', whole: true, title: 'Odd', value: 7, place: 'plugin' },
      names: [
        [0, 'Off'],
        [1, 'On'],
      ],
    }),
    own({
      ...{ id: 'iWhen', kind: 'slider', title: 'When', value: 1, min: 0, max: 2, step: 1 },
      names: [
        [0, 'Never'],
        [1, 'At night'],
        [2, 'Always'],
      ],
    }),
  ]
  const { sent } = await open({ mods: { ...only(settings), saves: SAVES } })
  const is = (name: string) => labelled(name).getAttribute('aria-checked')
  expect(['Autosave', 'Smoke', 'Oil'].map(is)).toEqual(['true', 'false', 'true'])
  expect(row('Odd').querySelector('input')!.value).toBe('7')
  // Nobody needs the numbers for words.
  expect(row('Autosave').textContent).not.toMatch(/\d|abled/)
  for (const name of ['Autosave', 'Smoke', 'Oil']) await press(name)
  await act(async () => labelled('Autosave').focus())
  expect(text('.at-told')).toContain('Default: On')
  const when = row('When').querySelector('select')!
  expect([...when.options].map(({ text }) => text)).toEqual(['Never', 'At night', 'Always'])
  await type(when, '2')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['iSave', '2'],
    ['iSmoke', '1'],
    ['a\tb\tOil', 'No'],
    ['iWhen', '2'],
  ])
})

test('a slider writes its number as the game does', async () => {
  const slider = (id: string, value: number, format?: string) =>
    own({ id, kind: 'slider', value, min: 0, max: 100, step: 0.05, format })
  const settings = [
    ...[slider('Speed', 1, '{1}x'), slider('Chance', 25, '{0}%'), slider('Plain', 0.1 + 0.2)],
    // The game would show 1 for it.
    slider('Half', 0.55, '{0} hours'),
  ]
  const { sent } = await open({ mods: only(settings) })
  const field = (name: string) => labelled<HTMLInputElement>(name + ', as a number')
  const says = () => ['Speed', 'Chance', 'Plain', 'Half'].map((name) => field(name).value)
  expect(says()).toEqual(['1.0x', '25%', '0.3', '0.55 hours'])
  // Only the number is there to be changed.
  await act(async () => field('Speed').focus())
  expect(field('Speed').value).toBe('1')
  await type(field('Speed'), '1.5')
  await act(async () => field('Chance').focus())
  expect(field('Speed').value).toBe('1.5x')
  const range = row('Chance').querySelector('[type=range]')!
  await settle(range as HTMLInputElement, '30')
  expect(range.getAttribute('aria-valuetext')).toBe('30%')
  await saveAll()
  expect(sent.map(({ value }) => value)).toEqual(['1.5', '30'])
})

test('what nobody knows yet can be set, and what is only shown is no setting', async () => {
  const save = { place: 'save', value: null } as const
  const settings = [
    own({ id: 'a\tb\tOn', kind: 'toggle', title: 'Lamp', ...save }),
    own({ id: 'a\tb\tSize', kind: 'slider', title: 'Size', min: 1, max: 9, step: 1, ...save }),
    own({
      ...{ id: 'a\tb\tOil', kind: 'list', title: 'Oil', options: ['Fish', 'Olive'] },
      ...{ labels: ['Fish', 'Olive'], ...save },
    }),
    own({ id: 'a\tb\tKey', kind: 'key', title: 'Key', clears: true, ...save }),
    own({ id: 'a\tb\t', kind: 'color', title: '', ...save }),
    own({ id: 'a\tb\tBurnt', kind: 'shown', title: 'Burnt', place: 'game', value: '3 hours' }),
    own({ id: 'a\tb\tReset', kind: 'shown', title: 'Reset', place: 'game', value: '' }),
  ]
  const all = { ...only(settings), saves: SAVES }
  all.mods[0].unseen = true
  const { sent } = await open({ mods: all })
  expect(mods()).toEqual(['Lamp5'])
  expect(status()).toBe('Nothing changed yet.')
  expect(row('Burnt').textContent).toBe('Burnt3 hours')
  expect(row('Reset').textContent).toBe('Reset')
  expect(row('Reset').querySelector('button')).toBeNull()
  expect(row('Without a name')).toBeDefined()
  expect(text('.at-mcm')).toContain('These are the values of a new game.')
  expect(labelled('Lamp, not known').textContent).toBe('?')
  expect(row('Oil').querySelector('select')!.selectedOptions[0].text).toBe('Not known')
  expect(row('Key').textContent).toBe('KeyNot known')
  await press('Lamp, not known')
  await enter(labelled('Size, as a number'), '4')
  await type(row('Oil').querySelector('select')!, 'Olive')
  // Undo goes back to what nobody knows, and then there is nothing to save.
  await press('Undo Size')
  expect(labelled<HTMLInputElement>('Size, as a number').value).toBe('')
  expect(status()).toBe('2 changes. Save to use them from the next launch.')
  await act(async () => changed()!.click())
  expect(row('Lamp').textContent).toContain('Was not known')
  await act(async () => lineOf('Lamp')!.click())
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([
    ['a\tb\tOn', 'true'],
    ['a\tb\tOil', 'Olive'],
  ])
  // Nobody knows a way back.
  expect(lineOf('Earlier changes')).toBeUndefined()
  await seek('burnt')
  expect(text('.at-mcm')).toContain('Nothing in Lamp matches.')
})

test('the search in a mod looks at all its pages, for all words', async () => {
  await open()
  await seek('light half')
  expect(text('.at-mcm')).toContain('Nothing in Magic Lamp matches.')
  const found = () => groups().filter((group) => group.length > 1)
  await seek('light size')
  expect(found()).toEqual([['Light', 'Size']])
  await seek('names')
  expect(found()).toEqual([['Names', 'Name']])
  // Also by the key that it has now, before it is saved.
  await seek('key num')
  expect(found()).toEqual([])
  await seek('lamp key')
  await act(async () => row('Lamp key').querySelector<HTMLElement>('button.key')!.click())
  await act(async () => {
    window.dispatchEvent(new KeyboardEvent('keydown', { code: 'Numpad5', cancelable: true }))
  })
  await seek('key num')
  expect(found()).toEqual([[undefined, 'Lamp key']])
  await seek('')
  await press('Names')
  expect(found()).toEqual([[undefined, 'Name']])
  await seek('lamp key')
  // Another page or mod ends it.
  await press('Names')
  expect(query<HTMLInputElement>('.at-logbar [type=search]').value).toBe('')
  await seek('lamp')
  await act(async () => lineOf('Quiet Rain')!.click())
  expect(found()).toEqual([[undefined, 'Drops', 'Rain key']])
  // The search at the left finds a mod, and this one goes on in it.
  await type(query<HTMLInputElement>('.at-bench [type=search]'), 'lamp')
  await seek('glow')
  expect(found()).toEqual([[undefined, 'Glow']])
})

test('a key can be a button of the mouse, or one that nothing uses', async () => {
  const { sent } = await open()
  const key = () => row('Lamp key').querySelector<HTMLElement>('button.key')!
  const click = async (button: number, on: EventTarget = document.body) => {
    const event = new MouseEvent('mousedown', { button, bubbles: true, cancelable: true })
    await act(async () => void on.dispatchEvent(event))
    return event.defaultPrevented
  }
  // Nobody waits for one.
  expect(await click(3)).toBe(false)
  await act(async () => key().click())
  expect(await click(3)).toBe(true)
  expect(key().textContent).toBe('Mouse 4')
  await act(async () => key().click())
  await click(2)
  expect(key().textContent).toBe('Right mouse button')
  // Its menu would open next, and only that one stays away.
  const menu = () => {
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true })
    document.body.dispatchEvent(event)
    return event.defaultPrevented
  }
  expect([menu(), menu()]).toEqual([true, false])
  // A click somewhere else ends it.
  await act(async () => key().click())
  expect(key().textContent).toBe('Press a key, or Esc')
  await click(0)
  expect(key().textContent).toBe('Right mouse button')
  await act(async () => key().click())
  await act(async () => {
    const event = new KeyboardEvent('keydown', { code: 'KeyP', bubbles: true, cancelable: true })
    window.dispatchEvent(event)
  })
  expect(row('Lamp key').textContent).toContain('Also used by Skyrim (“Magic”)')
  const [free] = row('Lamp key').querySelectorAll<HTMLElement>('.also button')
  const name = free.textContent
  await act(async () => free.click())
  expect(key().textContent).toBe(name)
  expect(row('Lamp key').textContent).not.toContain('Also used')
  await saveAll()
  expect(sent).toHaveLength(1)
  expect(keyName(Number(sent[0].value))).toBe(name)
})

test('without our part in the game, a menu in a save says how to change it', async () => {
  const settings = [
    own({
      ...{ id: 'a\tb\tOn', kind: 'toggle', title: 'Lamp', place: 'game', value: true },
      why: 'Turn on “In every save” to change it here.',
    }),
  ]
  const all = { ...only(settings), saves: { ...SAVES, engine: 'ready', seen: false } as Saves }
  all.mods.unshift(FROST)
  const { saves } = await open({ mods: all })
  await act(async () => lineOf('Lamp')!.click())
  expect(row('Lamp').textContent).toBe('LampOn')
  expect(row('Lamp').querySelector('button')).toBeNull()
  expect(groups()[0]).toEqual(['These are in your save'])
  // One press does it and comes back to the same mod.
  await press('Turn on')
  await until(() => saves.length === 1 && text('.at-logbar h2') === 'Lamp')
  expect(saves).toEqual([{ kind: 'add' }])
  // Something is missing for it, and the other page says what.
  all.saves.lacks = ['skyui']
  await act(async () => dispatchEvent(new Event('focus')))
  await wait(50)
  await press('Turn on')
  expect(text('.at-logbar h2')).toBe('In every save')
  expect(saves).toHaveLength(1)
})

test('a menu is the same one when the game writes its name in other letters', async () => {
  const all: ModSettings = { ...structuredClone(MODS), saves: { ...SAVES, seen: false } }
  const pages = structuredClone(FROST.pages)
  for (const one of pages.flatMap(({ settings }) => settings)) {
    delete one.kept
    delete one.failed
  }
  all.mods = [{ ...FROST, pages, name: 'frostmenu', unseen: true }]
  await open({ mods: all })
  await act(async () => lineOf('In every save')!.click())
  expect(say()).toContain('Change a mod at the left')
  await act(async () => lineOf('Frost')!.click())
  await press('Cold hurts')
  expect(status()).toBe('1 change. Save to use it from the next launch.')
  all.mods[0].name = 'FrostMenu'
  await act(async () => dispatchEvent(new Event('focus')))
  await wait(50)
  expect(status()).toBe('1 change. Save to use it from the next launch.')
  await saveAll()
  expect(lineOf('Earlier changes')!.textContent).toBe('Earlier changes1')
  all.mods[0].name = 'frostmenu'
  await act(async () => dispatchEvent(new Event('focus')))
  await wait(50)
  expect(lineOf('Earlier changes')!.textContent).toBe('Earlier changes1')
})

test('two names in a JSON file can differ only in their letters', async () => {
  const both = ['size', 'Size'].map((id, i) =>
    own({ id, kind: 'text', title: 'Size ' + i, place: 'file', value: i, default: i }),
  )
  const all = only(both)
  all.mods[0].name = 'Lamp.json'
  const { sent } = await open({ mods: all })
  await enter(row('Size 1').querySelector('input')!, '7')
  await saveAll()
  expect(sent.map(({ id, value }) => [id, value])).toEqual([['Size', '7']])
  expect(row('Size 0').querySelector('input')!.value).toBe('0')
})
