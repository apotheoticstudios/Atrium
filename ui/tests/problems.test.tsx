import { act } from 'react'
import { expect, test } from 'vitest'
import type { LaunchState } from '../launcher'
import type { NexusFile } from '../nexus'
import type { Need, Problem, ProblemsApi } from '../problems'
import type { Row, Workspace } from '../types'
import {
  add,
  button,
  column,
  deployment,
  dispatch,
  field,
  installed,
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
import { details, file, mod, nexus } from './site'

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
  optional: false,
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

/** The lines at the left, each with its number and the sign of its worst problem. */
const rail = () =>
  [...document.querySelectorAll('.at-lograil .ln')].map((el) =>
    [...el.children].map((part) => part.textContent).join(' '),
  )
const pick = async (name: string) => {
  const own = [...document.querySelectorAll<HTMLElement>('.at-lograil .ln')]
  await act(async () => own.find((el) => el.firstElementChild!.textContent === name)!.click())
}

test('a profile that is not deployed has no problem because of that', async () => {
  await demo()
  await deployment.choose()
  await twoMods()
  await mount()
  await visit('problems')
  const { id, revision } = await profile()
  expect((await launcher({ id, revision }, { type: 'check' }))!.checks).toContainEqual(
    expect.objectContaining({ label: 'Deployment', level: 'warning' }),
  )
  expect(titles().join()).not.toMatch(/deploy/i)
  // Only what is wrong with the mods is there.
  for (const title of titles()) await pressIn(title!, 'Hide')
  expect(text('.at-off')).toBe('No problems.')
  expect(link('problems').classList.contains('alert')).toBe(false)
})

test('without a game folder, one press looks for Skyrim, or leads to Settings', async () => {
  const title = 'Atrium can’t find Skyrim'
  let here = false
  await mount({
    launcher: async (target, action) => {
      if (action.type !== 'detect') return launcher(target, action)
      return launcher(target, { type: here ? 'demo' : 'status' })
    },
  })
  await visit('problems')
  expect(titles()[0]).toBe(title)
  expect(row(title).querySelector('[role=img]')!.getAttribute('aria-label')).toBe('Stops Skyrim')
  expect(inRow(title, 'Hide')!.disabled).toBe(true)
  await pressIn(title, 'Find Skyrim')
  expect(text('.at-note')).toContain('It is in none of the Steam libraries.')
  await press('Open Settings')
  expect(link('settings').getAttribute('aria-current')).toBe('page')
  await visit('problems')
  here = true
  await pressIn(title, 'Find Skyrim')
  await wait(300)
  expect(titles()).not.toContain(title)
})

test('Disable turns off mods without effect, and Undo brings them back', async () => {
  await demo()
  await twoMods()
  await mount()
  await visit('problems')
  expect(row('Mods without effect').textContent).toContain('Oak 1.0: Other mods replace all')
  expect(inRow('Mods without effect', 'Disable')!.dataset.hint).toBe('Disable Oak')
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

test('two mods that do not work together are a warning until one is disabled or it is taken back', async () => {
  await demo()
  await twoMods()
  await add('Fir', 3)
  await mount()
  await visit('mods')
  const open = async (name: string) => {
    await rightClick(labelled(name).closest('.at-mod')!)
    await press('Does not work with')
  }
  const listed = () =>
    [...document.querySelectorAll('.at-clashes .at-facts b')].map((el) => el.textContent)
  await open('Oak')
  const input = field('Does not work with')
  const offered = [...document.querySelectorAll<HTMLOptionElement>('.at-clashes option')]
  expect(offered.map((el) => el.value).sort()).toEqual(['Fir', 'Snow'])
  await type(input, 'Sno')
  expect(button('Add')!.disabled).toBe(true)
  for (const name of ['snow', 'Fir']) {
    await type(input, name)
    await press('Add')
    expect(input.value).toBe('')
  }
  expect(listed()).toEqual(['Fir', 'Snow'])
  await press('Remove Fir')
  expect(listed()).toEqual(['Snow'])
  await press('Done')
  // It is the same for the other mod.
  await open('Snow')
  expect(listed()).toEqual(['Oak'])
  await press('Done')

  const title = 'Oak and Snow do not work together'
  await visit('problems')
  await wait(300)
  expect(row(title).querySelector('[role=img]')!.getAttribute('aria-label')).toBe('Warning')
  expect(link('problems').classList.contains('alert')).toBe(false)
  // Nothing happens before somebody chooses.
  expect(await rows()).toEqual(['Oak', 'Snow'])
  await pressIn(title, 'Choose one')
  const items = [...document.querySelectorAll('[role=menuitem]')].map((el) => el.textContent)
  expect(items).toEqual(['Disable Oak', 'Disable Snow', 'They work together'])
  await press('Disable Snow')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow off'])
  expect(titles()).not.toContain(title)

  await key(document.body, 'z', { ctrlKey: true })
  await saved()
  await pressIn(title, 'Choose one')
  await press('They work together')
  await wait(300)
  expect(titles()).not.toContain(title)
  expect(await rows()).toEqual(['Oak', 'Snow'])
  expect(await problems.clashes()).toEqual([])
})

test('a mark that cannot be taken back says so and stays', async () => {
  await demo()
  const [oak, snow] = await twoMods()
  const { variants } = await load()
  const [one, other] = [oak, snow].map((r) => variants.find((v) => v.id === r.variantId)!.modId)
  await problems.setClash(one, other, true)
  const setClash = async () => {
    throw { code: 'LIBRARY_BUSY', message: 'Try again soon.' }
  }
  await mount({ problems: { ...problems, setClash } })
  await visit('mods')
  await rightClick(labelled('Oak').closest('.at-mod')!)
  await press('Does not work with')
  await press('Remove Snow')
  expect(text('.at-clashes [role=alert]')).toBe('Try again soon.')
  expect(button('Remove Snow')!.disabled).toBe(false)
  await press('Done')
  await visit('problems')
  await wait(300)
  const title = 'Oak and Snow do not work together'
  await pressIn(title, 'Choose one')
  await press('They work together')
  await wait(300)
  expect(text('.at-note')).toContain('Try again soon.')
  expect(inRow(title, 'Choose one')!.disabled).toBe(false)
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

test('what is not in the library is installed in one press', async () => {
  const site = nexus({ details: async (id) => details(id, { mod: mod(id, { name: 'Firs' }) }) })
  await demo()
  await twoMods()
  const optional = { ...page(78, 'Elms'), note: 'Optional' }
  await problems.setNeeds(modOf(await load(), 'Oak').modId, [page(77, 'Firs'), optional])
  await mount({ nexus: site.api })
  await visit('problems')
  const title = 'Firs is missing'
  // What only some people need is no problem.
  expect(titles().join()).not.toContain('Elms')
  await pressIn(title, 'Install')
  expect(site.done).toContain('download 77 10')
  // The row says how far it is, so that nobody has to look elsewhere.
  await site.set('77-10', { state: 'running', done: 1024, total: 2048 })
  expect(row(title).textContent).toContain('1 KB of 2 KB')
  expect(link('problems').getAttribute('aria-current')).toBe('page')
  expect(inRow(title, 'Downloading')!.disabled).toBe(true)
  await site.set('77-10', {
    state: 'failed',
    error: { code: 'OFFLINE', message: 'No connection.' },
  })
  expect(row(title).textContent).toContain('No connection.')
  expect(inRow(title, 'Install')!.disabled).toBe(false)

  // Without the desktop app, nothing can be downloaded.
  await mount()
  await visit('problems')
  expect(inRow(title, 'Install')!.disabled).toBe(true)
})

test('Fix all turns on and installs what is needed, and leaves out what needs a question', async () => {
  const site = nexus()
  await demo()
  const [oak, snow] = await twoMods()
  await add('Fir', 3)
  await add('Elm', 4, '1.0', { modId: 90, fileId: 1 })
  await add('Elm patch', 5, '1.0', { modId: 90, fileId: 2 })
  const target = { id: 'default', revision: 2 }
  await dispatch({ type: 'save', target, rows: [oak, { ...snow, enabled: false }] })
  const data = await load()
  const own = (name: string, key = name) =>
    problem({
      ...{ key, title: key, fix: 'enable' },
      need: { ...page(1), modId: modOf(data, name).modId, nexusMod: null },
    })
  const list = [
    own('Snow'),
    own('Fir'),
    // Two mods can need the same one.
    own('Fir', 'Fir again'),
    problem({ key: 'a', title: 'a', need: page(77) }),
    problem({ key: 'b', title: 'b', need: page(77) }),
    problem({ key: 'address_library', title: 'c', page: 78 }),
    problem({ key: 'd', title: 'd', fix: 'enable', need: page(90) }),
    problem({ key: 'e', title: 'e', fix: 'disable', mods: [oak.variantId] }),
    problem({ key: 'SKSE', title: 'SKSE', page: 30379 }),
    problem({ key: 'f', title: 'f', need: page(79), silenced: true }),
  ]
  await mount({ ...fake(async () => list), nexus: site.api })
  await visit('problems')
  expect(button('Fix all 4')!.dataset.hint).toBe(
    'Enables 2 mods and installs 2 mods from Nexus Mods, with what they require',
  )
  await pick('Setup')
  expect(inRow('SKSE', 'Show in Browse')).toBeDefined()
  expect(document.querySelector('.at-logbar .at-use')).toBeNull()
  await pick('All')
  await press('Fix all 4')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow', 'Fir'])
  expect(site.done.filter((what) => what.startsWith('download'))).toEqual([
    'download 77 10',
    'download 78 10',
  ])
  // It was one change, so one press takes it back.
  await press('Undo')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow off'])
})

test('one of several that a mod needs is recommended, or the person picks it', async () => {
  const site = nexus()
  const [oak, snow] = await twoMods()
  await add('Skin', 3, '1.0', { modId: 71, fileId: 1 })
  const body = await add('Mine', 4, '1.0', { modId: 31126, fileId: 1 })
  const use = async (rows: Row[]) => {
    const target = { id: 'default', revision: (await profile()).revision }
    await dispatch({ type: 'save', target, rows })
  }
  await use([oak, snow, body])
  const options = [
    { ...page(70), name: 'Skin CBBE', fits: 'cbbe' as const, choice: 0 },
    { ...page(71), name: 'Skin BHUNP', fits: 'bhunp' as const, choice: 0 },
  ]
  const unclear = { ...page(77), check: true }
  const list = [
    problem({ key: 'a', title: 'a', need: options[0], choices: options }),
    problem({ key: 'b', title: 'b', level: 'hint', need: unclear }),
    problem({ key: 'c', title: 'c', need: page(78) }),
  ]
  const props = { ...fake(async () => list), nexus: site.api }
  await mount(props)
  await visit('problems')
  // Fix all neither decides that, nor whether an unclear one is needed.
  expect(document.querySelector('.at-logbar .at-use')).toBeNull()
  expect(inRow('b', 'Install')).toBeDefined()
  expect(row('a').textContent).toContain('Recommended: Skin BHUNP, because you use BHUNP.')
  // It is in the library, so nothing is downloaded.
  await pressIn('a', 'Enable')
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow', 'Mine', 'Skin'])
  expect(site.done.filter((what) => what.startsWith('download'))).toEqual([])

  await use([oak, snow])
  await mount(props)
  await visit('problems')
  expect(row('a').textContent).not.toContain('Recommended')
  await pressIn('a', 'Choose one')
  await press('Skin CBBE')
  expect(site.done.filter((what) => what.startsWith('download'))).toEqual(['download 70 10'])
})

test('a mod with a file for another Skyrim is updated if there is a newer one', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 5, fileId: 1 })
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows: [oak] })
  const site = nexus()
  const own = problem({ key: 'skse_version', fix: 'disable', mods: [oak.variantId] })
  const props = { ...fake(async () => [own]), nexus: site.api }
  await mount(props)
  await visit('problems')
  expect(inRow('X', 'Disable')!.dataset.hint).toBe('Disable Oak')
  const outcome = { type: 'newer' as const, fileId: 9, name: 'Oak', version: '2.0', uploaded: 1 }
  site.known.sources = [{ ...oak, modId: 5, fileId: 1, checked: 1, outcome }]
  await mount(props)
  await visit('problems')
  await pressIn('X', 'Update')
  expect(site.done).toContain('download 5 9')

  // Fix all does that too.
  const other = problem({ key: 'a', title: 'a', need: page(77) })
  const again = nexus()
  again.known.sources = site.known.sources
  await mount({ ...fake(async () => [own, other]), nexus: again.api })
  await visit('problems')
  expect(button('Fix all 2')!.dataset.hint).toBe(
    'Updates 1 mod and installs 1 mod from Nexus Mods, with what they require',
  )
  await press('Fix all 2')
  expect(again.done.filter((what) => what.startsWith('download'))).toEqual([
    'download 5 9',
    'download 77 10',
  ])
})

