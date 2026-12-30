import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { beforeEach, expect, test, vi } from 'vitest'
import type { Change, DeploymentApi, DeploymentState } from '../deployment'
import type { Event } from '../history'
import type { LaunchAction, LauncherApi, LaunchState } from '../launcher'
import type { Problem } from '../problems'
import { queued } from '../queue'
import type { Desk } from '../requests'
import type { Progress } from '../types'
import {
  add,
  app,
  bridge,
  button,
  deployment as api,
  desk,
  dispatch,
  field,
  key,
  labelled,
  launcher,
  link,
  load,
  mount,
  press,
  problems,
  profile,
  query,
  saved,
  text,
  twoMods,
  type,
  until,
  visit,
  wait,
} from './app'

const at = (name: string) => join(app.dir, 'test-data', name)
const read = (name = 'pine.txt') => readFileSync(at(name), 'utf8')
const write = (name: string, text: string) => writeFileSync(at(name), text)
const deploy = () => text('.at-deploy')
beforeEach(async () => {
  write('pine.txt', 'BASE')
  write('notes.txt', 'UNRELATED')
  await twoMods()
})

test('one press deploys, another profile takes over, and a purge puts everything back', async () => {
  await mount()
  expect(button('Purge mods')!.disabled).toBe(true)
  await press('Deploy')
  // Without a folder, the first press asks for one and then goes on by itself.
  expect(text('.at-note')).toContain('Can’t deploy')
  expect(read()).toBe('BASE')
  await press('Choose folder')
  expect(read()).toBe('2')
  expect(deploy()).toBe('Deployed')
  expect(document.querySelector('.at-note')).toBeNull()

  await visit('profiles')
  await press('Duplicate')
  await press('Create')
  await visit('conflicts')
  await press('Oak')
  expect(deploy()).toBe('Deploy')
  // What is not saved yet is a part of it.
  await press('Deploy')
  expect(read()).toBe('1')
  await mount()
  expect(deploy()).toBe('Deployed')
  await press('Purge mods')
  expect(read()).toBe('BASE')
  expect(read('notes.txt')).toBe('UNRELATED')
  expect(deploy()).toBe('Deploy')
})

test('the button counts what changed since the last deploy', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  await press('Oak')
  await saved()
  expect(button('Deploy')!.dataset.hint).toBe('Deploy 1 change')
  expect(query('main .at-mod [aria-label=Disabled]').dataset.hint).toBe('Disabled')
  await press('Deploy')
  expect(deploy()).toBe('Deployed')
  await visit('profiles')
  expect(text('.at-card .more')).toContain('Up to date')
})

test('a changed file is a question, and the one of the mod only replaces it when asked', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  write('pine.txt', 'MINE')
  await press('Oak')
  await press('Deploy')
  expect(text('.at-note')).toContain('A mod file was changed')
  expect(text('.at-note')).toContain(
    'pine.txt is different from when you last deployed. Atrium can put the original file back and keep a copy of the change.',
  )
  // Atrium does not see what happens in a test folder, so it cannot make a mod of it.
  expect(button('Keep the changed file')).toBeUndefined()
  expect(document.querySelector('.at-note .blocked')).toBeNull()
  expect(deploy()).toBe('Deploy')
  expect(query('.at-deploy').className).not.toContain('stop')
  await act(async () => query('.at-note .x').click())
  await press('Deploy')
  expect(read()).toBe('MINE')
  await press('Use the original file')
  expect(read()).toBe('2')
  expect(deploy()).toBe('Deployed')
  await press('Purge mods')
  expect(read()).toBe('BASE')
})

test('a deleted file has only one answer', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  rmSync(at('pine.txt'))
  await press('Oak')
  await press('Deploy')
  expect(text('.at-note')).toContain('A mod file is missing')
  expect(text('.at-note')).toContain(
    'pine.txt was deleted from the game folder. Atrium can put it back.',
  )
  expect(document.querySelectorAll('.at-note .at-btn')).toHaveLength(1)
  await press('Put it back')
  expect(read()).toBe('2')
})

test('the question about several files says which ones, and what is missing', async () => {
  await api.choose()
  let there: boolean[] = []
  let operation: Change['operation'] = 'replace'
  const names = ['oak.nif', 'ash.dds', 'elm.esp', 'fir.pex']
  const preview: DeploymentApi['preview'] = async (target) => ({
    ...(await api.preview(target)),
    blockers: there.map((there, i) => ({
      code: 'EXTERNAL_CHANGE',
      path: `Data/${names[i]}`,
      message: 'It changed.',
      expected: 'a',
      actual: there ? 'b' : null,
      action: 'reclaim' as const,
    })),
    changes: names.map((name) => ({
      ...{ path: `Data/${name}`, operation },
      ...{ before: 'b', after: null, source: null },
    })),
  })
  const asks = async (...files: boolean[]) => {
    there = files
    await mount({ deployment: { ...api, preview } })
    await press('Deploy')
    await wait(50)
    const buttons = [...document.querySelectorAll('.at-note .at-btn')].map((b) => b.textContent)
    return [text('.at-note'), buttons] as const
  }
  let [note, buttons] = await asks(true, false)
  expect(note).toContain('2 mod files were changed')
  expect(note).toContain('oak.nif and ash.dds are different from when you last deployed.')
  expect(buttons).toEqual(['Use the original files'])
  ;[note, buttons] = await asks(false, false, false, false)
  expect(note).toContain('4 mod files are missing')
  expect(note).toContain('oak.nif, ash.dds and 2 more were deleted from the game folder.')
  expect(note).toContain('Atrium can put them back.')
  expect(buttons).toEqual(['Put them back', 'Show files'])
  // Nothing is left to put there once their mod is gone.
  operation = 'remove'
  ;[note, buttons] = await asks(true)
  expect(note).toContain('oak.nif is different from when you last deployed.')
  expect(note).toContain('Atrium can remove it and keep a copy.')
  expect(buttons).toEqual(['Remove it'])
})

test('a purge can leave a changed file as it is', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  write('pine.txt', 'MINE')
  await press('Purge mods')
  expect(read()).toBe('MINE')
  expect(text('.at-note')).toContain(
    'pine.txt is different from when you last deployed. Atrium will leave it in the game folder and remove the rest.',
  )
  await press('Purge the rest')
  expect(read()).toBe('MINE')
  expect((await api.status()).deployed).toBeNull()
})

test('what a purge left there of mods that are off goes to the backups with one press', async () => {
  await api.choose()
  await mount({ problems })
  await press('Deploy')
  write('pine.txt', 'MINE')
  await press('Purge mods')
  await press('Purge the rest')
  await press('Oak')
  await press('Snow')
  await press('Deploy')
  expect(read()).toBe('MINE')
  await visit('problems')
  await until(() => !!button('Move to backups'))
  expect(text('main')).toContain('Files of mods that are gone')
  await press('Move to backups')
  await until(() => read() === 'BASE')
  expect(deploy()).toBe('Deployed')
  await until(() => !button('Move to backups'))
  expect(document.querySelector('.at-note')).toBeNull()
})

