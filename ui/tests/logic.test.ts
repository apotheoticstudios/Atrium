import { expect, test } from 'vitest'
import { changesOf, moved } from '../features/changes'
import { byVersion, bytes, inferMetadata, newestFirst } from '../features/format'
import { dependants } from '../features/Mods'
import { isFile, nexusFile, nexusPage, older, pictures, plain, short } from '../features/format'
import { active, ask, blank } from '../features/BrowseFilters'
import { detailsOf } from '../features/Imports'
import { families } from '../features/Library'
import { move } from '../features/order'
import { chain, conflictsOf, decide, decideAll, judge, kindOf, Loop, pick } from '../features/pairs'
import { turner } from '../features/Plugins'
import { mismatch } from '../features/InstallCollection'
import { copyName } from '../features/Profiles'
import { PURGE, sortTools } from '../features/Tools'
import { allOpen, linesOf, treeOf, type Branch } from '../features/tree'
import { list } from '../features/words'
import type { Plugin, PreviewFile } from '../preview'
import { queued } from '../queue'
import { lineUp } from '../features/Versions'
import { newerOf, unfit } from '../features/nexus'
import { fitOf, pick as pickFile } from '../features/skyrim'
import type { NexusSource, Policy, Profile, Variant } from '../types'

const variant = (name: string, version = '1'): Variant =>
  ({ id: name + version, modId: name, name, version, author: '', category: '' }) as Variant
const row = (name: string, enabled = true) => ({ variantId: name + '1', enabled })
const file = (path: string, owners: Record<string, string>) =>
  ({
    key: path.toLowerCase(),
    path,
    providers: Object.entries(owners).map(([name, digest]) => ({
      variantId: name + '1',
      path,
      digest,
      bytes: 1,
    })),
  }) as unknown as PreviewFile
const nothing: Policy = { rules: [], overrides: {} }
const archive = (filename: string, nexus: NexusSource | null = null) => ({
  ...{ filename, nexus, bytes: 1, expandedBytes: 1, fileCount: 1, digest: '' },
})

test('names, versions and pages from the names of files', () => {
  expect(inferMetadata('Pines v2.1.0.ZIP')).toEqual({ name: 'Pines', version: '2.1.0' })
  expect(inferMetadata('Oak-1.2.zip')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Oak-1.2.7z')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Oak-1.2.exe')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Pack 2025.zip')).toEqual({ name: 'Pack 2025', version: undefined })
  expect(inferMetadata('Oak 1.2 (1).zip')).toEqual({ name: 'Oak', version: '1.2' })
  expect(inferMetadata('Pack (2).zip').name).toBe('Pack (2)')
  // Nexus Mods adds a mod ID, the version and the upload time.
  const nexus = 'Static-3-Mesh Fix-12345-v1-2-0b-1600000000 (1).zip'
  expect(inferMetadata(nexus)).toEqual({ name: 'Static-3-Mesh Fix', version: '1.2.0b' })
  expect(nexusPage(archive(nexus))).toBe(
    'https://www.nexusmods.com/skyrimspecialedition/mods/12345',
  )
  expect(nexusPage(archive('Oak-1.2.zip'))).toBeUndefined()
  expect(inferMetadata('Pines-6289-3-1650000000.zip')).toEqual({ name: 'Pines', version: '3' })
  expect([...inferMetadata('🌲'.repeat(80) + '.zip').name]).toHaveLength(64)
})

test('versions go by their numbers, newest first', () => {
  const sorted = ['1.0-beta', '1.0-rc1', '1.0', '1.0a', '1.0b', '1.0.1', 'v1.9', '1.10', '2']
  for (const [i, a] of sorted.entries())
    for (const [j, b] of sorted.entries())
      expect(Math.sign(byVersion(a, b)), a + ' and ' + b).toBe(Math.sign(i - j))
  expect(byVersion('1', 'v1.0.0')).toBe(0)
  const mods = [variant('Oak', '1.9'), variant('Fir'), variant('Oak', '1.10'), variant('Oak', '1')]
  const order = newestFirst(mods).map((v) => v.name + ' ' + v.version)
  expect(order).toEqual(['Oak 1.10', 'Oak 1.9', 'Oak 1', 'Fir 1'])
})

test('sizes and lists read well at every length', () => {
  expect([0, 500, 2048, 1023.9 * 1024, 5.25 * 1024 ** 3].map(bytes)).toEqual([
    '0 B',
    '500 B',
    '2 KB',
    '1 MB',
    '5.3 GB',
  ])
  expect(list([])).toBe('')
  expect(list(['a', 'b'])).toBe('a and b')
  expect(list(['a', 'b', 'c', 'd'])).toBe('a, b and 2 more')
})

test('an invalid move leaves the rows as they are', () => {
  const rows = [row('a'), row('b'), row('c')]
  expect(move(rows, 0, 2).map((r) => r.variantId)).toEqual(['b1', 'c1', 'a1'])
  for (const [from, to] of [
    [0, 0],
    [-1, 1],
    [0, 3],
    [0.5, 1],
  ])
    expect(move(rows, from, to)).toBe(rows)
})

