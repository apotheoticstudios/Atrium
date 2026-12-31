import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type {
  Account,
  Load,
  Loads,
  NexusAction,
  NexusApi,
  NexusDetails,
  NewerFile,
  NexusFile,
  NexusState,
  Outcome,
  Source,
} from '../nexus'
import type { Fits } from '../problems'
import type { Metadata, Offer, Variant } from '../types'
import { adviceOf, choicesOf, type Choice, type Option, type Taste } from './advice'
import { failure } from './failure'
import { fitting, inferMetadata, isFile, nexusId, older } from './format'
import type { Note } from './Notice'
import type { Page } from './Sidebar'
import { fitOf, hasBees, instead, isLoader, isMain, lacks, loaderOf, pick } from './skyrim'
import { count, list } from './words'
import { read, useKept } from '../kept'
import type { Sites } from '../sites'

/** A file of a mod on Nexus Mods. */
export type Wanted = {
  id: number
  file: number
  /** How the library should list it. */
  about: Partial<Metadata>
  /** The mod in the library that it is a version of. */
  as?: string
}

const FRESH = 10 * 60 * 1000
/** Keeps what Nexus Mods said about a mod for a while, so that Atrium does not ask again. */
function remember(api: NexusApi) {
  const kept = new Map<number, { at: number; details: NexusDetails }>()
  const known = (id: number) => {
    const own = kept.get(id)
    return own && Date.now() - own.at < FRESH ? own.details : undefined
  }
  const asked = new Map<number, Promise<NexusDetails>>()
  async function details(id: number) {
    const own = known(id) ?? asked.get(id)
    if (own) return own
    const next = api.details(id).finally(() => asked.delete(id))
    asked.set(id, next)
    const details = await next
    kept.set(id, { at: Date.now(), details })
    return details
  }
  return { ...api, known, details }
}
export type NexusCache = ReturnType<typeof remember>

const pagesOf = (needs: NexusDetails['needs']) => {
  const own = needs.filter((need) => !need.optional && need.choice == null)
  const here = own.filter((need) => need.gameId === '1704' && Number(need.modId) > 0)
  return [...new Set(here.map((need) => Number(need.modId)))]
}
/** What everybody needs who installs a mod. Others are for another game, or not on Nexus Mods. */
export const required = ({ needs }: NexusDetails) => pagesOf(needs.filter((need) => !need.check))
/** What is listed there without a clear word on who needs it. */
const unclear = ({ needs }: NexusDetails) => pagesOf(needs.filter((need) => need.check))
/** SKSE on Nexus Mods. It is in the game folder and usually no mod. */
export const SKSE = 30379
/** Backported Extended ESL Support, which newer versions of Skyrim have themselves. */
const BEES = 106441
/** Atrium asks before it installs more than these with a mod. */
const MANY = 10

/** Why Atrium cannot import a file. */
export function unfit(file: NexusFile) {
  const own = file.filename.match(/\.(\w{1,5})$/)?.[1].toLowerCase()
  // Nexus Mods does not list the kind of some files. The download has it, and the import checks it.
  if (!own) return undefined
  // The same ones as `ARCHIVES` in the backend.
  return ['zip', '7z', 'rar', 'exe'].includes(own)
    ? undefined
    : `Atrium cannot import ${own} files.`
}

/** How the library should list a file. Without one, only what is true for all files of the mod. */
export function aboutFile({ mod, files }: NexusDetails, file?: NexusFile): Partial<Metadata> {
  return fitting({
    // Patches and the like would otherwise all have the name of the mod.
    name: file && isMain(file, files) ? mod.name : file?.name,
    version: file?.version,
    author: mod.author,
    category: mod.modCategory?.name,
  })
}
/** Adds the pages that are known without a file, which the library's list leaves out. */
export function withPages(variants: Variant[], sources: Source[] | undefined): Variant[] {
  const pages = new Map(sources?.map((source) => [source.variantId, source]))
  return variants.map((v) => {
    const page = pages.get(v.id)
    if (!page || !v.archive || v.archive.nexus) return v
    return { ...v, archive: { ...v.archive, nexus: { modId: page.modId, fileId: page.fileId } } }
  })
}