test('a deploy shows how far it is, and stops only while that still works', async () => {
  let notify!: (progress: Progress) => void
  let go!: () => void
  let fail!: (err: unknown) => void
  let cancels = 0
  await api.choose()
  await mount({
    deployment: {
      ...api,
      apply: (id) =>
        new Promise<void>((resolve, reject) => ([go, fail] = [resolve, reject])).then(() =>
          api.apply(id),
        ),
      progress: async (listener) => {
        notify = listener
        return () => {}
      },
      cancel: async () => {
        cancels++
      },
    },
  })
  const report = (stage: string, done: number, total: number, cancellable: boolean) =>
    act(async () => notify({ stage, done, total, cancellable }))
  await press('Deploy')
  // Nothing moves yet, so it says what takes so long.
  expect(deploy()).toBe('Checking files')
  // The preview did all these checks already, and the number still moves on.
  await report('Checking files', 3, 6, true)
  expect(deploy()).toBe('Deploying 15%')
  await report('Copying files', 1, 2, true)
  expect(deploy()).toBe('Deploying 55%')
  await act(async () => expect(app.guard!(() => {})).toBe(true))
  expect(text('.at-note')).toContain('still working')
  await press('Deploying 55%')
  expect(cancels).toBe(1)
  expect(deploy()).toBe('Cancelling')
  await act(async () => fail({ code: 'CANCELLED', message: 'Cancelled. Nothing was changed.' }))
  await wait()
  expect(deploy()).toBe('Deploy')
  expect(read()).toBe('BASE')

  await press('Deploy')
  await report('Moving files into place', 1, 2, false)
  expect(query<HTMLButtonElement>('.at-deploy').disabled).toBe(true)
  // The number never goes back.
  await report('Checking files', 0, 9, true)
  expect(deploy()).toBe('Deploying 84%')
  await act(async () => go())
  await wait()
  expect(deploy()).toBe('Deployed')
  expect(read()).toBe('2')
})

test('Deploy is ready again when files of the same revision belong elsewhere', async () => {
  let outdated = false
  const known = async (state: Promise<DeploymentState>) => ({ ...(await state), outdated })
  const fake: DeploymentApi = {
    ...api,
    status: () => known(api.status()),
    apply: async (id) => {
      outdated = false
      return api.apply(id)
    },
  }
  await api.choose()
  await mount({ deployment: fake })
  await press('Deploy')
  expect(deploy()).toBe('Deployed')
  outdated = true
  await mount({ deployment: fake })
  expect(deploy()).toBe('Deploy')
  await press('Deploy')
  expect(deploy()).toBe('Deployed')
})

test('an interrupted deploy is undone at the next start, or says what is in the way', async () => {
  const idle: DeploymentState = {
    ...{ folder: '/test', missing: false, deployed: null },
    ...{ managed: 0, game: false, released: [], outdated: false, recovery: null },
  }
  const recovery = { id: 'op', paths: ['a.txt'], purge: false, review: false }
  let now: DeploymentState = { ...idle, recovery }
  let fails = true
  const fake: DeploymentApi = {
    ...api,
    status: async () => now,
    recover: async () => {
      if (!fails) return (now = idle)
      now = { ...idle, recovery: { ...now.recovery!, review: true } }
      throw { code: 'NEEDS_REVIEW', message: 'a.txt is in use.' }
    },
  }
  await mount({ deployment: fake })
  expect(text('.at-note')).toContain('The last deploy is not undone yet')
  expect(text('.at-note')).toContain('a.txt is in use.')
  expect(deploy()).toBe('Can’t deploy')
  fails = false
  await press('Try again')
  expect(text('.at-note')).toContain('The last deploy was interrupted')
  expect(text('.at-note')).toContain('Atrium put the folder back to how it was before.')
  expect(deploy()).toBe('Deploy')

  now = { ...idle, recovery: { ...recovery, purge: true } }
  fails = true
  await mount({ deployment: fake })
  expect(text('.at-note')).toContain('The last purge is not undone yet')
  fails = false
  await press('Try again')
  expect(text('.at-note')).toContain('The last purge was interrupted')
})

test('a missing folder can be put back or given up', async () => {
  const folder = join(app.dir, 'test-data')
  await api.choose()
  await mount()
  await press('Deploy')
  renameSync(folder, folder + '-aside')
  await press('Purge mods')
  expect(text('.at-note')).toContain('The deploy folder is gone')
  renameSync(folder + '-aside', folder)
  await press('Try again')
  expect(deploy()).toBe('Deployed')

  renameSync(folder, folder + '-aside')
  await press('Purge mods')
  await press('Stop using it')
  expect((await api.status()).folder).toBeNull()
  // The folder that went away keeps the deployed copy.
  expect(readFileSync(join(folder + '-aside', 'pine.txt'), 'utf8')).toBe('2')
})

test('Settings sets up the demo, and its folder is only changed after a purge', async () => {
  // Windows has no demo button, because it can find the real game.
  const mac: LauncherApi = async (target, action) => {
    const state = await launcher(target, action)
    return state && { ...state, platform: 'macOS' }
  }
  await mount({ launcher: mac })
  const demo = join(app.dir, 'library.demo', 'Data', 'pine.txt')
  await visit('settings')
  await press('Use demo')
  expect(text('.at-set')).toContain('Demo folder')
  await mount({ launcher: mac })
  await press('Deploy')
  expect(readFileSync(demo, 'utf8')).toBe('2')
  await visit('settings')
  await press('Change the deploy folder')
  expect(text('.at-set [role=alert]')).toContain('Purge them first.')
  await press('Purge')
  expect(existsSync(demo)).toBe(false)
  expect(document.querySelector('.at-set [role=alert]')).toBeNull()
  await press('Change the deploy folder')
  expect((await api.status()).folder).toBe(join(app.dir, 'test-data'))
  await visit('settings', 'App')
  await press('Light')
  expect(document.documentElement.dataset.theme).toBe('light')
})

test('Settings only calls the folder of Skyrim what it is', async () => {
  await api.choose()
  await mount()
  await visit('settings')
  expect(text('.at-set')).toContain('A test folder on the drive of the library')
  await mount({
    deployment: { ...api, status: async () => ({ ...(await api.status()), game: true }) },
  })
  await visit('settings')
  expect(text('.at-set')).toContain('Your Skyrim folder')
  expect(text('.at-set')).not.toContain('test folder')
})