test('only the mods that were moved count as moved', () => {
  expect([...moved(['a', 'b', 'c', 'd'], ['b', 'c', 'd', 'a'])]).toEqual(['a'])
  expect([...moved(['a', 'b'], ['x', 'a', 'b'])]).toEqual([])
  const variants = new Map(
    [variant('a'), variant('a', '2'), variant('b'), variant('c')].map((v) => [v.id, v]),
  )
  const deployed = {
    id: 'p',
    rows: [
      { ...row('a'), modId: 'a' },
      { ...row('b'), modId: 'b' },
    ],
  }
  const { changes, total } = changesOf(
    [{ variantId: 'a2', enabled: false }, row('c')],
    variants,
    deployed,
  )
  expect(Object.fromEntries(changes)).toEqual({ a: ['replace', 'off'], c: ['add'] })
  // The one that is gone has no row, but it is a change as well.
  expect(total).toBe(3)
})

test('pairs only have files that differ, and mods that are on', () => {
  const variants = ['a', 'b', 'c'].map((name) => variant(name))
  const files = [
    file('Textures/x.dds', { a: '1', b: '2' }),
    file('same.esp', { a: '1', b: '1' }),
    file('three.esp', { a: '1', b: '1', c: '2' }),
  ]
  const { pairs, files: shared } = conflictsOf(files, [row('b'), row('a'), row('c')], variants)
  expect(pairs.map((p) => [p.id, p.files.length, p.kinds])).toEqual([
    ['b a', 1, 'Textures'],
    ['b c', 1, 'Plugins'],
    ['a c', 1, 'Plugins'],
  ])
  expect(shared.map((f) => f.path)).toEqual(['Textures/x.dds', 'three.esp'])
  expect(conflictsOf(files, [row('a'), row('b', false)], variants).pairs).toEqual([])
  expect(['a/b.txt', 'Sound/x.wav', 'x.BSA', 'x.txt'].map(kindOf)).toEqual([
    'Other',
    'Sounds',
    'Archives',
    'Other',
  ])
})

test('nobody wins a file until every pair of it has a winner', () => {
  const variants = ['a', 'b', 'c'].map((name) => variant(name))
  const files = [file('x.dds', { a: '1', b: '2', c: '3' })]
  const { pairs, files: shared } = conflictsOf(files, [row('a'), row('b'), row('c')], variants)
  const [ab, ac, bc] = pairs
  const all = new Set(['a', 'b', 'c'])
  const winner = (policy: Policy) => judge(policy).file(shared[0]).mod?.name
  let policy = decide(nothing, ab, 0, all)
  expect(judge(policy).winner(ab)).toBe(0)
  expect(winner(policy)).toBeUndefined()
  policy = decide(policy, ac, 0, all)
  expect(winner(policy)).toBe('a')
  // a beats b and c beats a, so b cannot beat c.
  const round = decide(policy, ac, 1, all)
  expect(() => decide(round, bc, 0, all)).toThrow(Loop)
  // A mod that is off is not in the list, so it must not stand in the way.
  expect(() => decide(round, bc, 0, new Set(['b', 'c']))).not.toThrow()
  expect(chain(policy.rules, 'c', 'a')).toEqual(['c', 'a'])

  const picked = pick(policy, shared, variants[1])
  expect(picked.overrides).toEqual({ 'x.dds': 'b1' })
  expect(judge(picked).file(shared[0])).toMatchObject({ mod: { name: 'b' }, picked: true })
  // Picking the mod that wins anyway leaves nothing to remember.
  expect(pick(picked, shared, variants[0]).overrides).toEqual({})
  // A new winner for the pair ends a choice against it.
  expect(decide(picked, ab, 0, all).overrides).toEqual({})
  expect(judge(decide(policy, ab, -1, all)).winner(ab)).toBe(-1)

  // All at once, the last mod wins, but a winner that somebody picked stays.
  const last = decideAll(picked, [bc], () => 1, all)
  expect(judge(last).winner(bc)).toBe(1)
  expect(last.overrides).toEqual({})
  const own = decide(nothing, ac, 0, all)
  const rest = judge(decideAll(own, [ab, bc], () => 1, all))
  // a beats c and b beats a, so c cannot beat b. That pair stays open.
  expect([ab, ac, bc].map((pair) => rest.winner(pair))).toEqual([1, 0, -1])
})

const made = (name: string, tool: string) => ({
  ...variant(name),
  id: `made-${name}`,
  archive: { filename: `Files that ${tool} wrote` } as Variant['archive'],
})
test('the outfits of Atrium win over those of BodySlide, unless somebody says otherwise', () => {
  const variants = [made('outfits', 'Outfits'), made('slide', 'BodySlide x64'), variant('robe')]
  const rows = variants.map(({ id }) => ({ variantId: id, enabled: true }))
  const providers = variants.map(({ id }, i) => ({ variantId: id, digest: String(i) }))
  const both = { ...file('Meshes/robe.nif', {}), providers } as unknown as PreviewFile
  const { pairs, files } = conflictsOf([both], rows, variants)
  const [pair, own] = pairs
  const all = new Set(['outfits', 'slide', 'robe'])
  expect(pairs.map((one) => judge(nothing).winner(one))).toEqual([0, 0, 0])
  expect(judge(nothing).file(files[0]).mod?.name).toBe('outfits')
  expect(judge(decide(nothing, pair, 1, all)).winner(pair)).toBe(1)
  // The library puts them before all other output then, so somebody has to say who wins there.
  expect(judge(decide(nothing, own, 1, all)).winner(pair)).toBe(-1)
})

