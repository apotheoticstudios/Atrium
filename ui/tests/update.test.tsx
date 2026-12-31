import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { act } from 'react'
import { expect, test } from 'vitest'
import type { DeploymentApi } from '../deployment'
import type { LauncherApi } from '../launcher'
import type { PreviewApi } from '../preview'
import type { Desk, Updated } from '../requests'
import type { Progress } from '../types'
import {
  app,
  bridge,
  button,
  deployment,
  desk,
  dispatch,
  launcher,
  load,
  mount,
  press,
  profile,
  query,
  text,
  until,
  visit,
  wait,
} from './app'
import { previewOf } from './bridge'

app.own = true

const SETS = 'CalienteTools/BodySlide/SliderSets'
const CLOTHES = '~Atrium clothing_DISTR.ini'
const LOOKS = 'SKSE/Plugins/AtriumLooks.txt'
const data = (file: string) => join(app.dir, 'test-data', file)
const read = (file: string) => readFileSync(data(file), 'utf8')
const bytes = (text: string) => [...Buffer.from(text)]
const note = () => text('.at-note')
const label = () => text('.at-deploy')

/** A plugin with only its first record, which says that it needs nothing. */
const PLUGIN = [
  ...Buffer.from('TES4'),
  ...[18, 0, 0, 0, 44].flatMap((n) => [n, 0, 0, 0]),
  ...[...Buffer.from('HEDR'), 12, 0, ...Array<number>(12).fill(0)],
]
let fixture = 0
function mod(name: string, files: Record<string, number[]>) {
  const details = { name, version: '1', category: '', author: '' }
  const list = Object.entries(files)
  const { variantId } = bridge({ fixture: ++fixture, details, files: list }) as {
    variantId: string
  }
  return { variantId, enabled: true }
}
/** A mod with clothes that BodySlide can build. */
const clothes = (name: string) =>
  mod(name, {
    [`meshes/${name}/robe_1.nif`]: bytes('of the mod'),
    [`${SETS}/${name}.osp`]: bytes(`meshes/${name}/robe_1.nif`),
    [name + '.esp']: PLUGIN,
  })
async function put(change: (rows: { variantId: string; enabled: boolean }[]) => typeof rows) {
  const { id, revision, rows } = await profile()
  await dispatch({ type: 'save', target: { id, revision }, rows: change(rows) })
}
/** What is asked of the library, and how often it deploys. */
function watch() {
  const asked: string[] = []
  let deploys = 0
  const ask = (async (type: string, more: Record<string, unknown>) => {
    if (type === 'update') asked.push(more.outfits as string)
    return desk.ask(type as never, more)
  }) as Desk['ask']
  const api: DeploymentApi = {
    ...deployment,
    apply: async (id) => {
      deploys++
      return deployment.apply(id)
    },
  }
  return { asked, deploys: () => deploys, props: { desk: { ...desk, ask }, deployment: api } }
}
/** Skyrim, which starts whenever nothing is in the way. */
function skyrim() {
  let starts = 0
  const api: LauncherApi = async (target, action) => {
    if (action.type === 'runGame') starts++
    const now = await launcher(target, action.type === 'runGame' ? { type: 'status' } : action)
    const checks = now!.checks.filter((c) => c.label === 'Deployment' && c.level !== 'ok')
    return { ...now!, checks: checks.map((c) => ({ ...c, level: 'blocked' })), blockers: 0 }
  }
  return { api, starts: () => starts }
}
/** A profile that uses all three tools with the lists of a mod, not deployed yet. */
async function setup() {
  await dispatch({ type: 'load' })
  const rule = { name: 'Guards', presets: ['Slim'], skins: ['*'], paints: [] }
  const who = { name: 'Guards', who: { groups: ['Guards'] }, mods: ['*'], kinds: [] }
  const lists = {
    outfits: { bodies: ['3BA'], presets: ['3BA=Mine'] },
    clothing: { rules: [who], clothes: {} },
    looks: { rules: [rule] },
  }
  const files = Object.entries(lists).map(([kind, list]) => [
    `Atrium lists/${kind}.json`,
    bytes(JSON.stringify(list)),
  ])
  const rows = [
    mod('Needs', {
      'CalienteTools/BodySlide/BodySlide x64.exe': bytes('made up'),
      'SKSE/Plugins/po3_SpellPerkItemDistributor.dll': bytes('made up'),
      'SKSE/Plugins/skee64.dll': bytes('made up'),
    }),
    clothes('Silk'),
    mod('Setup', Object.fromEntries(files)),
  ]
  await put(() => rows)
  bridge({ deployment: { type: 'choose' } })
}
/** Presses the button and waits until all of it is over. */
async function over(name: string) {
  await press(name)
  await until(() => !document.querySelector('.at-deploy.busy') && !button('Cancel'))
  await wait(100)
}