test('saves go in and out of one profile and stay out of the others', async () => {
  mkdirSync(join(app.dir, 'incoming'))
  mkdirSync(join(app.dir, 'export'))
  writeFileSync(join(app.dir, 'incoming', 'slot.ess'), 'save bytes')
  writeFileSync(join(app.dir, 'incoming', 'notes.txt'), 'private')
  await dispatch({ type: 'create', name: 'Other' })
  await mount()
  await visit('profiles')
  // This one is not open.
  await press('Edit Default')
  expect(button('Export Saves')!.disabled).toBe(true)
  await press('Import Saves')
  expect(text('dialog .at-facts li')).toContain('1 file')
  await press('Export Saves')
  const files = readdirSync(join(app.dir, 'export'), { recursive: true, withFileTypes: true })
  expect(files.filter((f) => f.isFile()).map((f) => f.name)).toEqual(['slot.ess'])
  await press('Cancel')
  expect(text('.at-card .more')).toContain('SavesNone')
  await press('Edit Other')
  expect(button('Export Saves')!.disabled).toBe(true)
  await type(field('Name'), 'Second')
  await press('Save')
  expect((await profile('Second')).rows).toEqual([])
})

const plain = { arguments: '', suggested: '', pinned: false }
const ready: LaunchState = {
  ...{ platform: 'Windows', checks: [], blockers: 0, report: null, data: null },
  game: { folder: 'C:\\Skyrim', runtime: '1.6.1170', source: 'steam', skse: true, valid: true },
  tools: [
    { id: 'x', name: 'SSEEdit', path: 'C:\\SSEEdit.exe', status: 'ready', ...plain },
    { id: 'n', name: 'Nemesis', path: 'C:\\Nemesis.exe', status: 'missing', ...plain },
  ],
}

test('Launch checks first, and starts Skyrim only when nothing is in the way', async () => {
  const sent: string[] = []
  let now: LaunchState = {
    ...ready,
    blockers: 2,
    checks: [
      { label: 'Game folder', detail: 'Readable', level: 'ok' },
      { label: 'Lost.esp', detail: 'Needs Gone.esm.', level: 'blocked' },
      { label: 'Other.esp', detail: 'Needs Gone.esm.', level: 'blocked' },
    ],
  }
  const fake: LauncherApi = async (_, action) => {
    sent.push(action.type)
    return now
  }
  await mount({ launcher: fake })
  await press('Launch')
  expect(text('.at-note')).toContain('Can’t launch, 2 problems')
  expect(text('.at-note')).toContain('Lost.esp: Needs Gone.esm.')
  expect(sent).not.toContain('runGame')
  await press('Show in Plugins')
  expect(link('plugins').getAttribute('aria-current')).toBe('page')
  now = ready
  await press('Launch')
  expect(sent.slice(-2)).toEqual(['check', 'runGame'])
  expect(document.querySelector('.at-note')).toBeNull()
})

/** Only a deploy into Skyrim blocks a launch, so this does as if the folder was that. */
function intoSkyrim(more: LaunchState['checks'] = []) {
  const sent: string[] = []
  const real: LauncherApi = async (target, action) => {
    if (action.type !== 'status') sent.push(action.type)
    const now = await launcher(target, action.type === 'runGame' ? { type: 'status' } : action)
    const own = now!.checks.filter((c) => c.label === 'Deployment' && c.level !== 'ok')
    const checks = [...own, ...more].map((c) => ({ ...c, level: 'blocked' as const }))
    if (action.type === 'runGame' && checks.length)
      throw { code: 'LAUNCH_BLOCKED', message: 'Skyrim was not started.' }
    return { ...now!, game: ready.game, checks, blockers: checks.length }
  }
  return { sent, real }
}
const launch = () => query<HTMLButtonElement>('.at-launch')

test('Launch deploys first if the folder does not match the profile', async () => {
  await api.choose()
  const { sent, real } = intoSkyrim()
  await mount({ launcher: real })
  expect(launch().dataset.hint).toContain('Deploy and start Skyrim')
  const starts = async () => {
    await press('Launch')
    await wait(200)
    expect(document.querySelector('.at-note')).toBeNull()
    expect(sent.splice(0)).toEqual(['check', 'runGame'])
    expect(deploy()).toBe('Deployed')
  }
  await starts()
  expect(read()).toBe('2')
  // Nothing is left to deploy.
  expect(launch().dataset.hint).toBe('Start Skyrim with SKSE')
  await starts()
  await press('Purge mods')
  await starts()
  // Another revision of the profile is deployed.
  await visit('conflicts')
  await press('Oak')
  await starts()
  expect(read()).toBe('1')
})

/** Pandora has just closed, and Atrium still looks at what it wrote. `news` tells about it. */
async function pandoraClosed(code = 0) {
  const program = 'Pandora Behaviour Engine+.exe'
  writeFileSync(join(app.dir, program), '')
  writeFileSync(join(app.dir, 'tool'), join(app.dir, program))
  await launcher(null, { type: 'demo' })
  await launcher(null, { type: 'addTool' })
  const { id, revision } = await profile('default')
  const file = 'library.library/profiles/default/output/pandora_output/meshes/a.hkx'
  const run = { game: false, subject: 'Pandora', program, files: [[file, 'new']], code }
  const event = bridge({ run, target: { id, revision } }) as Event
  const open = { ...{ id: event.id, game: false, subject: 'Pandora', hung: false }, awaited: true }
  let left = [{ ...open, processes: [{ ended: 1 as number | null }] }]
  let tell: Parameters<Desk['runs']>[0] = () => {}
  const own: Desk = {
    ...desk,
    ask: async (type, more) => (type === 'openRuns' ? left : desk.ask(type, more)) as never,
    runs: async (cb) => {
      tell = cb
      return () => {}
    },
  }
  const news = async () => {
    await act(async () => tell(event))
    // The rest of its record takes much longer.
    left = left.map((run) => ({ ...run, awaited: false }))
  }
  return { desk: own, news, still: () => (left = [{ ...open, processes: [{ ended: null }] }]) }
}
const made = () => existsSync(at('meshes/a.hkx')) && read('meshes/a.hkx')

test('Deploy and Launch right after a tool wait for what it wrote', async () => {
  await api.choose()
  for (const name of ['Deploy', 'Launch']) {
    const { news, ...props } = await pandoraClosed()
    const { sent, real } = intoSkyrim()
    await mount({ desk: props.desk, launcher: real })
    await press(name)
    await wait(300)
    expect([made(), sent.splice(0)]).toEqual([false, []])
    if (name === 'Deploy') expect(deploy()).toBe('Checking files')
    await news()
    await until(() => deploy() === 'Deployed')
    await wait(200)
    expect(made()).toBe('new')
    expect(sent.at(-1)).toBe(name === 'Launch' ? 'runGame' : undefined)
    // Nobody has to deploy it once more, and Pandora can run again.
    expect(document.querySelector('.at-note')).toBeNull()
    await visit('tools')
    expect(text('.at-toollist')).not.toContain('Running')

    // For the next one, this was never there.
    const { rows, ...target } = await profile('default')
    const own = rows.filter(({ variantId }) => !variantId.startsWith('made-'))
    await dispatch({
      type: 'save',
      target: { id: target.id, revision: target.revision },
      rows: own,
    })
    await mount()
    await press('Deploy')
    await until(() => deploy() === 'Deployed')
    expect(made()).toBe(false)
  }
})