test('of two tools the one that ran last wins, since it works with what the other one made', () => {
  const outfits = made('outfits', 'Outfits')
  const patched = made('patched', 'PGPatcher')
  const winner = (...variants: Variant[]) => {
    const rows = variants.map(({ id }) => ({ variantId: id, enabled: true }))
    const providers = variants.map(({ id }, i) => ({ variantId: id, digest: String(i) }))
    const mesh = { ...file('Meshes/robe.nif', {}), providers } as unknown as PreviewFile
    const { files, pairs } = conflictsOf([mesh], rows, variants)
    const { mod } = judge(nothing).file(files[0])
    if (pairs.length === 1) expect(judge(nothing).winner(pairs[0])).toBe(variants.indexOf(mod!))
    return mod?.name
  }
  expect(winner(variant('robe'), outfits, patched)).toBe('patched')
  expect(winner(variant('robe'), patched, outfits)).toBe('outfits')
  expect(winner(outfits, patched)).toBe('patched')
  expect(winner(patched, outfits)).toBe('outfits')
})

test('settings win over the empty lists of the part for the game', () => {
  const variants = [variant('list'), made('part', 'Mod settings'), made('mine', 'Settings')]
  const rows = variants.map(({ id }) => ({ variantId: id, enabled: true }))
  const providers = variants.map(({ id }, i) => ({ variantId: id, digest: String(i) }))
  const wishes = { ...file('SKSE/Plugins/AtriumSettings.txt', {}), providers }
  const { pairs } = conflictsOf([wishes as unknown as PreviewFile], rows, variants)
  // The first one with the part, the first one with the last one, and the part with the last one.
  expect(pairs.map((one) => judge(nothing).winner(one))).toEqual([0, 1, 1])
  const other = judge(decide(nothing, pairs[0], 1, new Set(['list', 'part', 'mine'])))
  expect(pairs.map((one) => other.winner(one))).toEqual([1, 1, 1])
})

test('the folders of a list of paths become a tree', () => {
  const show = (branches: Branch<string>[], start = ''): string[] =>
    branches.flatMap(({ name, all, files, folders }) => [
      `${start}${name} ${all.length}`,
      ...show(folders, start + '  '),
      ...files.map((path) => `${start}  - ${path.split('/').at(-1)}`),
    ])
  const paths = [
    'Oak.esp',
    'Oak.bsa',
    'textures/a/b/c/one.dds',
    'Textures/A/B/C/two.dds',
    'textures/set 10/x.dds',
    'textures/set 9/x.dds',
    'textures/set 9/deep/down/y.dds',
    'interface/map.swf',
    'interface/exported/hud.gfx',
    'scripts/s.pex',
    'readme.txt',
    'SKSE/Plugins/oak.dll',
  ]
  const tree = treeOf(
    paths,
    (path) => path,
    (path) => path === 'scripts/s.pex' || path.startsWith('textures/set 10'),
  )
  expect(show(tree)).toEqual([
    'Textures 5',
    '  set 10 1',
    '    - x.dds',
    '  a/b/c 2',
    '    - one.dds',
    '    - two.dds',
    '  set 9 2',
    '    deep/down 1',
    '      - y.dds',
    '    - x.dds',
    'Scripts 1',
    '  - s.pex',
    'Interface 2',
    '  Not in a folder 1',
    '    - map.swf',
    '  exported 1',
    '    - hud.gfx',
    'Plugins 1',
    '  - Oak.esp',
    'Archives 1',
    '  - Oak.bsa',
    'Other 2',
    '  Not in a folder 1',
    '    - readme.txt',
    '  SKSE/Plugins 1',
    '    - oak.dll',
  ])
  const names = (all: boolean, turned: string[]) => {
    const lines = linesOf(tree, { all, turned: new Set(turned) }, (path) => path)
    expect(new Set(lines.map(({ key }) => key)).size).toBe(lines.length)
    return lines.map(({ branch, file }) => file ?? branch.name)
  }
  // Kinds with folders start open.
  expect(names(false, [])).toHaveLength(6 + 7)
  expect(names(false, ['Textures', './Plugins']).slice(0, 2)).toEqual(['Textures', 'Scripts'])
  expect(names(false, ['./Plugins'])).toContain('Oak.esp')
  expect(names(false, ['./Plugins'])).not.toContain('Oak.bsa')
  expect(names(true, [])).toHaveLength(6 + 8 + paths.length)
  expect(allOpen(tree, { all: true, turned: new Set() })).toBe(true)
  expect(allOpen(tree, { all: true, turned: new Set(['textures/set 9/deep/down']) })).toBe(false)
})

test('a choice for a file that goes elsewhere counts under both of its paths', () => {
  const variants = ['a', 'b'].map((name) => variant(name))
  const rows = variants.map(({ name }) => row(name))
  const moved = file('KeywordItemDistributor/Oak_KID.ini', { a: '1', b: '2' })
  const shared = conflictsOf([{ ...moved, also: 'oak_kid.ini' }], rows, variants)
  const [oak] = shared.files
  const first = (policy: Policy) => judge(policy).file(oak)
  // The library keeps a choice under the path that the mod itself has.
  const saved = { ...nothing, overrides: { 'oak_kid.ini': 'a1' } }
  expect(first(saved)).toMatchObject({ mod: { name: 'a' }, picked: true })
  expect(pick(saved, [oak], variants[1]).overrides).toEqual({ [oak.key]: 'b1' })
  expect(pick(saved, [oak], null).overrides).toEqual({})
  expect(decide(saved, shared.pairs[0], 1, new Set(['a', 'b'])).overrides).toEqual({})
  const both = { ...nothing, overrides: { 'oak_kid.ini': 'a1', [oak.key]: 'b1' } }
  expect(first(both).mod?.name).toBe('b')
})

