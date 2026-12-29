import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type {
  Account,
  Load,
  Loads,
  NexusAction,
  NexusApi,
  NexusDetails,
  NexusFile,
  NexusState,
  Outcome,
  Source,
} from '../nexus'
import type { Metadata, Offer, Variant } from '../types'
import { failure } from './failure'
import { fitting } from './format'
import type { Note } from './Notice'
import { read, useKept } from '../kept'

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
  async function details(id: number) {
    const details = known(id) ?? (await api.details(id))
    if (!known(id)) kept.set(id, { at: Date.now(), details })
    return details
  }
  return { ...api, known, details }
}
export type NexusCache = ReturnType<typeof remember>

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

/** The file that Install takes, if it is clear which. */
export function mainOf(files: NexusFile[]) {
  const main = files.filter((file) => file.category === 'MAIN')
  return main.find((file) => file.primary) ?? (main.length === 1 ? main[0] : undefined)
}
/** How the library should list a file. Without one, only what is true for all files of the mod. */
export function aboutFile({ mod, files }: NexusDetails, file?: NexusFile): Partial<Metadata> {
  return fitting({
    // Patches and the like would otherwise all have the name of the mod.
    name: file && file === mainOf(files) ? mod.name : file?.name,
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

export type Newer = Extract<Outcome, { type: 'newer' }> & { page: number }
/** The files that replace the newest version of a mod, by its `modId`. That one comes first. */
export function updatesOf(variants: Variant[], sources: Source[] | undefined) {
  const found = new Map<string, Newer>()
  if (!sources?.length) return found
  const looked = new Map(sources.map((source) => [source.variantId, source]))
  const files = new Set(variants.map((v) => v.archive?.nexus?.fileId))
  const seen = new Set<string>()
  for (const { id, modId } of variants) {
    if (seen.has(modId)) continue
    seen.add(modId)
    const source = looked.get(id)
    // It can be here already, under a version that does not look newer.
    if (source?.outcome?.type === 'newer' && !files.has(source.outcome.fileId))
      found.set(modId, { ...source.outcome, page: source.modId })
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

/** The account and the downloads, which both go on while other pages are open. */
export function useNexus(
  desktop: NexusApi | undefined,
  show: (note: Note) => void,
  /** Opens the list of downloads. */
  open: () => void,
  /** How many versions the library has. Only the desktop knows the pages of some new ones. */
  versions: number | undefined,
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
  /** The mod whose files are open in the browser, to be downloaded there. */
  const [sent, setSent] = useState<number>()
  /** The mods that the user follows, once something asked for them. */
  const [tracked, setTracked] = useState<Set<number>>()
  /** Nexus Mods only tells about one mod at a time, so this is what was endorsed here. */
  const [endorsed, setEndorsed] = useKept<number[]>('endorsed', [])
  /** What the files were chosen for, by the ID of their download. */
  const wanted = useRef(new Map<string, Wanted>())
  const last = useRef<Loads>(undefined)
  /** Downloads that something else tells about. */
  const quiet = useRef((_: Load): boolean => false)
  const showing = useRef({ show, open })
  showing.current = { show, open }

  const check = useCallback(async () => {
    setProblem('')
    try {
      setAccount(await api?.account())
    } catch (err) {
      setProblem(failure(err).message)
    }
  }, [api])
  useEffect(() => void check(), [check])

  const hear = useCallback((next: Loads) => {
    const before = last.current
    last.current = next
    setLoads(next.downloads)
    const { show, open } = showing.current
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
    // Whatever shows a download says these things already, once it is drawn.
    setTimeout(() => {
      for (const load of news) {
        const spots = [...document.querySelectorAll(`[data-load="${CSS.escape(load.id)}"]`)]
        if (spots.some((spot) => !spot.closest('[hidden]'))) continue
        const name = nameOf(load, wanted.current)
        const actions = [{ label: 'Show downloads', go: open }]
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
  }, [])
  const take = useCallback((state: NexusState) => {
    if (state.sources) setSources(state.sources)
    setLinks(state.handlesLinks)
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
  useEffect(() => void start(), [start, versions])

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
  /** Downloads a file, or opens the page where a free account has to start that. */
  async function get(own: Wanted) {
    const { id: modId, file: fileId } = own
    setFailed(undefined)
    setSent(undefined)
    wanted.current.set(`${modId}-${fileId}`, own)
    try {
      if (account !== null && account?.premium !== false)
        return void (await api!.act({ type: 'download', modId, fileId }))
      await openPage(modId, fileId)
      setSent(modId)
    } catch (err) {
      setFailed({ id: modId, message: failure(err).message })
    }
  }
  /** Downloads the main file of each of these mods. Without one, only the person can choose. */
  async function install(ids: number[]) {
    for (const id of ids) {
      try {
        const details = await api!.details(id)
        const file = mainOf(details.files)
        if (!file) throw Error(`${details.mod.name} has several files. Choose one in Browse.`)
        await get({ id, file: file.fileId, about: aboutFile(details, file) })
      } catch (err) {
        show({ kind: 'cross', title: 'Can’t install this', text: failure(err).message })
      }
    }
  }
  /** The page of a file has the button that sends it to Atrium, if its links come here. */
  const openPage = async (modId: number, fileId?: number) => {
    if (fileId && account && links) await api!.act({ type: 'openPage', modId, fileId })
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
    sources,
    failed,
    sent,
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
        show({ kind: 'cross', title: 'That did not work', text: failure(err).message })
        return false
      }
    },
    get,
    install,
    /** Opens a mod or one of its files on the website. Says why if that does not work. */
    async visit(modId: number, fileId?: number) {
      try {
        await openPage(modId, fileId)
      } catch (err) {
        show({ kind: 'cross', title: 'That did not work', text: failure(err).message })
      }
    },
    replaces,
    /** Says what an offer is, if it is one of the downloads. */
    know(offer: Offer, variants: Variant[]): Offer {
      const load = last.current?.downloads.find(
        ({ state, filename }) => state === 'finished' && filename === offer.filename,
      )
      if (!load || load.collection) return offer
      const own = wanted.current.get(load.id)
      const nexus = { modId: load.modId, fileId: load.fileId }
      return { ...offer, nexus, about: own?.about, as: replaces(load, variants)?.modId }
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
            text: 'Atrium does not know of any mod in the library that it is from Nexus Mods.',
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

const look = ({ downloads }: Loads) =>
  JSON.stringify(downloads.map(({ id, state, name }) => [id, state, name]))
/** Nexus Mods needs a moment to say what a file is called. */
const nameOf = (load: Load, wanted: Map<string, Wanted>) =>
  load.name || wanted.get(load.id)?.about.name || load.collection?.slug || 'Mod ' + load.modId
