import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type {
  Collection,
  CollectionsApi,
  Install,
  Left,
  Member,
  Plan,
  RunAction,
  RunState,
  SetDetails,
} from '../collections'
import type { Load } from '../nexus'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Row, Variant, Workspace } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'
import { isOpen, type Nexus, type Wanted } from './nexus'
import type { Page } from './Sidebar'
import { isProgram } from './programs'
import { count, list as listed } from './words'

/** A collection as the person sees it: one revision, and what goes on with it. */
export type Own = Pick<Install, 'name' | 'slug' | 'revision'> & {
  /** The same for all of its revisions. */
  key: string
  author: string
  /** Missing until its file is here. */
  here?: Collection
  plan?: Install
  run?: RunState
  /** Another revision, whose place in profiles this one takes. */
  old?: Collection
}
/** The slug and revision in the address of a collection, or in a link to one. */
export function setOf(text: string) {
  const [, slug, revision] = /\/collections\/(\w+)(?:\/revisions\/(\d+))?/i.exec(text) ?? []
  return slug ? { slug, revision: revision ? Number(revision) : null } : undefined
}
export const pageOf = (slug: string) =>
  'https://www.nexusmods.com/skyrimspecialedition/collections/' + slug
const keyOf = (slug: string | null, name: string, author: string) =>
  slug?.toLowerCase() ?? name + '\n' + author
/** Whether an installation of it is not over. */
export const isLive = ({ plan }: Own) => !!plan && !plan.over

/** One entry for all revisions of a collection: the one that goes on, or that profiles have. */
export function shelved(all: Collection[], plans: Install[], runs: RunState[]): Own[] {
  const groups = new Map<string, Own[]>()
  const put = (author: string, plan: Install | undefined, here?: Collection) => {
    const { name } = here?.info ?? plan!
    const { slug, revision } = here ?? plan!
    const key = keyOf(slug, name, author)
    const run = runs.find(({ id }) => id === plan?.id)
    groups.set(key, [
      ...(groups.get(key) ?? []),
      { key, name, author, slug, revision, here, plan, run },
    ])
  }
  for (const plan of plans) if (!plan.collection) put('', plan)
  for (const here of all) {
    const plan = plans.find(({ collection }) => collection === here.id)
    put(here.info.author, plan, here)
  }
  return [...groups.values()].map((list) => {
    const used = list.find(({ here }) => here?.profiles.length)
    const first = list.find(isLive) ?? used ?? list[0]
    return { ...first, old: used === first ? undefined : used?.here }
  })
}

/** How a profile has a mod that is installed. */
export type Has = 'on' | 'off' | 'other' | 'none'
export function reader({ rows }: Profile, variants: Map<string, Variant>) {
  const own = new Map(rows.map((row) => [variants.get(row.variantId)?.modId, row]))
  return ({ versions }: Member): { is: Has; version?: string } => {
    // A tool has a folder of its own.
    if (versions.some((id) => isProgram({ id }))) return { is: 'on' }
    const row = own.get(variants.get(versions[0])?.modId)
    if (!row) return { is: 'none' }
    const { version } = variants.get(row.variantId)!
    return { is: row.variantId !== versions[0] ? 'other' : row.enabled ? 'on' : 'off', version }
  }
}
/** Gives a profile these mods the way the collection has them. */
export const restored = (rows: Row[], mods: Member[], variants: Map<string, Variant>) =>
  mods
    .flatMap(({ versions }) => versions)
    .filter((id) => !isProgram({ id }))
    .reduce((rows, variantId) => {
      const family = variants.get(variantId)?.modId
      const at = rows.findIndex((row) => variants.get(row.variantId)?.modId === family)
      const own = { variantId, enabled: true }
      return at < 0 ? [...rows, own] : rows.map((row, i) => (i === at ? own : row))
    }, rows)

/** The file that a mod of a collection still needs from Nexus Mods. */
export function wantedOf({ origin, state, name, version, author, category }: Member) {
  if (origin.type !== 'nexus' || state !== 'missing') return undefined
  const about = { name, version, author, category }
  return { id: origin.modId, file: origin.fileId, about } satisfies Wanted
}
export const loadOf = (loads: Load[] | undefined, wanted: Wanted | undefined) =>
  wanted &&
  loads?.find(
    (load) =>
      load.modId === wanted.id &&
      load.fileId === wanted.file &&
      (isOpen(load) || load.state === 'finished'),
  )