test('a plugin takes along what it needs or what needs it', () => {
  const plugin = (name: string, masters: string[] = [], fixed = false) =>
    ({ name, masters, fixed }) as Plugin
  const all = [plugin('Skyrim.esm', [], true), plugin('a', ['Skyrim.esm']), plugin('b', ['a'])]
  const turned = turner(all)
  expect([...turned(['a'], false)]).toEqual(['a', 'b'])
  expect([...turned(['b'], true)]).toEqual(['b', 'a'])
  expect([...turned(['Skyrim.esm'], false)]).toEqual([])
})

test('the dependants of a mod also come from its plugins', () => {
  const mods = ['a', 'b', 'c', 'd'].map((name) => variant(name))
  const all = new Map(mods.map((mod) => [mod.id, mod]))
  const plugin = (at: number, name: string, masters: string[], enabled = true) =>
    ({ name, masters, enabled, variantId: mods[at].id }) as Plugin
  const plugins = [
    ...[plugin(0, 'a.esm', []), plugin(1, 'b.esp', ['a.esm']), plugin(2, 'c.esp', ['b.esp'])],
    plugin(3, 'd.esp', ['a.esm'], false),
  ]
  const rows = mods.map((mod) => ({ variantId: mod.id, enabled: true }))
  const names = (own: typeof rows) =>
    dependants(mods[0].id, own, all, plugins, {}).map((mod) => mod.name)
  expect(names(rows)).toEqual(['b', 'c'])
  expect(names(rows.map((row, i) => ({ ...row, enabled: i !== 1 })))).toEqual([])
})

test('names for copies, order of tools and versions of a mod', () => {
  const profile = (name: string) => ({ id: name, name, rows: [] }) as unknown as Profile
  expect(copyName('Wild', [profile('Wild')])).toBe('Wild copy')
  expect(copyName('Wild', [profile('WILD COPY')])).toBe('Wild copy 2')
  expect(copyName('x'.repeat(64), [])).toHaveLength(64)

  const tool = (id: string) => ({
    ...{ id, name: id, path: '', status: 'ready' as const, arguments: '', suggested: '' },
    pinned: id === 'b',
  })
  const sorted = sortTools(['c', 'a', 'b'].map(tool), false)
  expect(sorted.map((t) => t.id)).toEqual([PURGE, 'b', 'c', 'a'])

  const [a] = families(
    [variant('a', '2'), variant('a', '1'), variant('b')],
    [{ ...profile('p'), rows: [row('a')] }],
  )
  expect(a.versions.map((v) => v.version)).toEqual(['2', '1'])
  expect(a.used.get('p')!.version).toBe('1')
})

test('library calls run one at a time and continue after a failure', async () => {
  const log: string[] = []
  const call = (name: string, fails = false) =>
    queued(async () => {
      log.push(name + ' starts')
      await Promise.resolve()
      log.push(name + ' ends')
      if (fails) throw Error(name)
      return name
    })
  const results = await Promise.allSettled([call('first', true), call('second')])
  expect(log).toEqual(['first starts', 'first ends', 'second starts', 'second ends'])
  expect(results.map((r) => r.status)).toEqual(['rejected', 'fulfilled'])
})

test('both kinds of names from Nexus Mods say the same about a file', () => {
  const spaced = 'SkyUI 12604 6.12 2026-12-06T13-45Z Ae46WdHwC'
  const dashed = 'SkyUI-12604-6-12-1796564735'
  for (const name of [spaced, dashed].flatMap((n) => [n + '.zip', n + ' (1).zip'])) {
    expect(inferMetadata(name)).toEqual({ name: 'SkyUI', version: '6.12' })
    expect(nexusFile(name)).toMatchObject({ id: 12604, version: '6.12' })
    expect(nexusPage(archive(name))).toBe(
      'https://www.nexusmods.com/skyrimspecialedition/mods/12604',
    )
    for (const filename of [spaced, dashed].map((n) => n + '.zip'))
      expect(isFile(archive(name), { fileId: 1, filename })).toBe(true)
    for (const filename of [
      'SkyUI-12604-6-12-1796564760.zip',
      'SkyUI-12605-6-12-1796564735.zip',
      'SkyUI 12604 6.12 2026-12-06T13-46Z Ae46WdHwC.zip',
      'SkyUI.zip',
    ])
      expect(isFile(archive(name), { fileId: 1, filename })).toBe(false)
  }
  // With seconds, another name is another file.
  const patch = { fileId: 1, filename: 'Patch-12604-6-12-1796564735.zip' }
  expect(isFile(archive(dashed + '.zip'), patch)).toBe(false)
  expect(inferMetadata('Pines 2020 48213 v1.0-RC1 2026-08-03T09-41Z aB3dE-1-0-RC1.rar')).toEqual({
    name: 'Pines 2020',
    version: '1.0-RC1',
  })
  expect(nexusFile('Pines 48213 1.0 2026-08-03.zip')).toBeNull()
})