test('a deploy says so if it cannot have what a tool wrote, and waits for none that runs', async () => {
  await api.choose()
  const { news, still, ...props } = await pandoraClosed()
  const ask = (async (type, more) => {
    if (type === 'captureOutput') throw { code: 'FULL', message: 'The drive is full.' }
    return props.desk.ask(type, more)
  }) as Desk['ask']
  await mount({ desk: { ...props.desk, ask } })
  await press('Deploy')
  await wait(100)
  await news()
  await wait(300)
  expect(text('.at-note')).toContain('Can’t deploy')
  expect(text('.at-note')).toContain('Can’t keep the output of Pandora. The drive is full.')
  expect(deploy()).not.toBe('Deployed')
  // The person knows now, and a tool that still runs may do so for hours.
  still()
  await press('Try again')
  await until(() => deploy() === 'Deployed')
  expect(deploy()).toBe('Deployed')
})

test('Launch shows how far the deploy is, and ends with it when that is cancelled', async () => {
  let notify!: (progress: Progress) => void
  let go!: () => void
  let fail!: (err: unknown) => void
  let deploys = 0
  await api.choose()
  const { sent, real } = intoSkyrim()
  await mount({
    launcher: real,
    deployment: {
      ...api,
      apply: async (id) => {
        deploys++
        await new Promise<void>((resolve, reject) => ([go, fail] = [resolve, reject]))
        return api.apply(id)
      },
      progress: async (listener) => {
        notify = listener
        return () => {}
      },
    },
  })
  const report = (cancellable: boolean) =>
    act(async () => notify({ stage: 'Copying files', done: 1, total: 8, cancellable }))
  // A second press before anything shows is the same one.
  await act(async () => {
    launch().click()
    launch().click()
  })
  await wait()
  expect(launch().textContent).toBe('Checking files')
  await report(true)
  expect(launch().textContent).toBe('Deploying 40%')
  expect(launch().disabled).toBe(true)
  await press('Cancel')
  expect(deploy()).toBe('Cancelling')
  await act(async () => fail({ code: 'CANCELLED', message: 'Cancelled.' }))
  await wait()
  expect(launch().textContent).toBe('Launch')
  expect(deploy()).toBe('Deploy')
  expect(sent.splice(0)).toEqual(['check'])
  expect(deploys).toBe(1)
  // Nothing waits for the next deploy any more.
  await press('Deploy')
  await act(async () => go())
  await wait()
  expect(deploy()).toBe('Deployed')
  expect(sent).toEqual([])
})

test('neither Skyrim nor a tool can start while Atrium deploys or purges', async () => {
  let go!: () => void
  await api.choose()
  const { sent, real } = intoSkyrim()
  const tool = {
    ...{ id: 'edit', name: 'Editor', path: '/Editor.exe', pinned: true },
    ...{ status: 'ready' as const, arguments: '', suggested: '' },
  }
  await mount({
    launcher: async (target, action) => {
      const now = await real(target, action.type === 'runTool' ? { type: 'status' } : action)
      if (action.type === 'runTool') sent.push(action.type)
      return now && { ...now, tools: [tool] }
    },
    deployment: {
      ...api,
      apply: async (id) => {
        await new Promise<void>((resolve) => (go = resolve))
        return api.apply(id)
      },
    },
  })
  await visit('tools')
  const all = () => [
    launch(),
    ...document.querySelectorAll<HTMLButtonElement>('.at-pins button'),
    ...['Run Editor', 'Purge'].map((name) => button(name)!),
  ]
  const off = (why: string) => {
    expect(all()).toHaveLength(5)
    for (const one of all()) {
      expect(one.disabled).toBe(true)
      expect(one.dataset.hint).toBe(why)
      act(() => one.click())
    }
  }
  await press('Deploy')
  off('Wait until the deploy is done')
  // The one that works keeps its own words.
  expect(deploy()).toBe('Checking files')
  await act(async () => go())
  await wait()
  expect(all().map((one) => one.disabled)).toEqual([false, false, false, false, false])

  await press('Purge mods')
  off('Wait until the purge is done')
  await act(async () => go())
  await wait()
  expect(read()).toBe('BASE')
  expect(sent).toEqual([])
  await press('Run Editor')
  expect(sent).toEqual(['runTool'])
})

test('a decision holds up the launch, and Skyrim starts after it', async () => {
  const { sent, real } = intoSkyrim()
  await mount({ launcher: real })
  // Without a folder, there is nothing to start from.
  await press('Launch')
  expect(text('.at-note')).toContain('Can’t deploy')
  expect(launch().textContent).toBe('Launch')
  expect(sent.splice(0)).toEqual(['check'])
  await press('Choose folder')
  await wait(100)
  expect(read()).toBe('2')
  expect(sent.splice(0)).toEqual(['runGame'])

  write('pine.txt', 'MINE')
  await press('Oak')
  await press('Launch')
  expect(text('.at-note')).toContain('A mod file was changed')
  expect(sent.splice(0)).toEqual(['check'])
  await press('Use the original file')
  await wait(100)
  expect(sent.splice(0)).toEqual(['runGame'])

  // Whoever closes the notice does not want Skyrim any more.
  write('pine.txt', 'MINE')
  await press('Oak')
  await press('Launch')
  await press('Close')
  await press('Deploy')
  await press('Use the original file')
  await wait(100)
  expect(deploy()).toBe('Deployed')
  expect(sent).toEqual(['check'])
})

test('Launch goes on once a changed file is kept', async () => {
  await launcher(null, { type: 'demo' })
  // Atrium has seen the folder before.
  await desk.ask('lookOutside')
  await api.choose()
  const path = 'Data/Oak.esp'
  const preview: DeploymentApi['preview'] = async (target) => {
    const known = (await load()).variants.some(({ name }) => name === 'Changed files')
    const changed = { path, code: 'CHANGED', message: 'It changed.', expected: 'a', actual: 'b' }
    const blockers = known ? [] : [{ ...changed, action: 'reclaim' as const }]
    return { ...(await api.preview(target)), blockers }
  }
  const { sent, real } = intoSkyrim()
  await mount({ launcher: real, deployment: { ...api, preview } })
  mkdirSync(join(app.dir, 'library.demo/Data'), { recursive: true })
  writeFileSync(join(app.dir, 'library.demo', path), 'cleaned')
  await press('Launch')
  await wait(100)
  expect(text('.at-note')).toContain('Which one do you want in the game?')
  expect(sent.splice(0)).toEqual(['check'])
  await press('Keep the changed file')
  await wait(300)
  expect(sent).toEqual(['runGame'])
  expect((await profile()).rows).toHaveLength(3)
  expect(deploy()).toBe('Deployed')
})