test('a mod for another Skyrim gets the file for this one, or can be turned off', async () => {
  const oak = await add('Oak', 1, '1.0', { modId: 5, fileId: 1 })
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows: [oak] })
  const own = problem({ key: 'skse_version', fix: 'disable', mods: [oak.variantId] })
  const base = fake(async () => [own])
  const game = { folder: 'C:\\Skyrim', runtime: '1.6.1170', skse: true, valid: true }
  const start = async (files: NexusFile[]) => {
    const site = nexus({ details: async (id) => details(id, { files }) })
    await mount({
      ...base,
      nexus: site.api,
      launcher: async (target, action) =>
        ({ ...(await launcher(target, action))!, game }) as Awaited<ReturnType<typeof launcher>>,
    })
    await visit('problems')
    await pressIn('X', 'Get the right file')
    return site.done.filter((what) => what.startsWith('download'))
  }
  const here = file(1, { name: 'Oak', description: 'For 1.7.104' })
  const right = { name: 'Oak AE', description: 'For 1.6.1170', category: 'OLD_VERSION', primary: 0 }
  expect(await start([here, file(2, right)])).toEqual(['download 5 2'])
  expect(await start([here])).toEqual([])
  expect(text('.at-corner')).toContain('Found no file for Skyrim 1.6.1170')
  await press('Disable')
  await saved()
  expect(await rows()).toEqual(['Oak off'])
})