test('versions are only older when that is certain', () => {
  expect(older('1.2', 'v1.10.0')).toBe(true)
  for (const [a, b] of [
    ['1.0', '1.0.0'],
    ['2.0', '1.9.9'],
    ['1.0', '1.1-beta'],
    ['final', '2.0'],
    ['1.0', ''],
  ])
    expect(older(a, b)).toBe(false)
  expect(nexusFile('Oak-3-v1-2-1600000000 (1).zip')).toMatchObject({ id: 3, version: '1.2' })
})

test('large counts are short', () => {
  expect([0, 999, 1000, 9_960, 61_234, 999_499, 999_500, 2_400_000].map(short)).toEqual([
    '0',
    '999',
    '1k',
    '10k',
    '61k',
    '999k',
    '1M',
    '2.4M',
  ])
})

test('a description becomes plain paragraphs', () => {
  const text =
    '[center][img]https://x.y/a.png[/img][/center][size=3][b]Oak &amp; pine[/b]\n<br />Second line\n<br />\n<br />' +
    '[list]\n<br />[*]One\n<br />[*][url=https://evil.test]Two[/url]\n<br />[/list]\n<br />' +
    '&lt;script&gt;alert(1)&lt;/script&gt; <script>x</script><img src=x onerror=y> [Optional] &#8226; &#0;&bogus;'
  expect(plain(text)).toEqual([
    'Oak & pine\nSecond line',
    '• One\n• Two',
    '<script>alert(1)</script> x [Optional] • &bogus;',
  ])
  expect(plain('')).toEqual([])
})

test('the pictures of a description come from Nexus Mods only, without what stands around them', () => {
  const at = (name: string) => 'https://staticdelivery.nexusmods.com/mods/1704/images/' + name
  const text = `[center][img]${at('1/a.png')}[/img][/center] [IMG=left]${at('b.JPG')}[/IMG]
    [img=${at('c.jpeg')}] [img width=300] ${at('d.gif')}?width=9 [/img] <img alt="x: y" src='${at('e.webp')}'/>
    [url=${at('link.jpg')}][img]${at('f.jpg')}][/img][/url] [img]${at('page.png')}[/img] [img]${at('b.JPG')}[/img]
    [img]http://staticdelivery.nexusmods.com/g.png[/img] [img]https://i.imgur.com/h.png[/img]
    [img]https://i.imgur.com/?${at('i.png')}[/img] [img]https://staticdelivery.nexusmods.com.evil.org/j.png[/img]
    [img][/img] ${at('k.png')} [img]${at('no-picture')}[/img]`
  const own = ['1/a.png', 'b.JPG', 'c.jpeg', 'd.gif', 'e.webp', 'f.jpg', 'page.png'].map(at)
  expect(pictures(null, text)).toEqual(own)
  expect(pictures(at('page.png'), text)).toEqual([at('page.png'), ...own.slice(0, -1)])
  expect(pictures(null, '')).toEqual([])
  const many = Array.from({ length: 20 }, (_, i) => `[img]${at(i + '.png')}[/img]`).join('')
  expect(pictures(at('page.png'), many)).toHaveLength(12)
})

test('filters become a question for Nexus Mods and chips', () => {
  const more = { text: 'oak', sort: 'name' as const, up: true, seed: 1 }
  const query = ask(blank, more, [5], true)
  expect(query).toMatchObject({
    ...more,
    adult: null,
    since: null,
    withoutMods: [],
    withoutTags: [],
  })
  expect(active(blank, true)).toEqual([])
  // Settings hide them, whatever the filter says.
  expect(ask({ ...blank, adult: 'only' }, more, [], false).adult).toBe(false)
  expect(active({ ...blank, adult: 'only' }, false)).toEqual([])
  const filters = {
    ...blank,
    dates: 'x',
    days: ['2026-01-02', '2026-01-03'] as [string, string],
    tags: { Armour: true, Swearing: false },
    original: true,
    adult: 'only' as const,
    size: ['2', '-4'] as [string, string],
    downloads: ['', '9999999999'] as [string, string],
    missing: true,
  }
  const own = ask(filters, more, [5], true)
  expect(own).toMatchObject({
    tags: ['Armour'],
    withoutTags: ['Swearing', 'Translation'],
    adult: true,
    size: [2048, null],
    downloads: [null, 2 ** 31 - 1],
    withoutMods: [5],
  })
  expect(own.until! - own.since!).toBe(2 * 24 * 60 * 60 - 1)
  const chips = active(filters, true)
  expect(chips.map(([label]) => label)).toContain('Not Swearing')
  expect(chips.find(([label]) => label === 'Not Swearing')![1]).toEqual({ tags: { Armour: true } })
})

test('only files that the library can read can be installed', () => {
  const off = (filename: string) => unfit({ ...file, filename })
  const file = {
    ...{ fileId: 1, groupId: 1, category: 'MAIN', date: 1, name: 'Oak', version: '1' },
    ...{ primary: 1, description: null, sizeInBytes: '1' },
  }
  for (const end of ['zip', '7z', 'RAR', 'exe']) expect(off('Oak-7-1.' + end)).toBeUndefined()
  expect(off('Oak-7-1.pdf')).toBe('Atrium cannot import pdf files.')
  // Only the download finds out what these are.
  expect(off('Oak 1.7.99-7-1-2-1787767624')).toBeUndefined()
})