test('without a folder to deploy to, Skyrim starts without mods if the person wants that', async () => {
  const sent: string[] = []
  await mount({
    launcher: async (target, action) => {
      if (action.type === 'runGame') sent.push(action.type)
      const now = await launcher(target, action.type === 'runGame' ? { type: 'status' } : action)
      // The real answer is only a warning here.
      const checks = now!.checks.filter((c) => c.label === 'Deployment')
      return { ...now!, game: ready.game, checks, blockers: 0 }
    },
  })
  await press('Launch')
  expect(sent).toEqual([])
  await press('Launch without mods')
  await wait(100)
  expect(sent).toEqual(['runGame'])
  expect(document.querySelector('.at-note')).toBeNull()
  expect(read()).toBe('BASE')

  // Deploy only offers what it needs itself, and nothing starts after it.
  await press('Can’t deploy')
  expect(button('Launch without mods')).toBeUndefined()
  await press('Choose folder')
  await wait(100)
  expect(read()).toBe('2')
  expect(sent).toEqual(['runGame'])
})

test('Launch does not deploy if something else keeps Skyrim from starting', async () => {
  await api.choose()
  const [oak] = (await profile()).rows
  const detail = 'Oak.esp needs it.'
  const { sent, real } = intoSkyrim([{ label: 'Gone.esm', detail, level: 'blocked' }])
  const lost: Problem = {
    ...{ key: 'Gone.esm', level: 'blocked', title: 'Gone.esm is missing', text: detail },
    ...{ files: [], mods: [oak.variantId], fix: 'disable', silenced: false },
  }
  const solved: unknown[] = []
  const ask = (async (type: 'solved', more?: Record<string, unknown>) => {
    if (String(type) === 'helped') solved.push(more)
    return desk.ask(type, more)
  }) as typeof desk.ask
  const list = async () => [lost]
  await mount({ launcher: real, problems: { ...problems, list }, desk: { ...desk, ask } })
  await visit('problems')
  await press('Launch')
  // What a deploy solves does not count.
  expect(text('.at-note b')).toBe('Can’t launch')
  expect(text('.at-note')).toContain('Gone.esm is missing. Oak.esp needs it.')
  expect(sent).toEqual(['check'])
  expect(read()).toBe('BASE')
  // The notice has the same fix as Problems.
  await act(async () => query('.at-note .primary').click())
  await saved()
  expect((await profile()).rows.map((row) => row.enabled)).toEqual([false, true])
  expect(document.querySelector('.at-note')).toBeNull()
  expect(solved).toEqual([{ id: 'default', keys: ['Gone.esm'] }])
})

test('Deploy has a sign as long as the folder does not match the profile', async () => {
  const sign = () => document.querySelector<HTMLElement>('.at-deploy > i')?.dataset.news
  await api.choose()
  await mount()
  // Nothing was deployed yet, so there is no number.
  expect(sign()).toBe('')
  expect(button('Deploy')!.getAttribute('aria-description')).toBe(
    'The folder does not match this profile yet',
  )
  await press('Deploy')
  expect(sign()).toBeUndefined()
  await press('Oak')
  expect(sign()).toBe('1')
  expect(button('Deploy')!.getAttribute('aria-description')).toBe('Deploy 1 change')
  await press('Oak')
  await press('Deploy')
  expect(sign()).toBeUndefined()

  // An empty profile has nothing to deploy.
  await press('Purge mods')
  await dispatch({ type: 'create', name: 'Empty' })
  await mount()
  expect(button('Deploy')!.disabled).toBe(true)
  expect(sign()).toBeUndefined()
})

test('Launch does not wait for the check of Problems, which follows later', async () => {
  const sent: string[] = []
  let done!: () => void
  let checked!: () => void
  await mount({
    launcher: async (_, action) => {
      sent.push(action.type)
      // The desktop ends the check of Problems for this one.
      if (action.type === 'check') await new Promise<void>((resolve) => (checked = resolve))
      return ready
    },
    problems: {
      ...problems,
      list: () => {
        sent.push('problems')
        return new Promise((resolve) => (done = () => resolve([])))
      },
    },
  })
  const button = () => query<HTMLButtonElement>('.at-launch')
  await visit('problems')
  sent.length = 0
  await press('Launch')
  expect(sent).toEqual(['check'])
  expect(button().textContent).toBe('Checking files')
  expect(button().disabled).toBe(true)
  expect(text('.at-off')).toContain('as soon as Atrium is done')
  // Nobody wants the answer of the one that ended.
  await act(async () => done())
  await act(async () => checked())
  await wait()
  expect(sent.slice(0, 3)).toEqual(['check', 'runGame', 'problems'])
  expect(button().textContent).toBe('Launch')
  await act(async () => done())
  await wait()
  expect(text('.at-off')).toBe('No problems')
})

