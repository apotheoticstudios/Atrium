import { act } from 'react'
import { expect, test } from 'vitest'
import type { LaunchState } from '../launcher'
import type { Need, Problem, ProblemsApi } from '../problems'
import type { Workspace } from '../types'
import {
  add,
  button,
  column,
  deployment,
  dispatch,
  key,
  labelled,
  launcher,
  library,
  link,
  load,
  mount,
  press,
  problems,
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
import { details, mod, nexus } from './site'

const titles = () => column('.words b')
const row = (title: string) => {
  const own = [...document.querySelectorAll<HTMLElement>('.at-problems .at-mod')]
  const found = own.find((el) => el.querySelector('b')!.textContent === title)
  if (!found) throw Error('No problem ' + title + ' in ' + titles().join(', '))
  return found
}
const inRow = (title: string, label: string) => {
  const own = [...row(title).querySelectorAll('button')]
  return own.find((b) => b.textContent === label)
}
async function pressIn(title: string, label: string) {
  const found = inRow(title, label)
  if (!found || found.disabled) throw Error(`Missing or disabled button ${label} of ${title}`)
  await act(async () => found.click())
  await wait()
}
const modOf = ({ variants }: Workspace, name: string) => variants.find((v) => v.name === name)!
const page = (nexusMod: number, name = 'Page ' + nexusMod): Need => ({
  modId: null,
  nexusMod,
  name,
  note: '',
})
/** A game folder, so that only the mods can have problems. */
const demo = () => launcher(null, { type: 'demo' })
/** The rows of the profile, by name. */
const rows = async () => {
  const data = await load()
  return (await profile()).rows.map(
    (r) => data.variants.find((v) => v.id === r.variantId)!.name + (r.enabled ? '' : ' off'),
  )
}
const problem = (more: Partial<Problem>): Problem => ({
  key: 'X',
  level: 'warning',
  title: 'X',
  text: 'Text.',
  files: [],
  mods: [],
  fix: null,
  silenced: false,
  ...more,
})
const fake = (list: ProblemsApi['list'], more: Partial<ProblemsApi> = {}) => ({
  problems: { ...problems, list, ...more },
})

test('Deploy puts its own problem right, and then nothing is left', async () => {
  await demo()
  await deployment.choose()
  await mount()
  await visit('problems')
  expect(titles()).toEqual(['Deployment'])
  // An empty profile has nothing to deploy, and the button says so.
  expect(inRow('Deployment', 'Deploy')!.disabled).toBe(true)
  expect(inRow('Deployment', 'Deploy')!.dataset.hint).toBe('This profile has no mods.')

  await twoMods()
  await mount()
  await visit('problems')
  expect(titles()).toContain('Deployment')
  await pressIn('Deployment', 'Deploy')
  await wait(300)
  expect(titles()).not.toContain('Deployment')
  // Only what is wrong with the mods is left.
  for (const title of titles()) await pressIn(title!, 'Hide')
  expect(text('.at-off')).toBe('No problems')
})

test('without a game folder, the way on is in Settings', async () => {
  await mount()
  await visit('problems')
  expect(titles()[0]).toBe('Game folder')
  expect(row('Game folder').querySelector('[role=img]')!.getAttribute('aria-label')).toBe(
    'Stops Skyrim',
  )
  expect(inRow('Game folder', 'Hide')!.disabled).toBe(true)
  await pressIn('Game folder', 'Open Settings')
  expect(link('settings').getAttribute('aria-current')).toBe('page')
  await demo()
  await visit('problems')
  expect(titles()).not.toContain('Game folder')
})

test('Disable turns off mods without effect, and Undo brings them back', async () => {
  await demo()
  await twoMods()
  await mount()
  await visit('problems')
  expect(row('Mods without effect').textContent).toContain('Oak 1.0: Other mods replace all')
  expect(inRow('Mods without effect', 'Disable')!.dataset.hint).toBe('Turns off Oak')
  await pressIn('Mods without effect', 'Disable')
  expect(inRow('Mods without effect', 'Disable')!.disabled).toBe(true)
  await saved()
  expect(await rows()).toEqual(['Oak off', 'Snow'])
  expect(titles()).not.toContain('Mods without effect')
  await key(document.body, 'z', { ctrlKey: true })
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow'])
  expect(titles()).toContain('Mods without effect')
})

test('Enable turns on what a mod needs, or adds it to the profile', async () => {
  await demo()
  const [oak, snow] = await twoMods()
  await add('Fir', 3)
  const data = await load()
  const needs = ['Snow', 'Fir'].map((name) => ({ ...page(1), modId: modOf(data, name).modId }))
  await problems.setNeeds(
    modOf(data, 'Oak').modId,
    needs.map((need) => ({ ...need, nexusMod: null })),
  )
  const target = { id: 'default', revision: 2 }
  await dispatch({ type: 'save', target, rows: [oak, { ...snow, enabled: false }] })
  await mount()
  await visit('problems')
  await pressIn('Snow is missing', 'Enable')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow'])
  expect(titles()).not.toContain('Snow is missing')
  await pressIn('Fir is missing', 'Enable')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow', 'Fir'])
  expect(titles().join()).not.toContain('is missing')
})

test('a page with several mods asks which one is meant', async () => {
  await demo()
  const [oak] = await twoMods()
  await add('Fir', 3, '1.0', { modId: 77, fileId: 1 })
  await add('Fir patch', 4, '1.0', { modId: 77, fileId: 2 })
  await problems.setNeeds(modOf(await load(), 'Oak').modId, [page(77, 'Firs')])
  await dispatch({ type: 'save', target: { id: 'default', revision: 2 }, rows: [oak] })
  await mount()
  await visit('problems')
  await pressIn('Firs is missing', 'Enable')
  const names = [...document.querySelectorAll('[role=menuitem]')].map((el) => el.textContent)
  expect(names.sort()).toEqual(['Fir', 'Fir patch'])
  await press('Fir patch')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Fir patch'])
  expect(titles()).not.toContain('Firs is missing')
})

test('what is not in the library opens in Browse', async () => {
  const asked: number[] = []
  const { api } = nexus({
    details: async (id) => {
      asked.push(id)
      return details(id, { mod: mod(id, { name: 'Firs' }) })
    },
  })
  await demo()
  await twoMods()
  await problems.setNeeds(modOf(await load(), 'Oak').modId, [page(77, 'Firs')])
  await mount({ nexus: api })
  await visit('problems')
  await pressIn('Firs is missing', 'Show in Browse')
  await wait(300)
  expect(link('browse').getAttribute('aria-current')).toBe('page')
  expect(asked).toEqual([77])
  expect(text('.at-page h2')).toBe('Firs')
})

test('Reinstall opens the stored files and says when they leave no choice', async () => {
  await demo()
  await twoMods()
  await mount()
  await visit('problems')
  await pressIn('Nothing for Skyrim', 'Reinstall')
  expect(text('dialog .left')).toBe('1 of 2')
  expect(text('dialog')).toContain('leaves nothing to choose')
  await press('Skip')
  await press('Import')
  expect(text('.at-note')).toContain('Already in the library')
  expect(link('problems').getAttribute('aria-current')).toBe('page')
  expect(await rows()).toEqual(['Oak', 'Snow'])

  const reinstall = async () => {
    throw { message: 'The library lost this archive.' }
  }
  await mount({ library: { ...library, reinstall } })
  await visit('problems')
  await pressIn('Nothing for Skyrim', 'Reinstall')
  expect(text('.at-note')).toContain('The library lost this archive.')
  expect(document.querySelector('dialog')).toBeNull()
})

test('SkyHUD without settings leads to its presets, or to its page', async () => {
  await demo()
  await twoMods()
  const oak = modOf(await load(), 'Oak').id
  const title = 'SkyHUD has no settings file'
  const own = problem({ key: 'SKYHUD_PRESET', title, fix: 'reinstall', mods: [oak] })
  const asked: string[] = []
  const reinstall: typeof library.reinstall = async (id) => {
    asked.push(id)
    return library.reinstall(id)
  }
  await mount({ ...fake(async () => [own]), library: { ...library, reinstall } })
  await visit('problems')
  // Skyrim starts with it, so the menu shows no number.
  expect(link('problems').textContent!.trim()).toBe('Problems')
  await pressIn(title, 'Choose a preset')
  expect(asked).toEqual([oak])
  expect(document.querySelector<HTMLInputElement>('dialog input')!.value).toBe('Oak')

  const pages: number[] = []
  const { api } = nexus({
    details: async (id) => {
      pages.push(id)
      return details(id, { mod: mod(id, { name: 'SkyHUD' }) })
    },
  })
  await mount({ ...fake(async () => [{ ...own, fix: null, mods: [] }]), nexus: api })
  await visit('problems')
  await pressIn(title, 'Show in Browse')
  await wait(300)
  expect(link('browse').getAttribute('aria-current')).toBe('page')
  expect(pages).toEqual([463])
})

test('Run starts the tool, and the page checks again once it has ended', async () => {
  const tool = {
    ...{ id: 'p', name: 'Pandora', path: 'C:\\P.exe', kind: 'pandora' },
    ...{ arguments: '', suggested: '', pinned: false },
  }
  const state = (status: 'ready' | 'missing' | 'unsupported'): LaunchState => ({
    ...{ platform: 'Windows', checks: [], blockers: 0, report: null, data: null, game: null },
    tools: [{ ...tool, status }],
  })
  const ran: string[] = []
  let now: LaunchState = { ...state('ready'), tools: [] }
  const start: typeof launcher = async (_, action) => {
    if (action.type === 'runTool') ran.push(action.id)
    return now
  }
  let end = () => {}
  let list = [
    problem({ key: 'NEEDS_BEHAVIOUR', title: 'Animations need a tool', fix: 'run' }),
    problem({ key: 'OUTDATED_OUTPUT:dyndolod', title: 'DynDOLOD should run again', fix: 'run' }),
  ]
  const own = fake(async () => list, {
    ended: async (cb) => {
      end = cb
      return () => {}
    },
  })
  await mount({ ...own, launcher: start })
  await visit('problems')
  await pressIn('Animations need a tool', 'Open Tools')
  expect(link('tools').getAttribute('aria-current')).toBe('page')

  now = state('unsupported')
  await mount({ ...own, launcher: start })
  await visit('problems')
  expect(inRow('Animations need a tool', 'Run')!.dataset.hint).toContain('does not run on this PC')
  now = state('ready')
  await mount({ ...own, launcher: start })
  await visit('problems')
  // Another tool cannot help.
  expect(inRow('DynDOLOD should run again', 'Open Tools')).toBeDefined()
  await pressIn('Animations need a tool', 'Run')
  expect(ran).toEqual(['p'])
  list = list.slice(1)
  await act(async () => end())
  await wait()
  expect(titles()).toEqual(['DynDOLOD should run again'])
})

test('a hidden problem stays hidden until it is shown again', async () => {
  await demo()
  await twoMods()
  await mount()
  await visit('problems')
  const before = titles()
  const [first, next] = before as string[]
  const hide = inRow(first, 'Hide')!
  await act(async () => hide.focus())
  await pressIn(first, 'Hide')
  expect(titles()).toEqual(before.slice(1))
  // The next one has the focus, so that the keyboard does not start over.
  expect(document.activeElement).toBe(row(next))
  await mount()
  await visit('problems')
  expect(titles()).toEqual(before.slice(1))
  await press('Hidden1')
  expect(titles()).toEqual([first])
  await pressIn(first, 'Show')
  expect(titles()).toHaveLength(before.length)
  expect(button('Hidden1')).toBeUndefined()
})

test('problems are in groups that fold, the worst first', async () => {
  const of = (key: string, more: Partial<Problem> = {}) => problem({ key, title: key, ...more })
  const list = [
    of('Old.esp', { level: 'blocked' }),
    of('textures/a.dds', { level: 'blocked' }),
    ...['Deployment', 'LAST_RUN:4', 'plugin_old', 'skse_version', 'address_library'].map((key) =>
      of(key),
    ),
    of('OUTDATED_OUTPUT:bodyslide', { level: 'hint' }),
    of('NO_CRASH_LOGGER', { level: 'hint' }),
    of('NEEDS:nexus:7', { level: 'hint', need: page(7) }),
  ]
  await mount(fake(async () => list))
  await visit('problems')
  const heads = () => [...document.querySelectorAll('.at-kind')].map((el) => el.textContent)
  const groups = ['Plugins2', 'Mods2', 'Setup1', 'Crashes2', 'Requirements2', 'Tools1']
  expect(heads()).toEqual(groups)
  const inGroup = (name: string) =>
    [...labelled(name).querySelectorAll('.words b')].map((el) => el.textContent)
  expect(inGroup('Plugins')).toEqual(['Old.esp', 'plugin_old'])
  expect(inGroup('Mods')).toEqual(['textures/a.dds', 'skse_version'])
  expect(inGroup('Requirements')).toEqual(['address_library', 'NEEDS:nexus:7'])

  await press('Plugins2')
  expect(inGroup('Plugins')).toEqual([])
  // A closed one still says that something in it stops Skyrim.
  expect(labelled('Plugins').querySelector('[role=img]')!.getAttribute('aria-label')).toBe(
    'Stops Skyrim',
  )
  const plugins = button('Plugins2')!
  await act(async () => plugins.focus())
  await key(plugins, 'ArrowDown')
  expect(document.activeElement).toBe(button('Mods2'))

  // It stays closed, but a search looks in it.
  await mount(fake(async () => list))
  await visit('problems')
  expect(inGroup('Plugins')).toEqual([])
  await type(labelled('Search problems'), 'old')
  expect(heads()).toEqual(['Plugins2'])
  expect(inGroup('Plugins')).toEqual(['Old.esp', 'plugin_old'])
  await type(labelled('Search problems'), '')
  await press('Plugins2')
  expect(inGroup('Plugins')).toHaveLength(2)

  await press('Hints, 3')
  expect(heads()).toEqual(['Crashes1', 'Requirements1', 'Tools1'])
})

test('about 2,000 problems can be searched, filtered and walked through', async () => {
  await demo()
  const own = []
  for (let i = 1; i <= 20; i++) own.push(await add('Mod ' + i, i))
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows: own })
  const { variants } = await load()
  for (const [i, { modId }] of variants.entries()) {
    const needs = Array.from({ length: 100 }, (_, n) => page(1000 + i * 100 + n))
    await problems.setNeeds(modId, needs)
  }
  await mount()
  await visit('problems')
  await wait(500)
  const all = titles().length
  expect(all).toBeGreaterThanOrEqual(2000)
  const tabs = () => document.querySelectorAll('.at-problems :is(.at-mod, .at-kind)[tabindex="0"]')
  expect(tabs()).toHaveLength(1)
  const first = tabs()[0] as HTMLElement
  expect(first.textContent).toBe('Setup1')
  expect(button('Requirements2,000')).toBeDefined()
  await act(async () => first.focus())
  await key(first, 'ArrowDown')
  expect(document.activeElement).toBe(document.querySelector('.at-problems .at-mod'))
  expect(tabs()).toHaveLength(1)
  expect(tabs()[0]).toBe(document.activeElement)
  await key(document.activeElement!, 'End')
  expect(document.activeElement).toBe([...document.querySelectorAll('.at-mod')].at(-1))
  await type(labelled('Search problems'), 'page 1234')
  expect(titles()).toEqual(['Page 1234 is missing'])
  await type(labelled('Search problems'), 'zzz')
  expect(text('.at-none')).toBe('No problems match.')
  await type(labelled('Search problems'), '')
  // Of 19 mods without effect, the text only names five.
  await pressIn('Mods without effect', 'Show all')
  expect(document.querySelectorAll('dialog li')).toHaveLength(19)
  await press('Done')
  await press('Hints, 1')
  expect(titles()).toEqual(['Mods without effect'])
}, 60_000)