test('other versions of a mod go by the groups of Nexus Mods, not by the highest number', () => {
  const file = (fileId: number, groupId: number | null, category: string, date = fileId) => ({
    ...{ fileId, groupId, category, date, name: 'Oak', version: '' + fileId, primary: 0 },
    ...{ description: null, sizeInBytes: '1', filename: `Oak-7-${fileId}-1600000000.zip` },
  })
  const own = (fileId: number, linked = true) => ({
    ...variant('Oak', '' + fileId),
    archive: archive(
      linked ? 'renamed.zip' : `oak-7-${fileId}-1600000000 (1).ZIP`,
      linked ? { modId: 7, fileId } : null,
    ),
  })
  const files = [
    ...[file(1, 1, 'OLD_VERSION'), file(2, 1, 'ARCHIVED'), file(3, 1, 'OLD_VERSION')],
    ...[file(4, 1, 'MAIN'), file(9, 2, 'MAIN'), file(5, 2, 'OPTIONAL')],
  ]
  const ids = (versions: Variant[], all = files) => {
    const { now, old, others, unsure } = lineUp(versions, all)
    return [...[now, old, others].map((files) => files.map((f) => f.fileId)), unsure]
  }
  // An older import only has its file name.
  for (const linked of [true, false]) {
    expect(ids([own(3, linked)])).toEqual([[4], [2, 1], [9, 5], false])
    expect(ids([own(4, linked), own(1, linked)])).toEqual([[], [3, 2], [9, 5], false])
  }
  // Nexus Mods does not have it any more.
  expect(ids([own(8)])).toEqual([[], [], [9, 4, 5, 3, 2, 1], true])
  expect(ids([own(1)], [file(1, null, 'MAIN')])).toEqual([[], [], [], false])
  expect(ids([own(1)], [file(1, 1, 'MAIN'), file(2, 1, 'REMOVED')])).toEqual([[], [], [], false])
})

test('a version that its author put into another group is found by its name', () => {
  const file = (fileId: number, name: string, version: string, category: string) => ({
    ...{ fileId, groupId: fileId, category, date: fileId, name, version, primary: 0 },
    ...{ description: null, sizeInBytes: '1', filename: 'x.zip' },
  })
  const found = (...files: ReturnType<typeof file>[]) => {
    const own = { ...variant('Oak'), archive: archive('x.zip', { modId: 7, fileId: 1 }) }
    const { now, old, others, unsure } = lineUp([own], files)
    return [...[now, old, others].map((files) => files.map((f) => f.fileId)), unsure]
  }
  const old = file(1, 'Oak v1-0', '1.0', 'OLD_VERSION')
  expect(
    found(old, file(2, 'Oak 2.0', '2.0.0', 'ARCHIVED'), file(3, 'Oak v3.1', '3.1', 'MAIN')),
  ).toEqual([[3], [], [2], false])
  // Two current files are two mods, and nobody knows which one it was.
  expect(found(old, file(2, 'Oak', '2.0', 'MAIN'), file(3, 'Oak', '3.0', 'MAIN'))).toEqual([
    ...[[], [], [3, 2]],
    true,
  ])
  expect(found(file(1, 'Oak', '1', 'MAIN'), file(2, 'Oak', '2', 'MAIN'))).toEqual([
    ...[[], [], [2]],
    false,
  ])
  // Sizes and parts are other files, not other versions.
  expect(found(file(1, 'Oak 2K', '2', 'OLD_VERSION'), file(2, 'Oak 4K', '4', 'MAIN')).at(-1)).toBe(
    true,
  )
  expect(
    found(file(1, 'Oak Part 1', '1', 'OLD_VERSION'), file(2, 'Oak Part 2', '2', 'MAIN')).at(-1),
  ).toBe(true)
})

test('a mod gets its name by itself, and never the one of another mod', () => {
  const offer = (filename: string) => ({ token: 1, filename, bytes: 1 })
  const own = (name: string, filename: string, more: Partial<Variant> = {}): Variant => ({
    ...variant(name),
    archive: archive(filename),
    ...more,
  })
  const name = (filename: string, known: Parameters<typeof detailsOf>[1], ...all: Variant[]) =>
    detailsOf(offer(filename), known, all)
  // Without Nexus Mods, the name of the file has to do.
  expect(name('Oak v2.1.zip', {})).toEqual({
    ...{ name: 'Oak', version: '2.1', author: '', category: '' },
  })
  expect(name('.zip', {}).name).toBe('Unnamed mod')
  expect(name('Oak.zip', { about: { name: 'Old Oak', author: 'Sam' } })).toEqual({
    ...{ name: 'Old Oak', version: '1.0', author: 'Sam', category: '' },
  })
  // A new version belongs to the mod that is here, whatever that is called by now.
  const mine = own('My oak', 'Oak-5-1-0-1600000000.zip', { category: 'Trees' })
  const next = name('Oak-5-2-0-1700000000.zip', { about: { name: 'Oak', category: 'X' } }, mine)
  expect(next).toMatchObject({ name: 'My oak', category: 'Trees' })
  expect(name('Other.zip', { as: mine.modId }, mine).name).toBe('My oak')
  // Two pages can both have a file with this name.
  const patch = own('Patch', 'Patch-5-1-0-1600000000.zip')
  const file = 'Patch-6-1-0-1600000000.zip'
  const about = { name: 'Patch', author: 'Kim' }
  expect(name(file, { about }, patch).name).toBe('Patch (Kim)')
  const both = [patch, own('Patch (Kim)', 'Patch-7-1-0-1600000000.zip')]
  expect(name(file, { about }, ...both).name).toBe('Patch (6)')
})