test('tools run, and the person can name, order and pin them', async () => {
  const sent: LaunchAction[] = []
  /** The dialog of Windows gives back this program. */
  const program = (name: string) => {
    const path = join(app.dir, name + '.exe')
    writeFileSync(path, '')
    writeFileSync(join(app.dir, 'tool'), path)
  }
  let refused = ''
  const real: LauncherApi = async (target, action) => {
    if (action.type !== 'status') sent.push(action)
    if (action.type === refused) throw { code: 'STALE_TOOLS', message: 'The list has changed.' }
    // Nothing starts in a test.
    if (action.type === 'runTool') action = { type: 'status' }
    const state = await launcher(target, action)
    const tools = state!.tools.map((tool) => ({ ...tool, status: 'ready' as const }))
    return { ...state!, tools }
  }
  const names = () =>
    [...document.querySelectorAll('.at-toollist .name:not(.at-mod-head *)')].map(
      (el) => el.textContent,
    )
  await mount({ launcher: real })
  await visit('tools')
  for (const name of ['SSEEdit', 'Nemesis Unlimited Behavior Engine', 'Mine']) {
    program(name)
    await press('Add tool')
    await wait(100)
  }
  expect(names()).toEqual(['Purge mods', 'SSEEdit', 'Nemesis', 'Mine'])
  await press('Add tool')
  await wait(100)
  expect(text('[role=alert]')).toBe('This program is in the list already.')

  await press('Edit Mine')
  expect(button('Use suggested')).toBeUndefined()
  expect(button('Auto-find')!.disabled).toBe(true)
  await type(field('Name'), ' My tool ')
  await type(field('Command line'), '-a\u0007')
  await press('Save')
  await wait(100)
  expect(text('dialog [role=alert]')).toContain('one line')
  await type(field('Command line'), '-a "{data}"')
  await press('Save')
  await wait(100)
  expect(document.querySelector('dialog')).toBeNull()
  // The name was saved the first time.
  expect(sent.filter(({ type }) => type === 'renameTool')).toHaveLength(1)
  await press('Edit SSEEdit')
  expect(field('Command line').value).toContain('-SSE')
  await type(field('Command line'), '')
  await press('Use suggested')
  expect(field('Command line').value).toContain('-SSE')
  await press('Cancel')

  await press('Pin My tool')
  await wait(100)
  expect(names()).toEqual(['Purge mods', 'My tool', 'SSEEdit', 'Nemesis'])
  expect(text('.at-pinned')).toBe('Pinned 2/4')
  await key(labelled('Move Nemesis'), 'ArrowUp', { altKey: true })
  expect(names()).toEqual(['Purge mods', 'My tool', 'Nemesis', 'SSEEdit'])
  await wait(100)
  await press('Run My tool')
  expect(sent.at(-1)!.type).toBe('runTool')
  expect(text('[role=row]:nth-child(3) .last')).toMatch(/\d\d:\d\d/)

  // The library keeps all of it.
  await mount({ launcher: real })
  expect(query('.at-pins [aria-label="Run My tool"]')).toBeDefined()
  await visit('tools')
  expect(names()).toEqual(['Purge mods', 'My tool', 'Nemesis', 'SSEEdit'])
  // An order that did not get through goes back.
  refused = 'orderTools'
  await key(labelled('Move SSEEdit'), 'ArrowUp', { altKey: true })
  await wait(100)
  expect(names()).toEqual(['Purge mods', 'My tool', 'Nemesis', 'SSEEdit'])
  expect(text('[role=alert]')).toBe('The list has changed.')
  await press('Edit My tool')
  await press('Remove')
  await wait(100)
  expect(names()).toEqual(['Purge mods', 'Nemesis', 'SSEEdit'])
  expect(document.querySelector('.at-pins [aria-label="Run My tool"]')).toBeNull()
})

/** A mod with these programs, as people install some tools. */
async function toolMod(name: string, n: number, programs: string[]) {
  const details = { name, version: '1.0', category: '', author: '' }
  const files = programs.map((path) => [path, [n]])
  const { variantId } = (await bridge({ fixture: n, details, files })) as { variantId: string }
  return { variantId, enabled: true }
}
test('a tool from a mod asks once, and is there while its mod is on', async () => {
  const sent: LaunchAction[] = []
  const spy: LauncherApi = (target, action) => {
    if (action.type !== 'status') sent.push(action)
    return launcher(target, action)
  }
  const pandora = await toolMod('Walking', 3, ['Pandora Behaviour Engine+.exe'])
  const shapes = 'CalienteTools/BodySlide/'
  const slide = await toolMod('Shapes', 4, [
    shapes + 'BodySlide x64.exe',
    shapes + 'OutfitStudio x64.exe',
  ])
  await mount({ launcher: spy })
  await wait(200)
  expect(document.querySelector('.at-note')).toBeNull()
  const revision = async () => (await profile()).revision
  const rows = (await profile()).rows
  const give = async (...more: typeof rows) => {
    const target = { id: 'default', revision: await revision() }
    await dispatch({ type: 'save', target, rows: [...rows, ...more] })
    await mount({ launcher: spy })
    await wait(200)
  }
  await give(pandora)
  expect(text('.at-note b')).toBe('Set up Pandora?')
  // Atrium was closed, or something else was more important. That is no answer.
  await mount({ launcher: spy })
  await wait(200)
  expect(text('.at-note b')).toBe('Set up Pandora?')
  expect(text('.at-note p')).toBe(
    'Atrium adds it to Tools and gives it the folders of this profile.',
  )
  await press('Set up')
  await wait(200)
  expect(sent).toEqual([{ type: 'setUpTools', kinds: ['pandora'] }])
  expect(document.querySelector('.at-note')).toBeNull()
  await visit('tools')
  expect(text('.at-toollist')).toContain('Deploy first')
  expect(button('Run Pandora Behaviour Engine+')).toBeUndefined()
  expect(button('Find Pandora Behaviour Engine+')).toBeUndefined()
  await press('Pin Pandora Behaviour Engine+')
  await wait(100)

  // Several at once are one question, and it stays answered.
  await give(pandora, slide)
  expect(text('.at-note b')).toBe('Set up 2 tools?')
  expect(text('.at-note p')).toContain('adds BodySlide and Outfit Studio to Tools')
  await act(async () => query('.at-note .x').click())
  await wait(100)
  expect(document.querySelector('.at-note')).toBeNull()
  await mount({ launcher: spy })
  await wait(200)
  expect(document.querySelector('.at-note')).toBeNull()
  await visit('tools')
  await press('Add tool')
  const items = () => [...document.querySelectorAll('[role=menuitem]')].map((el) => el.textContent)
  expect(items()).toEqual(['BodySlide', 'Outfit Studio', 'Other program'])
  await press('Outfit Studio')
  await wait(100)
  expect(text('.at-toollist')).toContain('Outfit Studio')
  await press('Add tool')
  expect(items()).toEqual(['BodySlide', 'Other program'])

  // Without the mod, its tool is gone from the list and the sidebar, and comes back with its pin.
  const pin = () => document.querySelector('.at-pins [aria-label*=Pandora]')
  expect(pin()).not.toBeNull()
  await give(slide)
  await visit('tools')
  expect(pin()).toBeNull()
  expect(text('.at-toollist')).not.toContain('Pandora')
  expect(text('.at-toollist')).toContain('Outfit Studio')
  await give(pandora, slide)
  expect(pin()).not.toBeNull()
  expect(document.querySelector('.at-note')).toBeNull()
})

test('a program that is gone can be found again', async () => {
  const place = (name: string) => {
    const path = join(app.dir, name)
    writeFileSync(path, '')
    writeFileSync(join(app.dir, 'tool'), path)
    return path
  }
  const first = place('Mine.exe')
  await mount()
  await visit('tools')
  await press('Add tool')
  await wait(100)
  rmSync(first)
  await mount()
  await visit('tools')
  await wait(100)
  expect(text('.at-toollist .cross')).toBe('Not found')
  place('Moved.exe')
  await press('Find Mine')
  await wait(100)
  expect(document.querySelector('.at-toollist .cross')?.textContent).not.toBe('Not found')
  expect(button('Find Mine')).toBeUndefined()
})