test('a check that fails says why, and mods that go round in a circle lead to Conflicts', async () => {
  let works = false
  let finish = () => {}
  const list: ProblemsApi['list'] = async () => {
    if (!works) throw { code: 'TARGET_IO', message: 'Could not read a file.' }
    await new Promise<void>((done) => (finish = done))
    return []
  }
  await mount(fake(list))
  await visit('problems')
  expect(text('.at-off')).toContain('Could not read a file.')
  works = true
  await press('Try again')
  expect(text('.at-off')).toContain('Checking every file')
  await act(async () => finish())
  await wait()
  expect(text('.at-off')).toBe('No problems')

  // The library does not save a circle, but an older version could.
  const circle = async () => {
    throw { code: 'RULE_CYCLE', message: 'Resolve priority cycles in Conflicts.' }
  }
  await mount(fake(circle))
  await visit('problems')
  await press('Open Conflicts')
  expect(link('conflicts').getAttribute('aria-current')).toBe('page')
})

test('Check requirements asks Nexus Mods, shows how far it is and can be stopped', async () => {
  let tell = (_done: number, _total: number) => {}
  let finish = () => {}
  let stopped = 0
  let checks = 0
  const own = fake(
    async () => {
      checks++
      return []
    },
    {
      learn: async () => {
        await new Promise<void>((done) => (finish = done))
        return problems.sources()
      },
      progress: async (cb) => {
        tell = cb
        return () => {}
      },
      stop: async () => void stopped++,
    },
  )
  await twoMods()
  await mount(own)
  await visit('problems')
  await press('Check requirements')
  await act(async () => tell(15, 60))
  // It goes on while another page is open.
  await visit('mods')
  await visit('problems')
  await press('Asking Nexus Mods 25%')
  expect(stopped).toBe(1)
  expect(button('Asking Nexus Mods 25%')!.disabled).toBe(true)
  const before = checks
  await act(async () => finish())
  await wait()
  expect(checks).toBe(before + 1)
  expect(button('Check requirements')!.disabled).toBe(false)
  // Neither Oak nor Snow is known to be from there.
  expect(text('.at-note')).toContain('Nothing to check')

  await mount({
    problems: {
      ...own.problems,
      learn: async () => {
        throw { code: 'OFFLINE', message: 'Can’t reach Nexus Mods.' }
      },
    },
  })
  await visit('problems')
  await press('Check requirements')
  expect(text('.at-note')).toContain('Can’t reach Nexus Mods.')
})