type Runtime = string | null | undefined
export type Newer = NewerFile & { page: number }
/** The newest update that is not for another Skyrim. `own` is the file that it would replace. */
export function newerOf(outcome: Outcome | null, runtime: Runtime, own?: Variant['archive']) {
  if (outcome?.type !== 'newer') return undefined
  const all = [outcome, ...(outcome.before ?? [])]
  const files = all.map((file) => ({
    file,
    name: file.name,
    description: file.about ?? null,
    version: file.version,
    date: file.uploaded,
  }))
  // The file for the other edition is no update of this one.
  const known = own
    ? [...files, { name: inferMetadata(own.filename).name, description: null }]
    : files
  return files.find((one) => fitOf(one, known, runtime))?.file
}
/** The files that replace the newest version of a mod, by its `modId`. That one comes first. */
export function updatesOf(variants: Variant[], sources: Source[] | undefined, runtime?: Runtime) {
  const found = new Map<string, Newer>()
  if (!sources?.length) return found
  const looked = new Map(sources.map((source) => [source.variantId, source]))
  const files = new Set(variants.map((v) => v.archive?.nexus?.fileId))
  const seen = new Set<string>()
  for (const { id, modId, archive } of variants) {
    if (seen.has(modId)) continue
    seen.add(modId)
    const source = looked.get(id)
    // It can be here already, under a version that does not look newer.
    const newer = source && newerOf(source.outcome, runtime, archive)
    if (newer && !files.has(newer.fileId)) found.set(modId, { ...newer, page: source.modId })
  }
  return found
}

export const going = (load: Load) => ['waiting', 'running', 'paused'].includes(load.state)
/** Whether a download still needs something before its file is here. */
export const isOpen = (load: Load) => going(load) || load.state === 'failed'
/** Whether it only is in the list for what it was. */
const isPast = ({ state }: Load) => state === 'cancelled' || state === 'imported'
export const SIGN_IN = 'Sign in to Nexus Mods in Settings first'

export type Nexus = ReturnType<typeof useNexus>