test('a version that another mod replaces in the library keeps the deploy honest', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  await add('Oak', 3, '2.0')
  await mount()
  await visit('library')
  await press('Version in Default: 1.0')
  await press('2.0')
  await saved()
  expect(button('Deploy')!.dataset.hint).toBe('Deploy 1 change')
})

/** A second profile with only Oak, and a deploy of the first. The next ones wait for `go`. */
async function twoProfiles() {
  await api.choose()
  const [oak] = (await profile()).rows
  const { selectedId } = await dispatch({ type: 'create', name: 'Survival' })
  const target = { id: selectedId!, revision: 1 }
  await dispatch({ type: 'save', target, rows: [oak] })
  await dispatch({ type: 'select', id: 'default' })
  const own = { slow: false, cancels: 0 } as {
    slow: boolean
    cancels: number
    go: () => void
    fail: (err: unknown) => void
    report: (stage: string, done: number, total: number, cancellable?: boolean) => Promise<void>
  }
  let notify: (progress: Progress) => void
  own.report = (stage, done, total, cancellable = true) =>
    act(async () => notify({ stage, done, total, cancellable }))
  const { sent, real } = intoSkyrim()
  const props = {
    launcher: real,
    deployment: {
      ...api,
      apply: async (id: string) => {
        if (own.slow)
          await new Promise<void>((resolve, reject) => ([own.go, own.fail] = [resolve, reject]))
        return api.apply(id)
      },
      progress: async (listener: (progress: Progress) => void) => {
        notify = listener
        return () => {}
      },
      cancel: async () => void own.cancels++,
    },
  }
  await mount(props)
  await press('Deploy')
  expect(read()).toBe('2')
  await visit('profiles')
  return Object.assign(own, { sent, props })
}
const screen = () => document.querySelector('.at-turn')
const main = () => query('.at-app > main:last-of-type')

test('a switch opens the other profile and deploys it', async () => {
  const own = await twoProfiles()
  await press('Switch to Survival')
  await wait(50)
  expect(read()).toBe('1')
  expect(deploy()).toBe('Deployed')
  expect(text('.at-who')).toContain('Survival')
  // On a slow computer it shows for a moment.
  await until(() => !screen())
  expect(screen()).toBeNull()
  // What is in the folder already is not deployed again.
  const { deployed } = await api.status()
  own.slow = true
  await press('Switch to Default')
  await act(async () => own.fail({ code: 'CANCELLED', message: 'Cancelled.' }))
  await wait()
  own.go = () => {
    throw Error('Nothing to deploy')
  }
  await press('Switch to Survival')
  await wait(50)
  expect(deploy()).toBe('Deployed')
  expect((await api.status()).deployed).toEqual(deployed)
})

test('a longer switch covers the page and says how far it is', async () => {
  const own = await twoProfiles()
  own.slow = true
  const tools = query('nav a[href="#tools"]')
  await act(async () => button('Switch to Survival')!.focus())
  const began = performance.now()
  await press('Switch to Survival')
  // A quick switch has no screen. A slow computer may take longer than that until here.
  const early = screen()
  if (performance.now() - began < 200) expect(early).toBeNull()
  // The sidebar has the new name at once, and nothing starts any more.
  expect(text('.at-who')).toContain('Survival')
  expect(launch().disabled).toBe(true)
  expect(launch().dataset.hint).toBe('Wait until the deploy is done')
  expect(button('Switch to Default')!.disabled).toBe(true)
  await wait(300)
  expect(text('.at-turn')).toBe('SSurvivalReading the profile')
  expect(main().hidden).toBe(true)
  await own.report('Checking files', 2, 4)
  expect(text('.at-turn p')).toBe('Checking files')
  await own.report('Moving files into place', 3320, 7905)
  expect(text('.at-turn p')).toBe('Deploying, 3,320 of 7,905 files')
  const bar = query('.at-turn [role=progressbar]')
  expect(deploy()).toBe(`Deploying ${bar.ariaValueNow}%`)
  // No page opens meanwhile.
  await act(async () => tools.click())
  expect(link('profiles').ariaCurrent).toBe('page')
  expect(tools.ariaDisabled).toBe('true')
  await act(async () => own.go())
  await wait()
  // It does not only flash. It came 300 ms after the press, and stays for 500 ms.
  const late = screen()
  if (performance.now() - began < 750) expect(late).not.toBeNull()
  await until(() => !screen())
  expect(screen()).toBeNull()
  expect(main().hidden).toBe(false)
  expect(read()).toBe('1')
  expect(deploy()).toBe('Deployed')
  expect(document.activeElement).toBe(button('Edit Survival'))
  expect(own.sent).not.toContain('game')
})

test('a cancelled switch leaves the new profile open and the folder as it was', async () => {
  const own = await twoProfiles()
  own.slow = true
  await press('Switch to Survival')
  await wait(300)
  await own.report('Copying files', 1, 2)
  expect(text('.at-turn p')).toBe('Preparing, 1 of 2 files')
  await press('Deploying 55%')
  expect(own.cancels).toBe(1)
  expect(text('.at-turn p')).toBe('Cancelling')
  await act(async () => own.fail({ code: 'CANCELLED', message: 'Cancelled.' }))
  // The bar does not say that all of it is done.
  const bar = document.querySelector('.at-turn [role=progressbar]')
  if (bar) expect(bar.ariaValueNow).toBe('55')
  await until(() => !screen())
  expect(screen()).toBeNull()
  expect(text('.at-who')).toContain('Survival')
  expect((await load()).profiles.find((p) => p.name === 'Survival')!.id).toBe(
    (await load()).selectedId,
  )
  expect(read()).toBe('2')
  expect(deploy()).toBe('Deploy')
  expect(text('main .at-card .more')).toContain('Default is deployed')
  own.slow = false
  await press('Deploy')
  expect(read()).toBe('1')
})

test('without a folder to deploy to, a switch only opens the profile', async () => {
  const { props } = await twoProfiles()
  const status = async () => ({ ...(await api.status()), folder: null, deployed: null })
  await mount({ ...props, deployment: { ...props.deployment, status } })
  await visit('profiles')
  await press('Switch to Survival')
  await wait(50)
  expect(text('.at-who')).toContain('Survival')
  expect(document.querySelector('.at-note')).toBeNull()
  expect(read()).toBe('2')
})