test('what an author says decides whether a file is for this Skyrim', () => {
  type One = { name: string; description: string; version?: string; date?: number }
  const one = (name: string, description = '', more = {}): One => ({ name, description, ...more })
  /** For 1.5.97, 1.6.640, 1.6.1170 and 1.7.104. */
  const fits = (own: One, others: One[] = []) =>
    ['1.5.97', '1.6.640', '1.6.1170', '1.7.104']
      .map((runtime) => fitOf(own, [own, ...others], runtime))
      .join('')
  // All of these are how authors on Nexus Mods write it.
  const said: [string, string][] = [
    ['For SSE 1.5.97 only.', '4000'],
    ['Compatible with Skyrim Special Edition 1.6.1170 from Steam', '0140'],
    ['AE 1.6.629 and newer', '0444'],
    ['Skyrim SE 1.6.629+  No sleepwear', '0444'],
    ['Special Edition (1.5.97.0 and earlier)', '4000'],
    ['SE 1.5.39 - 1.5.97<br>AE up to 1.6.353', '4000'],
    ['For Skyrim 1.6.640 - 1.7.104.', '0444'],
    ['For game versions v1.5.x / v1.6.x', '4440'],
    ['1.5.97, 1.6.117x, 1.7.x and VR', '4144'],
    ['For AE(1.6+) users', '0444'],
    ['Steam (1.5+)', '4444'],
    ['For SE and AE (1.5.97, 1.6 and 1.7, Steam and GOG)', '4444'],
    ['Supports SE 1.5.97 Supports AE 1.6.640 and higher', '4444'],
    ['For game version &gt; 1.5.39', '4444'],
    ['For Skyrim SE versions before 1.7.99 and VR', '4440'],
    ['Skyrim SE, AE (1.6.1170+) &amp; VR', '4144'],
    ['For the latest versions (1.6.1130+, 1.7.104+)', '0144'],
    ['Special Edition and Anniversary Edition 1.7.104 (Steam) and 1.6.1179 (GOG)', '0004'],
    ['Supports 1.5.97 and 1.6.1170. Does not work with 1.7.x', '4140'],
    ['Supports Special Edition 1.6.629–1.6.659 and Skyrim VR 1.4.15.1.', '0410'],
    ['Solo para la versión 1.7.104.0.8.', '0004'],
    ['Use this version if you are on GOG, or on Steam 1.6.1170', '0140'],
    ['DON\u2019T use with 1.6.1130+', '2200'],
    ['Test for versions other than 1.6.1170', '2202'],
    // What is on another page says nothing about this one.
    ['Supports only v1.5.97 game runtime version, get the v1.6+ version here: https://a.b', '4000'],
    ['For 1.6.1170. Backported DLL for 1.5.97 is available from Sam', '0140'],
    // These leave open whether others work.
    ['Added support for Skyrim 1.7.99, previous versions are still compatible', '2222'],
    ['Includes All SSE/AE versions (including 1.6.1170)', '4242'],
    ['Tested with 1.6.640', '2422'],
    ['NOT retested in-game on Skyrim 1.6.1170.0', '2222'],
    ['The preloader is no longer required for 1.7.99', '2222'],
    ['If you’re still using the 1.5.97 masterfiles, use version 2.0 under Old files.', '2222'],
    ['For both the Special Edition and Anniversary Edition', '2222'],
    // Numbers of mods and of SKSE are no versions of Skyrim.
    ['Version 1.6.2 of the mod. Requires SKSE 2.2.6', '2222'],
    ['', '2222'],
  ]
  for (const [text, all] of said) expect([text, fits(one('Oak', text))]).toEqual([text, all])
  expect(fits(one('Oak SE for 1_5_97'))).toBe('4000')
  expect(fits(one('Oak VR'))).toBe('0000')
  expect(fits(one('Oak GOG'))).toBe('0000')
  // An edition only counts if the other one has a file of its own.
  expect(fits(one('Oak SE'))).toBe('2222')
  expect(fits(one('Oak SE'), [one('Oak AE')])).toBe('3000')
  expect(fits(one('Oak AE'), [one('Oak SE'), one('Snow')])).toBe('0333')
  const both = 'Requires Skyrim Special Edition or Skyrim Anniversary Edition'
  expect(fits(one('Oak SE', both), [one('Oak AE')])).toBe('2222')
  expect(fitOf(one('Oak', 'For 1.5.97'), [], null)).toBe(2)
  // “And newer” does not promise what came out later and broke SKSE plugins.
  const since = (year: number) => ({ date: Date.UTC(year, 0) / 1000 })
  const newer = 'For Skyrim SE 1.5.39 and newer'
  expect(fits(one('Oak', newer, since(2020)))).toBe('4222')
  expect(fits(one('Oak', newer, since(2023)))).toBe('4442')
  expect(fits(one('Oak', 'For Skyrim 1.6.640 and later', since(2023)))).toBe('0442')
  // Some mods have versions like those of Skyrim.
  const mine = 'Version 1.6.x may be installed on a game in progress'
  expect(fits(one('Oak', mine, { version: '1.6.1' }))).toBe('2222')
})