export type Mod = Member & {
  at: number
  /** `failed` and `yours` need the person. The others are done, left out, or go on alone. */
  is: 'left' | 'done' | 'busy' | 'loads' | 'waits' | 'failed' | 'yours'
  error?: string
}
/** The mods of a collection, and how far each one is. */
export function modsOf(own: Own, members: Member[], loads: Load[] | undefined): Mod[] {
  const { run, here } = own
  const done = new Set(run?.done)
  const busy = new Set(run?.busy)
  const errors = new Map(run?.errors)
  const started = isLive(own) || !here!.profiles.length
  const files = new Map(loads?.map((load) => [`${load.modId}-${load.fileId}`, load]))
  return members.map((mod, at) => {
    const { state, wanted } = mod
    const file = wantedOf(mod)
    const load = loadOf(
      [files.get(`${file?.id}-${file?.file}`)].filter((l) => !!l),
      file,
    )
    const error = errors.get(at)
    const is = !wanted
      ? 'left'
      : state === 'installed' || done.has(at)
        ? 'done'
        : busy.has(at)
          ? 'busy'
          : error
            ? 'failed'
            : state === 'missing' && !file
              ? 'yours'
              : load && load.state !== 'failed'
                ? 'loads'
                : started
                  ? 'waits'
                  : 'failed'
    return { ...mod, at, is, error }
  })
}

/** A mod of a revision that is about to be installed. */
export type Part = {
  name: string
  version: string
  optional: boolean
  /** Whether the person wants it. */
  on: boolean
  file: number | null
  page: number | null
  /** How a plan names it to leave it out. */
  left: Left
  /** Whether it has to be downloaded from Nexus Mods. */
  loads: boolean
}
/** What there is to choose before an installation. */
export type Choice = Pick<Plan, 'collection' | 'slug' | 'revision' | 'name'> & {
  /** Zero if that is not known. */
  bytes: number
  versions: string[]
  mods: Part[]
  /** What profiles have of it now, for an update. */
  old?: Part[]
}
const partsOf = (mods: Member[]): Part[] =>
  mods.map(({ name, version, optional, wanted, origin, state }, left) => ({
    ...{ name, version, optional, left, on: wanted },
    file: origin.type === 'nexus' ? origin.fileId : null,
    page: origin.type === 'nexus' ? origin.modId : null,
    loads: origin.type === 'nexus' && state === 'missing',
  }))
/** Finds each of these mods in an older revision. The rest of that one is not in here any more. */
function matched(old: Part[], next: Part[]) {
  const rest = new Set(old)
  const pairs = new Map<Part, Part>()
  const signs = [
    (part: Part) => part.file,
    (part: Part) => part.page,
    (part: Part) => part.name.toLowerCase(),
  ]
  for (const sign of signs) {
    const known = new Map<unknown, Part[]>()
    for (const part of rest) known.set(sign(part), [...(known.get(sign(part)) ?? []), part])
    known.delete(null)
    for (const part of next) {
      const own = pairs.has(part) ? undefined : known.get(sign(part))?.shift()
      if (!own) continue
      pairs.set(part, own)
      rest.delete(own)
    }
  }
  return { pairs, rest: [...rest] }
}
/** What an update changes, in a few lines. */
export function compared(old: Part[], next: Part[]) {
  const { pairs, rest } = matched(old, next)
  const both = [...pairs]
  const names = (list: Part[]) => list.map(({ name }) => name)
  const files = both.filter(([now, was]) => now.version === was.version && now.file !== was.file)
  return [
    { label: 'Added', names: names(next.filter((part) => !pairs.has(part) && !part.optional)) },
    { label: 'Removed', names: names(rest.filter((part) => part.on)) },
    {
      label: 'Versions',
      names: both
        .filter(([now, was]) => now.version !== was.version)
        .map(([now, was]) => `${now.name} ${was.version} → ${now.version}`),
    },
    { label: 'New files', names: names(files.map(([now]) => now)) },
  ].filter(({ names }) => names.length)
}

/** What the dialog of an installation is about. */
export type Asked = { name: string } & (
  | { slug: string; revision: number | null; own?: Own }
  /** For one that is in the library. */
  | { slug?: undefined; own: Own }
)
/** A button, and what it does. */
export type Step = { label: string; title?: string; off?: string; go: () => void }
export type Shelf = ReturnType<typeof useCollections>
/** The mods that leave a profile with a collection, and how many another collection has too. */
export type Leaving = { go: Set<string | undefined>; stay: number }
const FRESH = 10 * 60 * 1000