test('details say why a mod does nothing, and what it needs can be changed there', async () => {
  await demo()
  await twoMods()
  const site = nexus({ details: async (id) => details(id, { mod: mod(id, { name: 'Firs' }) }) })
  await mount({ nexus: site.api })
  await rightClick(labelled('Oak'))
  await press('Details')
  expect(text('dialog .body')).toContain('Other mods replace all of its files: Snow 1.0.')
  await act(async () => labelled('Oak').click())
  await press('Needs')
  expect(text('dialog .body')).toContain('Nothing is known.')
  const input = () => query<HTMLInputElement>('dialog input')
  expect(button('Add')!.disabled).toBe(true)
  await type(input(), 'snow')
  await press('Add')
  await type(input(), 'https://www.nexusmods.com/skyrimspecialedition/mods/77')
  await press('Add')
  expect(input().value).toBe('')
  const oak = modOf(await load(), 'Oak').modId
  const own = async () => (await problems.needs())[oak]?.own.map((need) => need.name)
  expect(await own()).toEqual(['Snow', 'Firs'])
  await press('Remove Snow')
  expect(await own()).toEqual(['Firs'])
  await press('Remove Firs')
  expect(await own()).toBeUndefined()
  expect(text('dialog .body')).toContain('Nothing is known.')
})