test('Deploy renews outfits, clothes and looks with one more deploy', async () => {
  await setup()
  const { asked, deploys, props } = watch()
  await mount(props)
  await over('Deploy')
  expect(note()).toContain('Updated the outfits, clothes and looks')
  expect(label()).toBe('Deployed')
  expect(deploys()).toBe(2)
  // One for each of them, and the last one finds nothing.
  expect(asked.splice(0)).toEqual(Array(4).fill('without'))
  expect([read(CLOTHES), read(LOOKS)].map((text) => /silk/i.test(text))).toEqual([true, true])
  expect(read('meshes/Silk/robe_1.nif')).toBe('Mine: Silk')

  // Whoever adds clothes wants to know who wears them.
  const wool = clothes('Wool')
  await put((rows) => [...rows, wool])
  await mount(props)
  await over('Deploy')
  expect(note()).toContain('Updated the outfits, clothes and looks')
  expect(note()).toContain('1 person now wears something from Wool.')
  asked.splice(0)

  // Without anything new, one deploy is enough and nothing is said.
  await put((rows) => [...rows, mod('Music', { 'music/song.xwm': bytes('made up') })])
  await mount(props)
  await over('Deploy')
  expect(asked.splice(0)).toEqual(['without'])
  expect(deploys()).toBe(5)
  expect(note()).not.toContain('Updated')

  // Nor should they find out in the game that all of it is gone.
  await put((rows) => rows.map((row, i) => ({ ...row, enabled: i !== 1 && row.enabled })))
  await mount(props)
  await over('Deploy')
  expect(note()).toContain('They fit the mods of this profile again.')
  await put((rows) => rows.filter(({ variantId }) => variantId !== wool.variantId))
  await mount(props)
  await over('Deploy')
  expect(note()).toContain('Nobody gets new clothes any more.')
  // It is long, and a busy computer needs more than the usual time for it.
}, 120_000)

test('an update that was cancelled waits in Problems, and says how far it is', async () => {
  await setup()
  const { props } = watch()
  const told: ((progress: Progress) => void)[] = []
  let end = (_: unknown) => {}
  const ask = (async (type: string, more: never) =>
    type === 'update'
      ? new Promise((_, fail) => (end = fail))
      : desk.ask(type as never, more)) as Desk['ask']
  const progress: Desk['progress'] = async (listen) => {
    told.push(listen)
    return () => {}
  }
  const cancel = async () => end({ code: 'CANCELLED', message: '' })
  await mount({ ...props, desk: { ...desk, ask, progress, cancel } })
  await press('Deploy')
  await until(() => label() === 'Updating')
  const says = async (stage: string, done: number, total: number) => {
    await act(async () => told.forEach((tell) => tell({ stage, done, total, cancellable: true })))
    return label()
  }
  expect(await says('Building outfits', 0, 0)).toBe('Building outfits')
  expect(await says('Building outfits', 9, 412)).toBe('Building 2%')
  expect(await says('Building outfits', 412, 412)).toBe('Building outfits')
  expect(await says('Checking files', 1, 2)).toBe('Updating')
  await over('Updating')
  expect(note()).not.toContain('Can’t')
  expect(read('meshes/Silk/robe_1.nif')).toBe('of the mod')

  await mount(props)
  await visit('problems')
  await until(() => text('main').includes('out of date'))
  expect(text('main')).toContain('The outfits, clothes and looks are out of date')
  await over('Update')
  expect(read('meshes/Silk/robe_1.nif')).toBe('Mine: Silk')
  await until(() => !text('main').includes('out of date'))
  expect(text('main')).not.toContain('out of date')
})