test('a switch works when nothing can be deployed, and a notice says why', async () => {
  const { props } = await twoProfiles()
  write('pine.txt', 'MINE')
  await press('Switch to Survival')
  await wait(50)
  expect(text('.at-who')).toContain('Survival')
  expect(text('.at-note')).toContain('A mod file was changed')
  expect(read()).toBe('MINE')
  // The question of one profile does not stay for the next, which is still deployed.
  await press('Switch to Default')
  await wait(50)
  expect(document.querySelector('.at-note')).toBeNull()
  expect(deploy()).toBe('Deployed')
  await press('Switch to Survival')
  await wait(50)
  await press('Use the original file')
  expect(read()).toBe('1')
  await press('Switch to Default')
  await wait(50)
  expect(read()).toBe('2')

  const message = 'Skyrim is running. Close it first.'
  const preview = () => Promise.reject({ code: 'RUNNING', message })
  await mount({ ...props, deployment: { ...props.deployment, preview } })
  await visit('profiles')
  await press('Switch to Survival')
  await wait(50)
  expect(text('.at-who')).toContain('Survival')
  expect(text('.at-note')).toContain('Can’t deploy' + message)
  expect(read()).toBe('2')

  // A profile that does not open leaves everything as it is.
  const failing = { code: 'BUSY', message: 'The library is busy.' }
  await mount({
    ...props,
    dispatch: async (action) => {
      if (action.type === 'select') throw failing
      return dispatch(action)
    },
  })
  await visit('profiles')
  await press('Switch to Default')
  expect(text('.at-who')).toContain('Survival')
  expect(text('main .at-card')).toContain(failing.message)
  expect(read()).toBe('2')
  expect(deploy()).toBe('Deploy')
})

/** Deletes these mods in Library, all at once. */
async function erase(...names: string[]) {
  await visit('library')
  const rows = [...document.querySelectorAll<HTMLElement>('main .at-mod[data-id]')]
  const own = rows.filter((row) => names.some((name) => row.textContent!.startsWith(name)))
  for (const [i, row] of own.entries())
    await act(async () => {
      row.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: i > 0 }))
    })
  await key(own.at(-1)!, 'Delete')
  await press('Delete')
  await wait(200)
}

test('deleted mods leave the game at once, and several of them in one deploy', async () => {
  let applied = 0
  const apply: DeploymentApi['apply'] = (id) => (applied++, api.apply(id))
  await api.choose()
  await mount({ deployment: { ...api, apply } })
  // Nothing is deployed yet.
  await add('Fir', 3)
  await mount({ deployment: { ...api, apply } })
  await erase('Fir')
  expect(applied).toBe(0)
  await press('Deploy')
  expect([read(), applied]).toEqual(['2', 1])
  await erase('Snow')
  expect([read(), applied]).toEqual(['1', 2])
  expect(deploy()).toBe('Deployed')
  expect(document.querySelector('.at-note')).toBeNull()

  // One that was never deployed changes nothing.
  await add('Elm', 4)
  await mount({ deployment: { ...api, apply } })
  await erase('Elm')
  expect(applied).toBe(2)
  expect(deploy()).toBe('Deployed')

  const rows = [...(await profile()).rows, await add('Ash', 5), await add('Yew', 6)]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  await mount({ deployment: { ...api, apply } })
  await press('Deploy')
  expect([read(), applied]).toEqual(['6', 3])
  await erase('Ash', 'Oak', 'Yew')
  expect([read(), applied]).toEqual(['BASE', 4])
  expect((await load()).variants).toEqual([])
})

test('a deletion does not deploy other changes, but a mod that was turned off before goes', async () => {
  await api.choose()
  await mount()
  await press('Deploy')
  await press('Snow')
  await saved()
  expect(read()).toBe('2')
  await erase('Snow')
  expect(read()).toBe('1')
  expect(deploy()).toBe('Deployed')

  const rows = [...(await profile()).rows, await add('Ash', 5)]
  const { id, revision } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows })
  await mount()
  await erase('Oak')
  expect(read()).toBe('1')
  expect(text('.at-note')).toContain('Oak is still in the game')
  expect(text('.at-note')).toContain('Deploy takes it out, together with your other changes.')
  expect(deploy()).toBe('Deploy')
  await act(async () => query('.at-note .primary').click())
  await wait(100)
  expect(read()).toBe('5')
  expect(document.querySelector('.at-note')).toBeNull()
})

test('while Skyrim runs, a deleted mod stays until the next deploy', async () => {
  let running = false
  const apply: DeploymentApi['apply'] = async (id) => {
    if (running) throw { code: 'GAME_RUNNING', message: 'Skyrim is running. Close it.' }
    return api.apply(id)
  }
  await api.choose()
  await mount({ deployment: { ...api, apply } })
  await press('Deploy')
  running = true
  await erase('Snow')
  expect(read()).toBe('2')
  expect(text('.at-note')).toContain('Snow is still in the game')
  expect(text('.at-note')).toContain('Skyrim is running. The next Deploy or Launch takes it out.')
  expect(document.querySelector('.at-note .at-btn')).toBeNull()
  running = false
  expect(deploy()).toBe('Deploy')
  await press('Deploy')
  expect(read()).toBe('1')
})

test('a deleted mod whose file was changed is a question, and Remove takes it out', async () => {
  const { variantId } = (await profile()).rows[1]
  await dispatch({
    type: 'save',
    target: { id: 'default', revision: 2 },
    rows: [{ variantId, enabled: true }],
  })
  rmSync(at('pine.txt'))
  await api.choose()
  await mount()
  await press('Deploy')
  write('pine.txt', 'MINE')
  await erase('Snow')
  expect(read()).toBe('MINE')
  expect(text('.at-note')).toContain('Atrium can remove it and keep a copy.')
  await press('Remove it')
  expect(existsSync(at('pine.txt'))).toBe(false)
  expect(deploy()).toBe('Deployed')
})

test('a mod that is off is named once when something else starts Skyrim', async () => {
  let playing = false
  let asked = 0
  const real = async (state: Promise<DeploymentState>) => ({ ...(await state), game: true })
  await api.choose()
  const mods = {
    deployment: {
      ...api,
      status: () => real(api.status()),
      apply: (id: string) => real(api.apply(id)),
    },
    desk: { ...desk, playing: async () => (asked++, playing) },
  }
  await mount(mods)
  await press('Deploy')
  // Nobody looks while every mod in the game is on.
  expect(asked).toBe(0)
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
  const later = async () => {
    await act(async () => void vi.advanceTimersByTime(5000))
    await wait()
  }
  try {
    // It has them already, so there is nothing to do about it now.
    playing = true
    await press('Snow')
    await later()
    expect(document.querySelector('.at-note')).toBeNull()
    playing = false
    await later()
    playing = true
    await later()
    expect(text('.at-note')).toContain('Skyrim started with 1 mod that is off or deleted')
    expect(text('.at-note')).toContain('Close it and press Launch. Atrium then takes it out first.')
    await press('Close')
    await later()
    expect(document.querySelector('.at-note')).toBeNull()
    await press('Deploy')
    const before = asked
    await later()
    expect(asked).toBe(before)
  } finally {
    vi.useRealTimers()
  }
})