/** The collections in the library. Their installation goes on while other pages are open. */
export function useCollections({
  desk,
  api,
  library,
  nexus,
  page,
  go,
  data,
  save,
  load,
  refresh,
  open,
  show,
}: {
  desk: Desk | undefined
  api: CollectionsApi | undefined
  library: LibraryApi | undefined
  nexus: Nexus
  page: Page
  go: (page: Page, item?: string) => void
  /** Whenever it is loaded again, the collections can be others too. */
  data: Workspace | undefined
  save: () => Promise<unknown>
  /** Takes what the library made of the profiles. */
  load: (workspace: Workspace) => void
  refresh: () => Promise<unknown>
  /** Opens a profile. */
  open: (id: string) => Promise<unknown>
  /** Shows a note, or takes the last one away. */
  show: (note: Note | null) => void
}) {
  /** Undefined until the first answer. */
  const [found, setFound] = useState<{ all: Collection[]; plans: Install[] }>()
  const [runs, setRuns] = useState<RunState[]>([])
  const [failed, setFailed] = useState('')
  const [tries, setTries] = useState(0)
  /** The mods of those that somebody looks at, or that are not complete. */
  const [members, setMembers] = useState(new Map<string, Member[]>())
  const [chosen, choose] = useState<string>()
  const [asked, ask] = useState<Asked>()
  /** A file that the person chose, on its way into the library. */
  const [work, setWork] = useState<{ name: string; part: number; stopping?: boolean }>()
  /** The newest revisions on Nexus Mods. */
  const [newest, setNewest] = useState(new Map<string, SetDetails>())
  /** The installation whose pages open for a free account once its mods are known. */
  const [opening, setOpening] = useState<number>()
  /** The mods whose page was opened, so that a file is next. */
  const [opened, setOpened] = useState(new Set<string>())
  const token = useRef<number>(undefined)
  const turn = useRef(0)
  const ready = !!desk && !!api && !!library
  const running = runs.some(({ mode }) => mode === 'running' || mode === 'settled')
  // Once at the start, to find what an earlier session did not finish.
  const watching = page === 'collections' || page === 'browse' || running || !found

  const read = useCallback(async () => {
    const own = ++turn.current
    const all = await desk!.ask('collections')
    const plans = await desk!.ask('collectionInstalls')
    if (own === turn.current) {
      setFound({ all, plans })
      setFailed('')
    }
    return shelved(all, plans, [])
  }, [desk])
  useEffect(() => {
    if (ready && watching && data) read().catch((err) => setFailed(failure(err).message))
  }, [ready, watching, data, tries, read])
  const list = useMemo(() => found && shelved(found.all, found.plans, runs), [found, runs])
  /** The one whose page is open. */
  const at = list?.find(({ key }) => key === chosen)
  const needed = list
    ?.filter(({ here }) => here)
    .filter((own) => own === at || isLive(own) || own.here!.installed < own.here!.wanted)
    .map(({ here }) => here!.id)
    .join()
  useEffect(() => {
    if (!needed) return
    let wanted = true
    void (async () => {
      for (const id of needed.split(',')) {
        const mods = await desk!.ask('collection', { id })
        if (!wanted) return
        setMembers((old) => new Map(old).set(id, mods))
      }
    })().catch((err) => wanted && setFailed(failure(err).message))
    return () => {
      wanted = false
    }
  }, [desk, needed, found])
  const mods = useMemo(
    () =>
      new Map(
        list?.flatMap((own) => {
          const mods = members.get(own.here?.id ?? '')
          return mods ? [[own.key, modsOf(own, mods, nexus.loads)] as const] : []
        }),
      ),
    [list, members, nexus.loads],
  )

  const wrong = (title: string) => (err: unknown) =>
    show({ kind: 'cross', title, text: failure(err).message })

  useEffect(() => {
    if (!api) return
    const sub = api.runs(setRuns)
    api.run({ type: 'status' }).then(setRuns, () => undefined)
    return () => void sub.then((stop) => stop())
  }, [api])
  const before = useRef(runs)
  const ending = useRef(new Set<number>())
  /** Mods are on their way into profiles. A change of their rows now would not know of these. */
  const settling = useRef<Promise<unknown>>(undefined)
  useEffect(() => {
    const past = before.current
    before.current = runs
    const works = (run: RunState | undefined) =>
      !!run && (run.mode === 'running' || run.busy.length > 0)
    const now = (id: number) => runs.find((run) => run.id === id)
    // The library has more mods than before.
    if (past.some((run) => works(run) && !works(now(run.id)) && now(run.id)?.mode !== 'settled'))
      void refresh().catch(() => undefined)
    for (const { id, mode, problem } of runs) {
      if (mode === 'settled' && !ending.current.has(id))
        settling.current = Promise.all([settling.current, end(id)])
      const was = past.find((run) => run.id === id)?.mode
      if (mode === 'paused' && was === 'running') halt(list?.find(({ plan }) => plan?.id === id))
      if (problem && !past.find((run) => run.id === id)?.problem && page !== 'collections') {
        const own = list?.find(({ plan }) => plan?.id === id)
        const text = problem.message
        show({ kind: 'cross', title: 'Can’t go on with ' + own?.name, text, actions: shows(own) })
      }
    }
  }, [runs])
  const shows = (own: Own | undefined) => [
    {
      label: 'Show',
      go: () => {
        show(null)
        choose(own?.key)
        go('collections')
      },
    },
  ]
  /** Everything that can be installed is. Now it goes into the profile. */
  async function end(id: number) {
    ending.current.add(id)
    try {
      await save()
      const workspace = await api!.finish(id)
      load(workspace)
      setRuns(await api!.run({ type: 'status' }))
      const own = (await read()).find(({ plan }) => plan?.id === id)
      if (!own?.here) return
      const { wanted, installed, profiles } = own.here
      const names = workspace.profiles.filter((p) => profiles.includes(p.id)).map((p) => p.name)
      if (installed < wanted)
        show({
          kind: 'warning',
          title: `${own.name}: ${lacking(wanted - installed)}`,
          text: 'Everything else is installed.',
          actions: shows(own),
        })
      else
        show({
          ...{
            kind: 'check',
            title: own.name + ' is ready',
            text: `Its mods are in ${listed(names)}.`,
          },
          actions: [{ label: 'Open profile', go: () => void open(profiles[0]) }],
        })
    } catch (err) {
      wrong('Can’t finish the installation')(err)
      // It waits for the person to go on.
      await api!.run({ type: 'pause', id }).then(setRuns, () => undefined)
    } finally {
      ending.current.delete(id)
    }
  }

  // Notes about each of a hundred downloads would be too many.
  const files = new Set(
    list?.filter(isLive).flatMap(({ key }) =>
      (mods.get(key) ?? []).map(({ origin }) => {
        return origin.type === 'nexus' ? `${origin.modId}-${origin.fileId}` : ''
      }),
    ),
  )
  const unread = !list || list.some((own) => isLive(own) && !mods.has(own.key))
  /** The page of the collection that was started last. Its file can come before `runs` has it. */
  const begun = useRef<string>(undefined)
  nexus.quiet.current = (load) =>
    load.collection?.slug.toLowerCase() === (begun.current ?? '') ||
    (running && (!!load.collection || unread || files.has(`${load.modId}-${load.fileId}`)))

  useEffect(() => {
    if (!library) return
    const sub = library.progress(({ token: own, progress: { done, total } }) => {
      if (own === token.current) setWork((now) => now && { ...now, part: total ? done / total : 0 })
    })
    return () => void sub.then((stop) => stop())
  }, [library])

  const kept = useRef(new Map<string, { at: number; details: SetDetails }>())
  const details = useCallback(
    async (slug: string, revision: number | null) => {
      const key = [slug, revision].join()
      const known = kept.current.get(key)
      if (known && Date.now() - known.at < FRESH) return known.details
      const details = await api!.details(slug, revision)
      kept.current.set(key, { at: Date.now(), details })
      return details
    },
    [api],
  )
  const slugs = list?.flatMap(({ slug }) => slug ?? []).join()
  useEffect(() => {
    if (page !== 'collections' || !slugs) return
    for (const slug of slugs.split(','))
      // Without an answer, the page only does not say whether there is a newer one.
      details(slug, null).then(
        (details) => setNewest((old) => new Map(old).set(slug, details)),
        () => undefined,
      )
  }, [page, slugs, details])

  const free = !!nexus.account && !nexus.account.premium
  const waits = (mod: Mod | undefined) =>
    mod?.is === 'waits' && !loadOf(nexus.loads, wantedOf(mod)) ? wantedOf(mod) : undefined
  /** Opens the first page that is left. `nexus.walk` leads through the others. */
  const pages = ({ plan }: Own) => setOpening(plan!.id)
  useEffect(() => {
    const own = opening !== undefined && list?.find(({ plan }) => plan?.id === opening)
    const all = own && mods.get(own.key)
    if (!all) return
    setOpening(undefined)
    if (own.run && own.run.mode !== 'running') return
    void nexus.getAll(all.flatMap((mod) => waits(mod) ?? []))
  }, [opening, list, mods])
  /** Whether the page that is open belongs to one of its mods. */
  const walks = (own: Own) => {
    const file = nexus.walk?.files[nexus.walk.at]
    return !!file && !!mods.get(own.key)?.some((mod) => wantedOf(mod)?.file === file.file)
  }
  /** shortcut: this also ends the pages of other mods, until somebody needs both at once. */
  const halt = (own: Own | undefined) => own && walks(own) && nexus.walk!.stop()

  async function act(action: RunAction) {
    try {
      setRuns(await api!.run(action))
      await read()
    } catch (err) {
      const verb = action.type === 'continue' ? 'resume' : action.type
      wrong(action.type === 'choose' ? 'Not saved' : `Can’t ${verb} the installation`)(err)
    }
  }
  /** Goes on with all of it, or tries one mod again. */
  async function resume(own: Own, mod?: Mod) {
    const position = mod?.at ?? null
    if (own.plan) await act({ type: 'continue', id: own.plan.id, position })
    else await begin(own, members.get(own.here!.id)!)
    const wanted = mod && wantedOf(mod)
    if (free && wanted && !loadOf(nexus.loads, wanted)) await nexus.getAll([wanted])
    if (free && !mod && own.plan && nexus.arrives) pages(own)
  }
  /** For one that is in profiles since before there were plans. */
  const begin = ({ here, slug, revision, name }: Own, mods: Member[]) =>
    act({
      type: 'start',
      plan: {
        ...{ collection: here!.id, slug, revision, name, profile: null, newProfile: null },
        without: mods.flatMap(({ wanted }, at) => (wanted ? [] : at)),
      },
    })
  /** The library has another version for a mod now. */
  const changed = (own: Own, mod: Mod) =>
    own.plan || own.here!.profiles.length ? resume(own, { ...mod, state: 'installed' }) : read()

  /** Installs a mod from a file that the person chooses. */
  async function file(own: Own, mod: Mod) {
    try {
      const [offer] = await library!.choose()
      if (!offer || token.current !== undefined) return
      token.current = offer.token
      setWork({ name: mod.name, part: 0 })
      await api!.install(own.here!.id, mod.at, offer.token)
      await changed(own, mod)
    } catch (err) {
      if (failure(err).code !== 'CANCELLED') wrong('Can’t install ' + mod.name)(err)
    }
    token.current = undefined
    setWork(undefined)
  }
  const needs = (own: Own) =>
    mods.get(own.key)?.filter(({ is }) => is === 'failed' || is === 'yours') ?? []
  /** How many pages a free account still has to open. */
  const left = (own: Own) => mods.get(own.key)?.filter((mod) => waits(mod)).length ?? 0
  const newer = ({ slug, revision }: Own) => {
    const there = newest.get(slug ?? '')
    return revision && (there?.set.revision ?? 0) > revision ? there : undefined
  }
  /** What solves the problem of one mod. */
  function step(own: Own, mod: Mod): Step {
    if (mod.is === 'failed')
      return { label: mod.error ? 'Try again' : 'Install', go: () => void resume(own, mod) }
    const key = own.here!.id + ' ' + mod.at
    if (mod.origin.type === 'page' && !opened.has(key))
      return {
        label: 'Open site',
        go: () =>
          void api!.open({ type: 'mod', id: own.here!.id, position: mod.at }).then(() => {
            setOpened((old) => new Set(old).add(key))
          }, wrong('Can’t open this page')),
      }
    return {
      label: 'Choose file',
      title: 'Choose the file that you downloaded',
      off: work && 'Wait for the other file',
      go: () => void file(own, mod),
    }
  }

  return {
    ready,
    list,
    /** How many installations wait for the person to go on. */
    halted:
      list?.filter((own) => isLive(own) && (own.run?.mode ?? 'paused') === 'paused').length ?? 0,
    failed,
    again: () => setTries((n) => n + 1),
    at,
    choose,
    mods: (own: Own) => mods.get(own.key),
    needs,
    left,
    free,
    newer,
    /** What Nexus Mods says about it, as far as that is known. */
    about: ({ slug }: Own) => newest.get(slug ?? '')?.set,
    step,
    asked,
    ask,
    details,
    resume,
    changed,
    file,
    work,
    /** Whether mods go into the library. A free account can wait for hours in between. */
    installing: runs.some(({ mode, busy }) => mode === 'settled' || busy.length > 0),
    settling,
    /** What is next for all of it. */
    next(own: Own): Step {
      const { plan, run, here, name, slug } = own
      if (plan && isLive(own)) {
        const { id } = plan
        if (run?.mode === 'running' && free && left(own) && !walks(own))
          return {
            label: 'Open next page',
            off: nexus.arrives ? undefined : 'Links of Nexus Mods do not open in Atrium',
            go: () => pages(own),
          }
        if (run?.mode === 'running')
          return { label: 'Pause', go: () => void act({ type: 'pause', id }) }
        if (run?.mode === 'settled')
          return { label: 'Pause', off: 'It is almost done', go: () => undefined }
        if (run?.problem?.code === 'NO_KEY' && !nexus.account)
          return { label: 'Open Settings', go: () => go('settings', 'Downloads') }
        return { label: 'Resume', go: () => void resume(own) }
      }
      if (!here!.profiles.length) return { label: 'Install', go: () => ask({ name, own }) }
      const open_ = needs(own)
      const failed = open_.filter(({ is }) => is === 'failed')
      if (failed.length > 1)
        return {
          ...step(own, failed.find(({ error }) => error) ?? failed[0]),
          go: () => void resume(own),
        }
      if (open_.length) return step(own, open_[0])
      const there = newer(own)
      if (there)
        return {
          label: 'Update',
          go: () => ask({ name, own, slug: slug!, revision: there.set.revision }),
        }
      return { label: 'Open profile', go: () => void open(here!.profiles[0]) }
    },
    /** How it is, in a few words. */
    state(own: Own) {
      const { plan, run, here, old } = own
      const far = here
        ? `, ${(run?.done.length ?? here.installed).toLocaleString('en-US')} of ${here.wanted.toLocaleString('en-US')}`
        : ''
      if (plan && isLive(own))
        return run?.mode === 'running'
          ? (old ? 'Updating' : 'Installing') + far
          : run?.mode === 'settled'
            ? 'Almost done'
            : (run?.problem ? 'Stopped' : 'Paused') + far
      if (!here!.profiles.length) return 'Not in a profile'
      if (here!.installed < here!.wanted) return lacking(here!.wanted - here!.installed)
      return newer(own) ? 'Update available' : 'Ready'
    },
    /** What there is to choose before an installation. */
    async choice({ name, slug, own, ...more }: Asked): Promise<Choice> {
      const here = own?.here
      const old = here && partsOf(await desk!.ask('collection', { id: here.id }))
      if (!slug) {
        const { revision } = own!
        return {
          ...{ collection: here!.id, slug: own!.slug, revision, name, bytes: 0 },
          ...{ versions: here!.info.gameVersions, mods: old! },
        }
      }
      const { set, mods } = await details(slug, 'revision' in more ? more.revision : null)
      if (!set.revision) throw Error('This collection has nothing to install yet.')
      const next = mods.map(({ name, version, optional, modId, fileId }): Part => {
        const left = { file: fileId, name }
        const loads = fileId !== null
        return { name, version, optional, on: !optional, file: fileId, page: modId, left, loads }
      })
      const { pairs } = matched(old ?? [], next)
      return {
        ...{ collection: null, slug, revision: set.revision, name: set.name, bytes: set.bytes },
        ...{ versions: set.versions, old },
        // An update leaves out what the person left out before.
        mods: next.map((part) => ({ ...part, on: part.on || !!pairs.get(part)?.on })),
      }
    },
    /** Starts an installation. All else happens by itself. */
    async start(plan: Plan) {
      begun.current = plan.slug?.toLowerCase()
      setRuns(await api!.run({ type: 'start', plan }))
      const own = (await read()).find(({ plan: own, slug, revision }) =>
        plan.collection
          ? own?.collection === plan.collection
          : own && slug?.toLowerCase() === plan.slug!.toLowerCase() && revision === plan.revision,
      )
      // Every page of a mod is a step there.
      if (free || page === 'collections') choose(own?.key)
      if (free && own?.plan && nexus.arrives) pages(own)
      if (page === 'collections') return
      if (free) return go('collections')
      const text = 'It goes on while you do something else.'
      show({ kind: 'check', title: 'Installing ' + plan.name, text, actions: shows(own) })
    },
    /** Leaves out a mod, or takes it back. */
    async want(own: Own, { at }: Mod, wanted: boolean) {
      const mods = members.get(own.here!.id)!
      if (own.plan) await act({ type: 'choose', id: own.plan.id, position: at, wanted })
      else
        await begin(
          own,
          mods.map((mod, i) => (i === at ? { ...mod, wanted } : mod)),
        )
    },
    /** The mods that only this collection brings to a profile, and how many another one has too. */
    async leaving(
      own: Own,
      { id, rows }: Profile,
      variants: Map<string, Variant>,
    ): Promise<Leaving> {
      const families = async ({ here }: Own) => {
        const mods = await desk!.ask('collection', { id: here!.id })
        // One that the person left out can still be there, but then the collection did not bring it.
        const own = mods.filter(({ wanted }) => wanted)
        return own.flatMap(({ versions }) => versions.map((id) => variants.get(id)?.modId))
      }
      const mine = new Set(await families(own))
      const others = new Set<string | undefined>()
      for (const other of list!)
        if (other.key !== own.key && other.here?.profiles.includes(id))
          for (const family of await families(other)) others.add(family)
      const all = rows
        .map(({ variantId }) => variants.get(variantId)?.modId)
        .filter((family) => mine.has(family))
      const go = all.filter((family) => !others.has(family))
      return { go: new Set(go), stay: all.length - go.length }
    },
    /**
     * Ends an installation, or takes the collection out of a profile. It leaves the library with the
     * last one that has it. The mods stay there.
     */
    async remove(own: Own, profile?: string) {
      const { plan, here } = own
      halt(own)
      // Another profile still needs to know what the person left out.
      const stays = profile !== undefined && here!.profiles.some((id) => id !== profile)
      if (plan && !stays) setRuns(await api!.run({ type: 'cancel', id: plan.id }))
      if (here && !(isLive(own) && here.profiles.length))
        await desk!.ask('removeCollection', { id: here.id, profile: profile ?? null })
      const all = await read()
      // Or its page would open by itself once somebody installs it again.
      if (!all.some(({ key }) => key === own.key)) choose(undefined)
    },
    /** A collection arrived that somebody downloaded on the website. */
    async arrived(id: string) {
      const own = (await read()).find(({ here }) => here?.id === id)
      if (!own || own.plan) return
      show({
        ...{ kind: 'check', title: own.name + ' is here' },
        text: count(own.here!.mods, 'mod') + ' to install.',
        actions: [
          {
            label: 'Install',
            go: () => {
              show(null)
              ask({ name: own.name, own })
            },
          },
        ],
      })
    },
    stop() {
      setWork((now) => now && { ...now, stopping: true })
      if (token.current !== undefined) void library!.cancel(token.current)
    },
    /** Adds collections. Answers with the files that are ordinary mods. */
    async add(offers: Offer[]): Promise<{ mods: Offer[]; error: string }> {
      if (token.current !== undefined) return { mods: [], error: 'Wait for the other file.' }
      const mods: Offer[] = []
      let error = ''
      let last: string | undefined
      for (const offer of offers) {
        token.current = offer.token
        setWork({ name: offer.filename, part: 0 })
        try {
          last = (await api!.add(offer.token)).id
        } catch (err) {
          const { code, message } = failure(err)
          if (code === 'CANCELLED') break
          error = message
          if (code !== 'NOT_COLLECTION') break
          mods.push(offer)
        }
      }
      token.current = undefined
      setWork(undefined)
      const own = last && (await read()).find(({ here }) => here?.id === last)
      if (own) {
        choose(own.key)
        if (!error) ask({ name: own.name, own })
      }
      return { mods, error }
    },
  }
}
const lacking = (n: number) => count(n, 'mod needs you', 'mods need you')