test('a check of the mods that an update overtakes starts again', async () => {
  await setup()
  const { props } = watch()
  const preview = previewOf(app.dir)
  let go = () => {}
  const updated = new Promise<void>((done) => (go = done))
  const ask = (async (type: string, more: Record<string, unknown>) => {
    const done = await props.desk.ask(type as never, more)
    if (type === 'update') {
      // The library has the new clothes already, and the page only hears of them later.
      go()
      // Not `wait`: a test is waiting already, and React cannot do two at once.
      await new Promise((later) => setTimeout(later, 300))
    }
    return done
  }) as Desk['ask']
  const inspect: PreviewApi['inspect'] = async (request) => {
    await updated
    return preview.inspect(request)
  }
  await mount({
    desk: { ...desk, ask },
    deployment: props.deployment,
    preview: { ...preview, inspect },
  })
  await over('Deploy')
  expect(note()).toContain('Updated the outfits, clothes and looks')
})

test('Launch builds what is new first and asks nothing', async () => {
  await setup()
  const { api, starts } = skyrim()
  const { props } = watch()
  await mount({ ...props, launcher: api })
  await over('Launch')
  await until(starts)
  expect(starts()).toBe(1)
  expect(read(CLOTHES)).toContain('Silk')
  expect(read('meshes/Silk/robe_1.nif')).toBe('Mine: Silk')
  await over('Launch')
  await until(() => starts() > 1)
  expect(starts()).toBe(2)

  // Whom the person leaves alone is no change of a mod, but Skyrim starts with it.
  const never = 'you chose it'
  expect(read(LOOKS)).not.toContain(never)
  await desk.ask('neverChange', { profileId: 'default', ids: ['0xFirst~Guards.esp'], on: true })
  await over('Launch')
  await until(() => starts() > 2)
  expect(starts()).toBe(3)
  expect(read(LOOKS)).toContain(never)
  await desk.ask('neverChange', { profileId: 'default', ids: ['0xFirst~Guards.esp'], on: false })

  await put((rows) => [...rows, clothes('Wool')])
  await mount({ ...props, launcher: api })
  await over('Launch')
  await until(() => starts() > 3)
  expect(starts()).toBe(4)
  expect(read('meshes/Wool/robe_1.nif')).toBe('Mine: Wool')
  expect(read(CLOTHES)).toContain('Wool')

  // Without the mod with the outfits nothing is new, but they are not in the game.
  const { variants } = await load()
  const outfits = variants.filter(({ archive }) => archive?.filename === 'Files that Outfits wrote')
  const output = (await profile()).rows.find((row) =>
    outfits.some(({ id }) => id === row.variantId),
  )!
  await put((rows) =>
    rows.map((row) => (row.variantId === output.variantId ? { ...row, enabled: false } : row)),
  )
  await mount({ ...props, launcher: api })
  await over('Launch')
  await until(() => starts() > 4)
  expect(starts()).toBe(5)
  expect(read('meshes/Wool/robe_1.nif')).toBe('Mine: Wool')
  // It is long, and a busy computer needs more than the usual time for it.
}, 120_000)

test('what only BodySlide can build is told once, and Update asks about it', async () => {
  await setup()
  await put((rows) => [...rows, clothes('Odd')])
  const { api, starts } = skyrim()
  const { asked, props } = watch()
  let yes = false
  // What the desktop does with the answer to its question.
  const ask = (async (type: string, more: { outfits?: string }) => {
    const answer = () => props.desk.ask(type as never, more as never)
    if (type !== 'update' || more.outfits !== 'bodySlide' || yes) return answer()
    asked.push('said no')
    return null
  }) as Desk['ask']
  const show = () => mount({ ...props, desk: { ...props.desk, ask }, launcher: api })
  const robes = () => ['Silk', 'Odd'].map((name) => read(`meshes/${name}/robe_1.nif`))
  await show()
  await over('Launch')
  await until(starts)
  expect(starts()).toBe(1)
  expect(asked.splice(0)).toEqual(Array(4).fill('without'))
  await until(() => note().includes('not built'))
  expect(note()).toContain('1 outfit not builtOnly BodySlide can build it.')
  expect(robes()).toEqual(['Mine: Silk', 'of the mod'])

  const wool = clothes('Wool')
  await put((rows) => [...rows, wool])
  await show()
  await over('Deploy')
  expect(note()).toContain('Updated the outfits, clothes and looks')

  // Whoever presses Update wants all of them.
  const again = async () => {
    await put((rows) =>
      rows.map((row) => (row.variantId === wool.variantId ? { ...row, enabled: yes } : row)),
    )
    const { id, revision } = await profile()
    await deployment.apply((await deployment.preview({ id, revision })).id)
    await show()
    asked.length = 0
    await visit('problems')
    await until(() => text('main').includes('out of date'))
    await over('Update')
  }
  await again()
  expect(asked.slice(0, 4)).toEqual(['yes', 'said no', 'without', 'without'])
  expect(note()).toContain('1 outfit not built')
  yes = true
  await again()
  expect(asked.slice(0, 2)).toEqual(['yes', 'bodySlide'])
  expect(robes()).toEqual(['Mine: Silk', 'Mine: Odd'])
  expect(note()).not.toContain('not built')
}, 120_000)