/** Longer than the page waits after the last change. It only draws between two waits. */
async function checked(times = 15) {
  while (times--) await wait(100)
}
const turn = async (name: string) => {
  const own = [...document.querySelectorAll<HTMLElement>('main [role=row]')]
  const row = own.find((el) => el.textContent!.includes(name))!
  await act(async () => row.querySelector<HTMLElement>('[role=switch]')!.click())
}
const isRed = () => link('problems').classList.contains('alert')

test('a missing master turns Problems red on every page, until a fix clears it', async () => {
  const rows = await twoMods()
  await dispatch({
    type: 'save',
    target: { id: 'default', revision: 2 },
    rows: [rows[0], { ...rows[1], enabled: false }],
  })
  const lost = problem({ key: 'Oak.esp', level: 'blocked', title: 'Oak.esp' })
  let checks = 0
  let finish = () => {}
  const list: ProblemsApi['list'] = async () => {
    if (++checks > 1) await new Promise<void>((done) => (finish = done))
    return (await profile()).rows[1].enabled ? [] : [lost, { ...lost, key: 'b' }]
  }
  await mount(fake(list))
  expect(isRed()).toBe(false)
  expect(link('problems').dataset.hint).toBeUndefined()
  await checked()
  expect(isRed()).toBe(true)
  expect(link('problems').dataset.hint).toBe('2 stop Skyrim')
  expect(link('problems').getAttribute('aria-label')).toBe('Problems, 2 stop Skyrim')

  await turn('Snow')
  await checked()
  expect(checks).toBe(2)
  // It stays red until the check is over.
  expect(isRed()).toBe(true)
  await act(async () => finish())
  await wait()
  expect(isRed()).toBe(false)
  expect(link('problems').getAttribute('aria-label')).toBeNull()
})