test('the right file is only downloaded if the library does not have it', async () => {
  const about = (version: string) => ({ name: 'Oak', version, category: '', author: '' })
  const right = await library.importZip(1, about('2.0'), null, { modId: 5, fileId: 2 })
  const oak = await library.importZip(2, about('3.0'), null, { modId: 5, fileId: 1 })
  const more = [await add('Snow', 3, '1.0', { modId: 6, fileId: 1 })]
  more.push(await add('Elm', 4, '1.0', { modId: 7, fileId: 1 }))
  const used = [{ variantId: oak.variantId, enabled: true }, ...more]
  await dispatch({ type: 'save', target: { id: 'default', revision: 1 }, rows: used })
  const mods = used.map((row) => row.variantId)
  const own = problem({ key: 'skse_version', fix: 'disable', mods })
  const old = { description: 'For 1.6.1170', category: 'OLD_VERSION', primary: 0 }
  const files = [file(1, { description: 'For 1.7.104' }), file(2, old)]
  const site = nexus({
    details: async (id) => {
      if (id === 6) throw { code: 'OFFLINE', message: 'Nexus Mods did not answer.' }
      return details(id, { files })
    },
  })
  const game = { folder: 'C:\\Skyrim', runtime: '1.6.1170', skse: true, valid: true }
  await mount({
    ...fake(async () => [own]),
    nexus: site.api,
    launcher: async (target, action) =>
      ({ ...(await launcher(target, action))!, game }) as Awaited<ReturnType<typeof launcher>>,
  })
  await visit('problems')
  await pressIn('X', 'Get the right file')
  await saved()
  const now = (await load()).profiles[0].rows
  expect(now.map((row) => row.variantId)).toEqual([right.variantId, mods[1], mods[2]])
  // One page that does not answer does not keep the others from arriving.
  expect(site.done.filter((what) => what.startsWith('download'))).toEqual(['download 7 2'])
  expect(text('.at-corner')).toContain('Nexus Mods did not answer.')
})