test('what fails keeps its last result, and Skyrim still starts', async () => {
  await setup()
  const { api, starts } = skyrim()
  const { asked, deploys, props } = watch()
  await mount({ ...props, launcher: api })
  await over('Deploy')
  const before = [read(CLOTHES), read(LOOKS)]
  await put((rows) => [...rows, clothes('Wool'), mod('Odd', { refuse: [] })])
  asked.length = 0
  await mount({ ...props, launcher: api })
  await over('Launch')
  await until(starts)
  expect(starts()).toBe(1)
  await until(() => document.querySelector('.at-note'))
  expect(note()).toContain('Can’t update the clothes')
  expect(note()).toContain('There is a file refuse. The last clothes stay as they are.')
  expect([read(CLOTHES), read(LOOKS)]).toEqual(before)
  expect(asked).toEqual(['without', 'without'])
  expect(read('meshes/Wool/robe_1.nif')).toBe('Mine: Wool')
  expect(deploys()).toBe(4)
})

test('clothes that need a mod that is gone do not keep Skyrim from starting', async () => {
  await setup()
  await launcher(null, { type: 'demo' })
  await mount()
  await put((rows) => [...rows, clothes('Wool')])
  await mount()
  await over('Deploy')
  expect(read('Atrium clothing.esp')).toContain('Silk.esp')
  await put((rows) => rows.map((row, i) => ({ ...row, enabled: i !== 1 })))
  const { id, revision } = await profile()
  const { checks } = (await launcher({ id, revision }, { type: 'check' }))!
  expect(checks.filter(({ level, label }) => level === 'blocked' && label === 'Silk.esp')).toEqual(
    [],
  )
  await mount()
  await over('Deploy')
  expect(read('Atrium clothing.esp')).not.toContain('Silk.esp')
  expect(read('Atrium clothing.esp')).toContain('Wool.esp')
})

test('an update can be cancelled, and a change meanwhile is not lost', async () => {
  await setup()
  let answer = (_: () => Updated | null) => {}
  let cancelled = 0
  const asked: { target: { revision: number } }[] = []
  const ask = (async (type: string, more: never) => {
    if (type !== 'update') return desk.ask(type as never, more)
    asked.push(more)
    return new Promise((done, fail) => {
      answer = (what) => {
        try {
          done(what() as never)
        } catch (err) {
          fail(err)
        }
      }
    })
  }) as Desk['ask']
  const cancel = async () => void cancelled++
  await mount({ desk: { ...desk, ask, cancel } })
  await press('Deploy')
  await until(() => label() === 'Updating')
  expect(label()).toBe('Updating')
  // Somebody turns a mod off, so the answer is about an old profile.
  await visit('mods')
  await press('Silk')
  await wait(400)
  await act(async () =>
    answer(() => {
      throw { code: 'STALE_PROFILE', message: 'The profile changed.' }
    }),
  )
  await until(() => asked.length > 1)
  expect(asked[1].target.revision).toBe(asked[0].target.revision + 1)
  await press('Updating')
  expect(cancelled).toBe(1)
  expect(label()).toBe('Cancelling')
  // It was just done with one of them, and does not go on.
  await act(async () =>
    answer(() => ({ made: 'clothes', left: 0, news: null, lost: 0, failed: null })),
  )
  await until(() => label() !== 'Cancelling')
  expect(asked).toHaveLength(2)
  expect(note()).not.toContain('Can’t')
  expect((await profile()).rows.filter(({ enabled }) => !enabled)).toHaveLength(1)
})