test('the file for this Skyrim is only chosen if it is clear which', () => {
  const file = (fileId: number, name: string, description: string, more = {}) => ({
    ...{ fileId, groupId: null, name, description, version: '1', category: 'MAIN', primary: 0 },
    ...{ date: fileId, sizeInBytes: '1', filename: name + '.zip', ...more },
  })
  const pick97 = (...files: ReturnType<typeof file>[]) => pickFile(files, '1.5.97')?.fileId
  const newer = file(1, 'Oak', 'For 1.7.104', { primary: 1 })
  const old = { category: 'OLD_VERSION' }
  expect(pick97(newer, file(2, 'Oak SE', 'For 1.5.97'))).toBe(2)
  expect(pick97(newer, file(2, 'Oak', '1.5.97', old), file(3, 'Oak', '1.5.97', old))).toBe(3)
  // Something else on the page is no replacement, and neither is an old file that says nothing.
  expect(pick97(newer, file(2, 'Oak patch', ''))).toBeUndefined()
  expect(pick97(newer, file(2, 'Oak patch', 'For 1.5.97', old))).toBeUndefined()
  expect(pick97(newer, file(2, 'Oak', '', old))).toBeUndefined()
  // Both could be needed.
  expect(pick97(file(1, 'Oak', 'For 1.5.97'), file(2, 'Loader', ''))).toBeUndefined()
  expect(pick97(file(1, 'Oak', '', { primary: 1 }), file(2, 'Snow', '1.5.97'))).toBe(1)
  expect(pickFile([newer, file(2, 'Oak', 'For 1.5.97')], null)?.fileId).toBe(1)
  // The file for another Skyrim can be an optional one.
  expect(pick97(newer, file(3, 'Oak for 1.5.97', '', { category: 'OPTIONAL' }))).toBe(3)

  // SKSE has a file for each build. Whoever names more than one means that others work as well.
  const at = (runtime: string, ...files: ReturnType<typeof file>[]) =>
    pickFile(files, runtime)?.fileId
  const skse = file(2, 'SKSE', 'Compatible with 1.7.104 from Steam', { primary: 1 })
  expect(at('1.7.99', skse, file(1, 'SKSE', 'Compatible with 1.7.99', old))).toBe(1)
  expect(at('1.7.99', skse, file(1, 'SKSE', 'For 1.7.x', old))).toBe(2)
  // Another size or part is another file.
  const [small, large] = [file(1, 'Oak 2K', 'For 1.6.1170'), file(2, 'Oak 4K', 'For 1.6.1170')]
  expect(at('1.6.1170', small, large)).toBeUndefined()
  const parts = [1, 2].map((part) => file(part, 'Oak part ' + part, 'For 1.6.1170'))
  expect(at('1.6.1170', ...parts)).toBeUndefined()
  // Without a first file, one that names this Skyrim is better than the same one that does not.
  expect(at('1.6.1170', file(1, 'Oak', 'For 1.6.x'), file(2, 'Oak', ''))).toBe(1)
  // What came out before the file for an older Skyrim is not for a newer one.
  const [first, next] = [
    file(1, 'Oak', '', { date: 1.6e9 }),
    file(2, 'Oak for 1.6.xxx', '', { date: 1.65e9 }),
  ]
  expect([at('1.5.97', first, next), at('1.6.1170', first, next)]).toEqual([1, 2])
  expect(at('1.7.104', first, next)).toBeUndefined()
  // An author who says nothing about the main file means everybody.
  expect(at('1.6.1170', file(2, 'Oak', '', { primary: 1 }), file(1, 'Oak', '1.6.1170'))).toBe(2)
})

test('an update for another Skyrim is skipped for an older one that fits', () => {
  const at = { version: '1', uploaded: 1 }
  const outcome = {
    ...{ type: 'newer' as const, fileId: 3, name: 'Oak', about: 'For 1.7.104', ...at },
    before: [{ fileId: 2, name: 'Oak', about: 'For 1.6.1170', ...at }],
  }
  const id = (runtime?: string) => newerOf(outcome, runtime)?.fileId
  expect([id(), id('1.7.104'), id('1.6.1170'), id('1.5.97')]).toEqual([3, 3, 2, undefined])
  // The file for the other edition is no update either.
  const other = { type: 'newer' as const, fileId: 5, name: 'Oak AE', about: null, ...at }
  const own = (filename: string) => newerOf(other, '1.5.97', archive(filename))?.fileId
  expect(own('Oak SE-5-1-0-1600000000.zip')).toBeUndefined()
  expect(own('Oak-5-1-0-1600000000.zip')).toBe(5)
})

test('a collection for the version of Skyrim that is here has no warning', () => {
  expect(mismatch(['1.6.1170.0', '1.5.97.0'], '1.6.1170')).toBe('')
  expect(mismatch(['1.5.97.0'], '1.6.1170')).toBe('Made for Skyrim 1.5.97. You have 1.6.1170.')
})