test('Reinstall installs the stored files again, and says when nothing was missing', async () => {
  await demo()
  await twoMods()
  await mount()
  await visit('problems')
  await pressIn('Nothing for Skyrim', 'Reinstall')
  await installed()
  expect(text('.at-corner')).toContain('Nothing was missing')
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

test('one mod that cannot be reinstalled does not hold up the others', async () => {
  await twoMods()
  const mods = ['Oak', 'Snow']
  const [oak, snow] = await Promise.all(mods.map(async (name) => modOf(await load(), name).id))
  const own = problem({ title: 'Both are broken', fix: 'reinstall', mods: [oak, snow] })
  const again: string[] = []
  const reinstall: typeof library.reinstall = async (id) => {
    if (id === oak) throw { message: 'The library has lost this archive.' }
    return library.reinstall(id)
  }
  const importZip: typeof library.importZip = async (token, about, ...rest) => {
    again.push(about.name)
    return library.importZip(token, about, ...rest)
  }
  await mount({ ...fake(async () => [own]), library: { ...library, reinstall, importZip } })
  await visit('problems')
  await pressIn('Both are broken', 'Reinstall')
  await installed()
  expect(again).toEqual(['Snow'])
  // “Nothing was missing” about the other one does not take its place.
  expect(text('.at-note')).toContain('Can’t reinstall Oak')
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
  await installed()
  expect(text('.at-corner')).toContain('Nothing was missingOak')

  const pages: number[] = []
  const { api } = nexus({
    details: async (id) => {
      pages.push(id)
      return details(id, { mod: mod(id, { name: 'SkyHUD' }) })
    },
  })
  await mount({ ...fake(async () => [{ ...own, fix: null, mods: [], page: 463 }]), nexus: api })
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

test('the kinds of problems are at the left, with their number and their worst sign', async () => {
  const of = (key: string, more: Partial<Problem> = {}) => problem({ key, title: key, ...more })
  const list = [
    of('OUTDATED_OUTPUT:bodyslide', { level: 'hint' }),
    ...['LAST_RUN:4', 'plugin_old', 'skse_version', 'address_library'].map((key) => of(key)),
    of('NEEDS:nexus:7', { level: 'hint', need: page(7) }),
    of('Old.esp', { level: 'blocked', title: 'Old.esp is missing' }),
    of('NO_CRASH_LOGGER', { level: 'hint', silenced: true }),
  ]
  await mount(fake(async () => list))
  await visit('problems')
  expect(rail()).toEqual([
    'All 7',
    'Crashes Warning 1',
    'Requirements Warning 2',
    'Plugins Stops Skyrim 2',
    'Mods Warning 1',
    'Tools Hint 1',
    'Hidden 1',
  ])
  expect(titles()[0]).toBe('Old.esp is missing')
  expect(titles().slice(-2)).toEqual(['NEEDS:nexus:7', 'OUTDATED_OUTPUT:bodyslide'])
  await pick('Plugins')
  expect(titles()).toEqual(['Old.esp is missing', 'plugin_old'])
  const here = document.querySelectorAll('.at-lograil [aria-current=true]')
  expect([...here].map((el) => el.firstElementChild!.textContent)).toEqual(['Plugins'])
  await pick('Hidden')
  expect(titles()).toEqual(['NO_CRASH_LOGGER'])

  // The last one of a kind takes its line with it, and all others are there again.
  await mount(fake(async () => list, { silence: async () => {} }))
  await visit('problems')
  await pick('Tools')
  await pressIn('OUTDATED_OUTPUT:bodyslide', 'Hide')
  expect(rail()).not.toContain('Tools Hint 1')
  expect(titles()).toHaveLength(6)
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
  const tabs = () => document.querySelectorAll('.at-problems .at-mod[tabindex="0"]')
  expect(tabs()).toHaveLength(1)
  const first = tabs()[0] as HTMLElement
  expect(first).toBe(document.querySelector('.at-problems .at-mod'))
  expect(rail()).toContain('Requirements Warning 2,000')
  await act(async () => first.focus())
  await key(first, 'ArrowDown')
  expect(document.activeElement).toBe(first.nextElementSibling)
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
  await pick('Mods')
  expect(titles()).toContain('Mods without effect')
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
  expect(text('.at-off')).toBe('No problems.')

  // The library does not save a circle, but an older version could.
  const circle = async () => {
    throw { code: 'RULE_CYCLE', message: 'The winners you picked go round in a circle.' }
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
  expect(link('problems').dataset.hint).toBe('Problems')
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
  // One of them can take longer than the pause on a slow computer.
  expect(checks).toBeLessThan(4)
  const before = checks
  gives = true
  await checked()
  expect(checks).toBe(before + 1)
  gives = false
  await visit('problems')
  expect(checks).toBe(before + 2)
  expect(text('.at-off')).toBe('No problems.')
  // Nothing changed since.
  await visit('mods')
  await checked()
  expect(checks).toBe(before + 2)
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

test('Disable all dependants turns off what needs a mod, and what needs that', async () => {
  await demo()
  const [oak, snow] = await twoMods()
  const fir = await add('Fir', 3, '1.0', { modId: 77, fileId: 1 })
  const elm = await add('Elm', 4)
  const data = await load()
  const id = (name: string) => modOf(data, name).modId
  // Snow needs Oak, which needs the page of Fir. Elm works without it.
  await problems.setNeeds(id('Oak'), [page(77, 'Firs')])
  await problems.setNeeds(id('Snow'), [{ ...page(1), nexusMod: null, modId: id('Oak') }])
  await problems.setNeeds(id('Elm'), [{ ...page(77), note: 'Optional' }])
  const target = { id: 'default', revision: 2 }
  await dispatch({ type: 'save', target, rows: [oak, snow, fir, elm] })
  await mount()
  await visit('mods')
  const open = async (name: string) => {
    await rightClick(query(`main .at-mod[data-mod="${id(name)}"]`))
    await wait()
  }
  const item = () =>
    [...document.querySelectorAll<HTMLButtonElement>('[role=menuitem]')].find((el) =>
      el.textContent!.startsWith('Disable all dependants'),
    )!
  await open('Elm')
  expect(item().disabled || item().getAttribute('aria-disabled')).toBeTruthy()
  await key(document.activeElement!, 'Escape')
  await open('Fir')
  expect(item().textContent).toContain('2')
  await act(async () => item().click())
  await saved()
  expect(await rows()).toEqual(['Oak off', 'Snow off', 'Fir', 'Elm'])
  // It is one step for Undo.
  await key(document.body, 'z', { ctrlKey: true })
  await saved()
  expect(await rows()).toEqual(['Oak', 'Snow', 'Fir', 'Elm'])
})