test('neither a warning nor a hidden problem turns Problems red', async () => {
  const list = [
    problem({ key: 'a' }),
    problem({ key: 'b', level: 'hint' }),
    problem({ key: 'c', level: 'blocked', silenced: true }),
  ]
  await mount(fake(async () => list))
  await checked()
  expect(isRed()).toBe(false)
  await visit('problems')
  expect(titles()).toHaveLength(2)
})

test('several changes make one check, and one that gave way starts again', async () => {
  await twoMods()
  let checks = 0
  let gives = false
  const list: ProblemsApi['list'] = async () => {
    checks++
    if (gives) throw { code: 'CANCELLED', message: 'Cancelled.' }
    return []
  }
  await mount(fake(list))
  await checked()
  expect(checks).toBe(1)
  for (let i = 0; i < 10; i++) {
    await turn(i % 2 ? 'Oak' : 'Snow')
    await wait(150)
  }
  expect(checks).toBe(1)
  gives = true
  await checked()
  expect(checks).toBe(2)
  gives = false
  await visit('problems')
  expect(checks).toBe(3)
  expect(text('.at-off')).toBe('No problems')
  // Nothing changed since.
  await visit('mods')
  await checked()
  expect(checks).toBe(3)
})

test('Atrium asks by itself what new mods need, and only once', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 5, fileId: 1 })
  const fir = await add('Fir', 2, '1.0', { modId: 77, fileId: 1 })
  const own = await add('Own', 3)
  const at = async () => ({ id: 'default', revision: (await profile()).revision })
  await dispatch({ type: 'save', target: await at(), rows: [oak, own] })
  const site = nexus()
  const sources = async () => {
    const all = (await problems.sources())!
    site.known.sources = all.map((s) => ({ ...s, fileId: 1, checked: null, outcome: null }))
  }
  await sources()
  const asked: number[][] = []
  let checks = 0
  let fails = false
  const props = fake(
    async () => {
      checks++
      return []
    },
    {
      ask: async (pages) => {
        asked.push(pages)
        if (fails) throw { code: 'OFFLINE', message: 'Can’t reach Nexus Mods.' }
      },
    },
  )
  await mount({ ...props, nexus: site.api })
  await checked(25)
  expect(asked).toEqual([[5]])
  expect(checks).toBeGreaterThan(1)
  // The answer counts for a while, also after a restart.
  await mount({ ...props, nexus: site.api })
  await checked()
  expect(asked).toHaveLength(1)
  await visit('problems')
  expect(text('.at-logbar')).not.toContain('could not check')

  // A new one, without a connection.
  await dispatch({ type: 'save', target: await at(), rows: [oak, own, fir] })
  fails = true
  await mount({ ...props, nexus: site.api })
  await checked()
  expect(asked).toEqual([[5], [77]])
  expect(document.querySelector('.at-note')).toBeNull()
  await visit('problems')
  expect(text('.at-logbar p')).toContain('Can’t reach Nexus Mods.')
  await checked()
  expect(asked).toHaveLength(2)
  // It works by hand.
  await press('Check requirements')
  expect(document.querySelector('.at-logbar p')).toBeNull()

  // Without an account, it does not even ask.
  localStorage.removeItem('atrium.needs')
  await mount({ ...props, nexus: { ...site.api, account: async () => null } })
  await checked()
  expect(asked).toHaveLength(2)
  await visit('problems')
  expect(text('.at-logbar p')).toContain('Sign in to Nexus Mods in Settings.')
})