/** What cannot be done, for the card that says why. */
const CANNOT: Partial<Record<NexusAction['type'], string>> = {
  pause: 'pause this download',
  resume: 'resume this download',
  remove: 'remove this download',
  pauseAll: 'pause the downloads',
  clear: 'clear the list',
  offer: 'install this',
  importAll: 'install the downloads',
  openFolder: 'open the folder',
  openPage: 'open this page',
  handleLinks: 'change Nexus links',
}
/** The account and the downloads, which both go on while other pages are open. */
export function useNexus(
  desktop: NexusApi | undefined,
  /** Shows a note, or takes the last one away. */
  show: (note: Note | null) => void,
  go: (page: Page, item?: string) => void,
  own: {
    variants: Variant[] | undefined
    /** The downloads that are on their way into the library, by their ID. */
    installing: ReadonlySet<string>
    /** Whether the game folder has SKSE. */
    skse: boolean
    /** The version of Skyrim, such as 1.6.1170. */
    runtime: Runtime
    /** The versions that are on in the open profile, and the bodies among them. */
    on: ReadonlySet<string>
    bodies: ReadonlySet<Fits>
    /** Turns on what the library has of these pages, and one version of each of the others. */
    use: (pages: number[], versions?: Variant[][]) => void
    sites: Sites
  },
) {
  const api = useMemo(() => desktop && remember(desktop), [desktop])
  /** Whether mods with adult content show up. */
  const [adult, setAdult] = useKept('adult', true)
  /** Null if nobody is signed in, and undefined while that is not known. */
  const [account, setAccount] = useState<Account | null>()
  const [problem, setProblem] = useState('')
  /** Undefined until the first answer. */
  const [loads, setLoads] = useState<Load[]>()
  const [lost, setLost] = useState('')
  const [links, setLinks] = useState<boolean | null>(null)
  const [sources, setSources] = useState<Source[]>()
  const [checking, setChecking] = useState<{ done: number; total: number; stopping?: boolean }>()
  const [failed, setFailed] = useState<{ id: number; message: string }>()
  /** Files that a free account can only start on the website, one page after another. */
  type Pages = {
    files: Wanted[]
    at: number
    before?: number | null
    /** The user wants the pages in the browser instead of a window of Atrium. */
    browser?: boolean
  }
  const [walk, setWalk] = useState<Pages>()
  /** The newest one. Another installation can have changed it since the last draw. */
  const walking = useRef<Pages>(undefined)
  const lead = (next: Pages | undefined) => {
    walking.current = next
    setWalk(next)
  }
  /** Mods that Atrium is about to download, by their page. */
  const [starting, setStarting] = useState<ReadonlySet<number>>(new Set())
  /** The mods of which somebody has to choose a file, one after another. */
  const [choosing, setChoosing] = useState<number[]>([])
  const [atOnce, setAtOnce] = useState<number>()
  /** What the person picked where one of several is enough, by the mod that needs it. */
  const [picks, setPicks] = useState<Record<string, number>>({})
  /** The mods that the user follows, once something asked for them. */
  const [tracked, setTracked] = useState<Set<number>>()
  /** Nexus Mods only tells about one mod at a time, so this is what was endorsed here. */
  const [endorsed, setEndorsed] = useKept<number[]>('endorsed', [])
  /** When a file was the right one for a Skyrim, though its page has a newer number. */
  const [right, setRight] = useKept<Record<string, number>>('right', {})
  function settle({ mod }: NexusDetails, { fileId, version }: NexusFile) {
    if (older(version ?? '', mod.version ?? ''))
      setRight({ ...read('right', right), [`${mod.modId}-${fileId}`]: Date.now() })
  }
  /** What the files were chosen for, by the ID of their download. */
  const wanted = useRef(new Map<string, Wanted>())
  const last = useRef<Loads>(undefined)
  /** Downloads that something else tells about. */
  const quiet = useRef((_: Load): boolean => false)
  const showing = useRef({ show, go, own })
  showing.current = { show, go, own }

  const check = useCallback(async () => {
    setProblem('')
    try {
      setAccount(await api?.account())
    } catch (err) {
      setProblem(failure(err).message)
    }
  }, [api])
  useEffect(() => void check(), [check])

  const timers = useRef(new Set<ReturnType<typeof setTimeout>>())
  const hear = useCallback((next: Loads) => {
    const before = last.current
    last.current = next
    setLoads(next.downloads)
    const { show, go } = showing.current
    const { problem } = next
    // Every message has the last problem. If a link fails again, nothing else is new in it.
    if (problem && (problem.message !== before?.problem?.message || look(before) === look(next)))
      show({ kind: 'cross', title: 'Can’t download this', text: problem.message })
    if (!before) return
    const known = before.downloads.filter((load) => !isPast(load))
    const old = new Map(known.map((load) => [load.id, load.state]))
    const news = next.downloads.filter((load) => {
      const { id, state } = load
      if (quiet.current(load)) return false
      if (state === 'failed') return old.has(id) && old.get(id) !== state
      return !isPast(load) && !old.has(id) && !wanted.current.has(id)
    })
    if (!news.length) return
    // Whatever shows a download says these things already, once it is drawn.
    const timer = setTimeout(() => {
      timers.current.delete(timer)
      for (const load of news) {
        const spots = [...document.querySelectorAll(`[data-load="${CSS.escape(load.id)}"]`)]
        // The window of a site hides them.
        const hidden = load.site && load.state === 'failed'
        if (!hidden && spots.some((spot) => !spot.closest('[hidden]'))) continue
        const name = nameOf(load, wanted.current)
        const actions = [{ label: 'Show downloads', go: () => go('downloads') }]
        if (load.state === 'failed')
          show({
            kind: 'cross',
            title: 'Can’t download ' + name,
            text: load.error!.message,
            actions,
          })
        else show({ kind: 'check', title: 'Downloading', text: name, actions })
      }
    }, 50)
    timers.current.add(timer)
  }, [])
  useEffect(() => {
    const all = timers.current
    return () => all.forEach((timer) => clearTimeout(timer))
  }, [])
  const take = useCallback((state: NexusState) => {
    if (state.sources) setSources(state.sources)
    setLinks(state.handlesLinks)
    setAtOnce(state.atOnce)
    return state.sources
  }, [])
  const start = useCallback(async () => {
    setLost('')
    try {
      const state = await api?.act({ type: 'status' })
      if (!state) return
      take(state)
      if (!last.current) hear(state)
    } catch (err) {
      setLost(failure(err).message)
    }
  }, [api, take, hear])
  useEffect(() => {
    if (!api) return
    const subs = [
      api.loads(hear),
      api.work(({ id, done, total }) => {
        if (id === null) setChecking((now) => now && { ...now, done, total })
      }),
    ]
    return () => subs.forEach((sub) => void sub.then((stop) => stop()))
  }, [api, hear])
  // Only the desktop knows the pages of some new versions.
  useEffect(() => void start(), [start, own.variants?.length])

  /** The version in the library that a download is an update of. */
  function replaces(load: Load, variants: Variant[]) {
    const own = wanted.current.get(load.id)?.as
    if (own) return variants.find((v) => v.modId === own)
    const old = sources?.find(
      ({ outcome }) => outcome?.type === 'newer' && outcome.fileId === load.fileId,
    )
    return variants.find((v) => v.id === old?.variantId)
  }
  /** For what changes the pages that the library knows. */
  async function learn(action: NexusAction) {
    return take(await api!.act(action)) ?? take(await api!.act({ type: 'status' }))
  }
  /** Downloads files, or opens the pages where a free account has to start that. */
  async function download(files: Wanted[]) {
    const pages: Wanted[] = []
    for (const own of files) {
      const { id: modId, file: fileId } = own
      const load = last.current?.downloads.find((l) => l.modId === modId && l.fileId === fileId)
      wanted.current.set(`${modId}-${fileId}`, own)
      if (load && ['waiting', 'running'].includes(load.state)) continue
      // What is here already needs no page any more.
      if ((account !== null && account?.premium !== false) || load?.state === 'finished')
        await api!.act({ type: 'download', modId, fileId })
      else pages.push(own)
    }
    if (pages.length) await queue(pages)
  }
  /** Opens these pages before the ones that are left. */
  async function queue(pages: Wanted[]) {
    // The pages from before come after these.
    const rest = walking.current?.files.slice(walking.current.at) ?? []
    const isNew = (old: Wanted) => !pages.some((p) => p.id === old.id && p.file === old.file)
    await step([...pages, ...rest.filter(isNew)], 0, walking.current?.browser)
  }
  /** A free account begins its downloads in a window of Atrium, which every account can have. */
  const windowed = account?.premium === false && !!own.sites.api
  const close = () => {
    if (windowed) own.sites.api!({ type: 'done' }).catch(() => undefined)
  }
  async function step(files: Wanted[], at: number, browser?: boolean) {
    // When this file came the last time, if it did.
    const load = last.current?.downloads.find((l) => isOf(l, files[at]))
    lead(files[at] && { files, at, before: load?.at, browser })
    if (files[at]) await openPage(files[at].id, files[at].file, browser)
    else close()
  }
  // The next page opens once Atrium has the download of this one.
  useEffect(() => {
    const own = walk?.files[walk.at]
    const here = ['waiting', 'running', 'finished']
    const load = loads?.find((l) => isOf(l, own))
    if (!walk || !load) return
    // A small one can be in the library before this window draws again.
    const past = load.state === 'imported' && load.at !== walk.before
    if (!past && !here.includes(load.state)) return
    // Its window has to stay until the file is there.
    if (load.outside) return
    step(walk.files, walk.at + 1, walk.browser).catch(complain)
  }, [loads, walk])
  const complain = (err: unknown) =>
    show({ kind: 'cross', title: 'Can’t install this', text: failure(err).message })
  async function get(own: Wanted) {
    setFailed(undefined)
    try {
      await download([own])
    } catch (err) {
      return setFailed({ id: own.id, message: failure(err).message })
    }
    const [now, ...rest] = choosing
    if (now !== own.id || !rest.length) return
    setChoosing(rest)
    showing.current.go('browse', String(rest[0]))
  }
  /** Whether the game folder has what is on this page, which is no mod of the library then. */
  const inGame = (id: number) => (id === SKSE && own.skse) || (id === BEES && hasBees(own.runtime))
  const stock = () => withPages(showing.current.own.variants ?? [], sources)
  /** What the open profile says about what is right for it. */
  function taste(): Taste {
    const { on, bodies, runtime } = showing.current.own
    const all = stock()
    const some = (id: number, of: Variant[]) => of.some((v) => nexusId(v.archive) === id)
    const used = all.filter((v) => on.has(v.id))
    return {
      ...{ bodies, runtime },
      on: (id) => inGame(id) || some(id, used),
      here: (id) => some(id, all),
    }
  }
  /** What to turn on of these pages, which the library has. What is only here for another Skyrim
   * is downloaded in the right version. */
  async function sort(ids: number[]) {
    const { runtime } = showing.current.own
    const found = { here: [] as number[], use: [] as Variant[][], clear: [] as Wanted[] }
    const all = stock()
    await Promise.all(
      ids.map(async (id) => {
        const own = all.filter(({ archive }) => nexusId(archive) === id)
        // Without an answer, the version that is here has to do.
        const details = await api!.details(id).catch(() => undefined)
        const files = details?.files ?? []
        const fileOf = ({ archive }: Variant) => files.find((file) => isFile(archive, file))
        const loaders = own.filter((v) => isLoader(fileOf(v)))
        const mains = own.filter((v) => !loaders.includes(v))
        // Only the person knows which one of several mods is meant.
        const sole = mains.every(({ modId }) => modId === mains[0].modId)
        if (!details || !own.length || !sole) return void found.here.push(id)
        const good = mains.filter((v) => {
          const file = fileOf(v)
          return !file || fitOf(file, files, runtime)
        })
        const get = (file: NexusFile) =>
          found.clear.push({ id, file: file.fileId, about: aboutFile(details, file) })
        const file = good.length
          ? fileOf(good[0])
          : instead(mains[0] && fileOf(mains[0]), files, runtime ?? null)
        if (good.length) found.use.push(good)
        else if (!file || unfit(file)) return void found.here.push(id)
        else {
          settle(details, file)
          get(file)
        }
        const loader = loaderOf(file, files)
        if (loader && loaders.length) found.use.push(loaders)
        else if (loader) get(loader)
      }),
    )
    return found
  }
  /** Turns on what the library has of a page. */
  const enable = (id: number) =>
    begin([id], async () => {
      const { here, use, clear } = await sort([id])
      showing.current.own.use(here, use)
      await download(clear)
    })
  /** Where only one of several mods is needed on a page. */
  const choicesIn = (details: NexusDetails, own: Taste) =>
    choicesOf(details, own).map((choice): Choice => {
      const id = picks[`${details.mod.modId}/${choice.id}`]
      return { ...choice, picked: choice.options.find((option) => option.id === id) }
    })
  /** Finds what these mods require and what that requires. Whatever is needed comes first. `alone`
   * leaves that out. Where one of several is enough, it takes the one that the person picked, or
   * else the one that is right for the profile. */
  async function gather(ids: number[], alone: boolean) {
    const { variants = [] } = showing.current.own
    const known = sources?.map((source) => source.modId) ?? []
    const pages = new Set([...known, ...variants.map((v) => nexusId(v.archive))])
    const seen = new Set<number>()
    const found = {
      mods: [] as NexusDetails[],
      here: [] as number[],
      lost: [] as string[],
      /** Where only the person knows which one is right, and what may not be needed at all. */
      asks: [] as { of: NexusDetails; options: Option[] }[],
      checks: [] as { of: NexusDetails; id: number; name: string }[],
    }
    const own = taste()
    function chosen(of: NexusDetails) {
      return choicesIn(of, own).flatMap(({ options, on, advice, picked }) => {
        if (picked) return picked.id
        // Something else can have brought one of them along.
        if (on || options.some(({ id }) => seen.has(id))) return []
        if (!advice) found.asks.push({ of, options })
        return advice?.option.id ?? []
      })
    }
    let why: unknown
    async function add(id: number, name?: string) {
      if (seen.has(id)) return
      seen.add(id)
      if (name !== undefined && (pages.has(id) || inGame(id))) {
        if (pages.has(id)) found.here.push(id)
        return
      }
      let details: NexusDetails
      try {
        details = await api!.details(id)
      } catch (err) {
        // The others can go on without it, also if it is one that an author still lists.
        why = err
        return void found.lost.push(name ?? 'Mod ' + id)
      }
      const others = alone ? [] : [...required(details), ...chosen(details)]
      if (!alone)
        for (const id of unclear(details))
          if (!own.on(id)) found.checks.push({ of: details, id, name: nameIn(details, id) })
      // They all arrive at once, and wait for their turn below.
      for (const other of others)
        if (!pages.has(other) && !seen.has(other)) api!.details(other).catch(() => undefined)
      for (const other of others) await add(other, nameIn(details, other))
      found.mods.push(details)
    }
    for (const id of ids) await add(id)
    if (!found.mods.length) throw why
    // What another one brought along later is no question any more.
    const asks = found.asks.filter(({ options }) => !options.some(({ id }) => seen.has(id)))
    const checks = found.checks.filter(({ id }) => !seen.has(id))
    return { ...found, asks, checks, ids }
  }
  /** Shows these mods as starting until this is done. */
  async function begin(ids: number[], task: () => Promise<void>) {
    setFailed(undefined)
    setStarting((all) => new Set([...all, ...ids]))
    try {
      await task()
    } catch (err) {
      complain(err)
    } finally {
      setStarting((all) => new Set([...all].filter((id) => !ids.includes(id))))
    }
  }
  /** Installs the main files of these mods with everything that they require, or `alone`. */
  const install = (ids: number[], alone = false) =>
    begin(ids, async () => {
      const all = await gather(ids, alone)
      const ask = all.asks.find(({ of }) => of.mod.modId === ids[0])
      // Its page has all of them, and the button that goes on.
      if (ask && ids.length === 1) {
        const { show, go } = showing.current
        go('browse', String(ids[0]))
        return show({
          kind: 'warning',
          title: `Choose what ${titleOf(ask.of)} needs`,
          text: `One of these is enough: ${list(ask.options.map(({ name }) => name))}. Pick it, then press Install.`,
        })
      }
      const others = all.mods.filter(({ mod }) => !ids.includes(mod.modId))
      if (others.length <= MANY) return put(all)
      const { show } = showing.current
      const go = (task: () => unknown) => () => {
        show(null)
        void task()
      }
      show({
        kind: 'warning',
        title: `This needs ${count(others.length, 'more mod')}`,
        text: list(others.map(titleOf), 6) + '.',
        actions: [
          { label: `Install all ${all.mods.length}`, go: go(() => begin(ids, () => put(all))) },
          { label: 'Only what I chose', go: go(() => install(ids, true)) },
        ],
      })
    })
  async function put(found: Awaited<ReturnType<typeof gather>>) {
    const { mods, here: known, lost, ids, asks, checks } = found
    const { go, own } = showing.current
    const { here, use, clear } = await sort(known)
    const all = stock()
    const open: NexusDetails[] = []
    /** What others list as required, but not for this Skyrim. */
    const left: NexusDetails[] = []
    for (const details of mods) {
      const file = fit(details, own.runtime)
      const { modId: id } = details.mod
      if (!file) {
        const other = !ids.includes(id) && lacks(details.files, own.runtime)
        ;(other ? left : open).push(details)
        continue
      }
      settle(details, file)
      for (const one of [file, loaderOf(file, details.files) ?? []].flat()) {
        // Its page can have a newer number than its file.
        const known = all.filter(({ archive }) => nexusId(archive) === id && isFile(archive, one))
        if (known.length) use.push(known)
        else clear.push({ id, file: one.fileId, about: aboutFile(details, one) })
      }
    }
    if (here.length || use.length) own.use(here, use)
    await download(clear)
    const names = lost.length ? `Can’t get ${list(lost)}` : ''
    // Nothing that a mod may need is left out without a word.
    const asked = [
      ...asks.map(
        ({ of, options }) =>
          `${titleOf(of)} needs one of these: ${list(options.map(({ name }) => name))}.`,
      ),
      checks.length &&
        `Check whether you need ${list([...new Set(checks.map(({ name }) => name))])}.`,
    ].filter(Boolean)
    const show = (note: Note | null) =>
      showing.current.show(note && { ...note, text: [note.text, ...asked].join(' ') })
    const without = left.length ? `Left out ${list(left.map(titleOf))}` : ''
    const choose = () => {
      const ids = open.map(({ mod }) => mod.modId)
      show(null)
      setChoosing(ids)
      go('browse', String(ids[0]))
    }
    // Whoever asked for one mod has nothing else to see first.
    if (open.length && mods.length === 1) choose()
    else if (open.length)
      return show({
        kind: 'warning',
        title: `Choose a file of ${list(open.map(titleOf))}`,
        text:
          (open.every(({ files }) => lacks(files, own.runtime))
            ? `The authors only name other versions than your Skyrim ${own.runtime}.`
            : 'Atrium cannot tell which one is right for you.') +
          (names && ` ${names} from Nexus Mods.`) +
          (without && ` ${without}, which is for other versions of Skyrim.`),
        actions: [{ label: 'Show files', go: choose }],
      })
    if (names)
      show({
        kind: 'warning',
        title: names,
        text:
          'Nexus Mods does not have it any more, or did not answer.' +
          (without && ` ${without}, which is for other versions of Skyrim.`),
      })
    else if (left.length)
      show({
        kind: 'warning',
        title: without,
        text: `The authors only name other versions than your Skyrim ${own.runtime}, so you may not need it.`,
        actions: [
          {
            label: 'Show files',
            go: () => {
              show(null)
              go('browse', String(left[0].mod.modId))
            },
          },
        ],
      })
    else if (asked.length) {
      const [{ of }] = [...asks, ...checks]
      showing.current.show({
        kind: 'warning',
        title: asks.length ? `Choose what ${titleOf(of)} needs` : `${titleOf(of)} may need more`,
        text: asked.join(' '),
        actions: [{ label: 'Show mod', go: () => go('browse', String(of.mod.modId)) }],
      })
    } else if (!clear.length && !open.length)
      show({ kind: 'check', title: 'Already in the library', text: list(mods.map(titleOf)) })
  }
  /** Gets the files of these mods that are for this Skyrim. `off` turns off those without one. */
  const refit = (mods: Variant[], off: (mods: Variant[]) => void) =>
    begin(
      mods.flatMap((v) => nexusId(v.archive) ?? []),
      async () => {
        const { show, own } = showing.current
        const found: Wanted[] = []
        const none: Variant[] = []
        const use: Variant[][] = []
        let why: unknown
        for (const v of mods) {
          const id = nexusId(v.archive)
          let details: NexusDetails | undefined
          try {
            details = id ? await api!.details(id) : undefined
          } catch (err) {
            // The others can go on without it.
            why = err
            continue
          }
          const here = details?.files.find((file) => isFile(v.archive, file))
          const file = details && instead(here, details.files, own.runtime ?? null)
          const known = stock().filter(
            (one) => file && one.modId === v.modId && isFile(one.archive, file),
          )
          if (!file || unfit(file) || known.some((one) => one.id === v.id)) {
            none.push(v)
            continue
          }
          settle(details!, file)
          if (known.length) use.push(known)
          else
            found.push({
              ...{ id: id!, file: file.fileId, as: v.modId },
              about: { ...aboutFile(details!, file), name: v.name },
            })
        }
        if (use.length) own.use([], use)
        await download(found)
        if (why) complain(why)
        else if (none.length)
          show({
            kind: 'warning',
            title: `Found no file for Skyrim ${own.runtime}`,
            text: `Nexus Mods names none for ${list(none.map((v) => v.name))}.`,
            actions: [
              {
                label: 'Disable',
                go: () => {
                  show(null)
                  off(none)
                },
              },
            ],
          })
      },
    )
  /** The page of a file has the button that sends it to Atrium, if its links come here. */
  const openPage = async (modId: number, fileId?: number, browser?: boolean) => {
    if (fileId && windowed && !browser) await own.sites.api!({ type: 'file', modId, fileId })
    else if (fileId && account && links) await api!.act({ type: 'openPage', modId, fileId })
    else await api!.open(modId, fileId)
  }
  return {
    api,
    adult,
    setAdult,
    account,
    problem,
    check,
    loads,
    lost,
    start,
    links,
    /** Whether downloads from the website arrive in Atrium. */
    arrives: windowed || links,
    sources,
    failed,
    tracked,
    endorsed,
    quiet,
    learn,
    name: (load: Load) => nameOf(load, wanted.current),
    /** Pauses, resumes or removes a download and the like. Says why if that does not work. */
    async act(action: NexusAction) {
      try {
        take(await api!.act(action))
        return true
      } catch (err) {
        const { type } = action
        const what = type === 'pauseAll' && !action.on ? 'resume the downloads' : CANNOT[type]
        show({ kind: 'cross', title: 'Can’t ' + (what ?? 'do this'), text: failure(err).message })
        return false
      }
    },
    get,
    getAll: (files: Wanted[]) => download(files).catch(complain),
    install,
    installing: own.installing,
    starting,
    refit,
    runtime: own.runtime,
    enable,
    sites: own.sites,
    inGame,
    choices: (details: NexusDetails) => choicesIn(details, taste()),
    /** Takes this one wherever the mod is installed from now on. */
    pick: ({ mod }: NexusDetails, choice: number, id: number) =>
      setPicks((all) => ({ ...all, [`${mod.modId}/${choice}`]: id })),
    advise: (options: Option[]) => adviceOf(options, taste()),
    right,
    choosing: choosing[0],
    atOnce,
    /** The pages that a free account goes through, with the way to the next one. */
    walk: walk && {
      ...walk,
      windowed: windowed && !walk.browser,
      again: () => step(walk.files, walk.at, walk.browser).catch(complain),
      next: () => step(walk.files, walk.at + 1, walk.browser).catch(complain),
      stop: () => {
        lead(undefined)
        close()
      },
      browse: () => {
        close()
        step(walk.files, walk.at, true).catch(complain)
      },
    },
    /** Opens a mod or one of its files on the website. Says why if that does not work. */
    async visit(modId: number, fileId?: number) {
      try {
        const load = last.current?.downloads.find((l) => l.modId === modId && l.fileId === fileId)
        const known = wanted.current.get(`${modId}-${fileId}`)
        if (!fileId || !windowed) await openPage(modId, fileId)
        else await queue([known ?? { id: modId, file: fileId, about: { name: load?.name } }])
      } catch (err) {
        show({ kind: 'cross', title: 'Can’t open this page', text: failure(err).message })
      }
    },
    replaces,
    /** Says what an offer is, if it is one of the downloads. */
    know(offer: Offer, variants: Variant[]): Offer {
      if (offer.site) return { ...offer, add: true }
      const load = last.current?.downloads.find(
        // The same name on another site says nothing about this one.
        ({ state, filename, site }) => state === 'finished' && !site && filename === offer.filename,
      )
      if (!load || load.collection) return offer
      const own = wanted.current.get(load.id)
      const nexus = { modId: load.modId, fileId: load.fileId }
      const as = replaces(load, variants)?.modId
      return { ...offer, nexus, about: own?.about, as, add: !!own && !own.as }
    },
    checking,
    async checkUpdates() {
      if (checking) return
      setChecking({ done: 0, total: 0 })
      try {
        const known = await learn({ type: 'checkUpdates', profileId: null })
        if (known && !known.length)
          show({
            kind: 'warning',
            title: 'Nothing to check',
            text: 'Atrium knows no page on Nexus Mods for your mods. In Library, choose a mod and press Find.',
          })
      } catch (err) {
        show({ kind: 'cross', title: 'Can’t check for updates', text: failure(err).message })
        // It keeps what it found before that.
        await start()
      }
      setChecking(undefined)
    },
    stop() {
      setChecking((now) => now && { ...now, stopping: true })
      api!
        .act({ type: 'stop' })
        .catch(() => setChecking((now) => now && { ...now, stopping: false }))
    },
    async follow() {
      if (tracked || !account) return
      // Without an answer, the button still works.
      const { answer } = await api!.act({ type: 'tracked' }).catch(() => ({ answer: [] }))
      setTracked(new Set(answer as number[]))
    },
    async track(modId: number, on: boolean) {
      await api!.act({ type: 'track', modId, on })
      setTracked((all) => {
        const next = new Set(all)
        if (on) next.add(modId)
        else next.delete(modId)
        return next
      })
    },
    async endorse(modId: number, version: string, on: boolean) {
      await api!.act({ type: 'endorse', modId, version, on })
      // Another one can have been endorsed while this one was on its way.
      const all = read('endorsed', endorsed).filter((id) => id !== modId)
      setEndorsed(on ? [...all, modId] : all)
    },
    async signIn(key: string) {
      setAccount(await api!.signIn(key))
      setProblem('')
    },
    async signOut() {
      await api!.signOut()
      setAccount(null)
      setTracked(undefined)
      setEndorsed([])
      setProblem('')
    },
  }
}

/** The file that Install takes, if Atrium can import it. */
function fit({ files }: NexusDetails, runtime: Runtime) {
  const file = pick(files, runtime)
  return file && !unfit(file) ? file : undefined
}
const isOf = (load: Load, own: Wanted | undefined) =>
  load.modId === own?.id && load.fileId === own.file
const titleOf = ({ mod }: NexusDetails) => mod.name ?? 'Mod ' + mod.modId
const nameIn = ({ needs }: NexusDetails, id: number) =>
  needs.find((need) => Number(need.modId) === id)?.modName ?? 'Mod ' + id
const look = ({ downloads }: Loads) =>
  JSON.stringify(downloads.map(({ id, state, name }) => [id, state, name]))
/** Nexus Mods needs a moment to say what a file is called. */
const nameOf = (load: Load, wanted: Map<string, Wanted>) =>
  load.name ||
  wanted.get(load.id)?.about.name ||
  load.collection?.slug ||
  (load.site ? inferMetadata(load.filename).name || load.filename : 'Mod ' + load.modId)
