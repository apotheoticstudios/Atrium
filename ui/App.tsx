import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from 'react'
import type { CollectionsApi } from './collections'
import { hasFiles, type DeploymentApi, type DeploymentState } from './deployment'
import { changesOf, type Deployed } from './features/changes'
import { Browse } from './features/Browse'
import { ownFiles } from './features/BrowseMod'
import { useCollections } from './features/collect'
import { Collections } from './features/Collections'
import { InstallCollection } from './features/InstallCollection'
import { Conflicts, type View } from './features/Conflicts'
import { Downloads } from './features/DownloadsPage'
import { useBodies } from './features/advice'
import { conflictFiles, conflictsOf, judge, none } from './features/pairs'
import { HOLDS, useDeploy } from './features/deploy'
import { fixesOf, PLUGIN, tellSolved } from './features/fixes'
import { useHealth } from './features/health'
import { useLoot } from './features/loot'
import { Empty } from './features/Empty'
import { failure, type Failure } from './features/failure'
import { keepFocus } from './features/focus'
import { newestFirst, nexusId } from './features/format'
import { Guard } from './features/Guard'
import { hint, Hints } from './features/Hint'
import { EventDetails } from './features/EventDetails'
import { useEdited } from './features/edited'
import { freeName, writersOf } from './features/MakeMod'
import { useRuns } from './features/runs'
import { SearchPanel, useSearches } from './features/FindMod'
import type { Event, OpenRun, Search } from './history'
import { Imports, type Job } from './features/Imports'
import { Quick, Walk } from './features/Downloads'
import { EditMods } from './features/ModEdit'
import { Library, type Shelf } from './features/Library'
import { left } from './features/List'
import { Logs } from './features/Logs'
import { Clothing } from './features/Clothing'
import { useClothing, useLooks, useReport } from './features/dress'
import { Looks } from './features/Looks'
import { ModSettings, SAVES } from './features/ModSettings'
import { Outfits } from './features/Outfits'
import type { Chosen } from './features/Person'
import { BUILDING, useOutfits } from './features/builds'
import { Mods } from './features/Mods'
import { useNotes } from './features/notes'
import { Notice, type Note } from './features/Notice'
import { sameRows } from './features/order'
import { Plugins } from './features/Plugins'
import { isProgram, SettingUp, usePrograms } from './features/programs'
import { policyForRows, samePolicy } from './features/policy'
import { Problems } from './features/Problems'
import { Profiles } from './features/Profiles'
import { ProfileSwitch, useSwitch } from './features/ProfileSwitch'
import { MoveLibrary, Rescue } from './features/Rescue'
import { shortGame } from './features/skyrim'
import { useSections } from './features/sections'
import { FirstStart, resized, Settings, sizesFor, type Theme } from './features/Settings'
import { Sidebar, type Page } from './features/Sidebar'
import { Mark, PURGE, setUpNote, sortTools, Tools, type Waits } from './features/Tools'
import { count, list } from './features/words'
import { Icon } from './icons'
import { useKept } from './kept'
import { updatesOf, useNexus, withPages } from './features/nexus'
import type { NexusApi } from './nexus'
import type { ProblemsApi } from './problems'
import type { Desk, Section } from './requests'
import { screen, type Size } from './screen'
import { useSites, type SitesApi } from './sites'
import { BESIDE, isOwn } from './launcher'
import { TOOLS } from './modsettings'
import type { Check, LaunchAction, LauncherApi, LaunchState } from './launcher'
import type { LogsApi } from './logs'
import type { LootApi } from './loot'
import type { Draft, Plugin, PluginLine, PreviewApi, PreviewFile, Report } from './preview'
import type {
  Action,
  Dispatch,
  LibraryApi,
  Offer,
  Profile,
  Row,
  Target,
  Variant,
  Workspace,
} from './types'

export type AppProps = {
  dispatch: Dispatch
  library?: LibraryApi
  preview?: PreviewApi
  deployment?: DeploymentApi
  launcher?: LauncherApi
  logs?: LogsApi
  loot?: LootApi
  nexus?: NexusApi
  problems?: ProblemsApi
  desk?: Desk
  collections?: CollectionsApi
  sites?: SitesApi
  /** Makes everything as many times as large. */
  zoom?: (size: number) => Promise<void>
  /** How large the main monitor is. */
  monitor?: () => Promise<Size | null>
  onCloseGuard?: (guard: (close: () => void) => boolean) => () => void
}
type Step = Draft & { sections?: Section[]; page: Page; view: View }
/** Unsaved changes, and the profile that they belong to. */
type Own = Draft & { id: string }

const NONE: never[] = []
/** The checks before a launch that a deploy puts right. */
const FOLDER = ['Recovery', 'Deployment']
const target = ({ id, revision }: Profile) => ({ id, revision })
const pick = (data: Workspace) => data.profiles.find((p) => p.id === data.selectedId)

/** The open profile with the changes that are still on their way to the library. */
function useProfile(dispatch: Dispatch, onError: (err: unknown) => void) {
  const [data, setData] = useState<Workspace>()
  const [draft, setDraft] = useState<Own | null>(null)
  const now = useRef<{ data?: Workspace; draft: Own | null }>({ draft: null })
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const saving = useRef<Promise<void>>(undefined)

  const load = useCallback((next: Workspace) => {
    // The library writes these words where nobody filled anything in.
    const variants = newestFirst(next.variants).map((v) => ({
      ...v,
      author: v.author === 'Unknown' ? '' : v.author,
      category: v.category === 'Other' ? '' : v.category,
    }))
    now.current.data = { ...next, variants }
    setData(now.current.data)
  }, [])
  const put = useCallback((next: Own | null) => {
    now.current.draft = next
    setDraft(next)
  }, [])
  /** Saves everything up to this moment and returns the saved profile. */
  const save = useCallback(async () => {
    clearTimeout(timer.current)
    saving.current ??= (async () => {
      while (now.current.draft) {
        const { id, rows, policy } = now.current.draft
        const { draft } = now.current
        const { profiles, selectedId } = now.current.data!
        const profile = profiles.find((p) => p.id === id)
        if (profile) {
          let next = await dispatch({ type: 'save', target: target(profile), rows, policy })
          // Saving a profile also opens it, and by now another one can be open.
          if (selectedId !== id) next = await dispatch({ type: 'select', id: selectedId! })
          load(next)
        }
        // More can have changed while this was on its way.
        if (now.current.draft === draft) put(null)
      }
    })().finally(() => {
      saving.current = undefined
    })
    await saving.current
    return target(pick(now.current.data!)!)
  }, [dispatch, load, put])
  const edit = useCallback(
    (next: Draft) => {
      put({ ...next, id: now.current.data!.selectedId! })
      clearTimeout(timer.current)
      timer.current = setTimeout(() => void save().catch(onError), 250)
    },
    [put, save, onError],
  )
  /** Several actions in a row show up as one. */
  const perform = useCallback(
    async (...actions: Action[]) => {
      if (now.current.draft) await save()
      let next = now.current.data!
      for (const action of actions) next = await dispatch(action)
      load(next)
      return next
    },
    [dispatch, load, save],
  )
  const reload = useCallback(async () => {
    clearTimeout(timer.current)
    put(null)
    let next = await dispatch({ type: 'load' })
    // Everything else needs a profile. An older version could delete the last one.
    if (!next.profiles.length) next = await dispatch({ type: 'create', name: 'Default' })
    load(next)
    return next
  }, [dispatch, load, put])
  return { data, draft, now, edit, save, perform, reload, load }
}

export function App(props: AppProps) {
  const { dispatch, library, preview, deployment, launcher, logs, onCloseGuard } = props
  const [page, setPage] = useState<Page>('mods')
  const [at, setAt] = useState<string>()
  const [view, setView] = useState<View>('mods')
  const [shelf, setShelf] = useState<Shelf>('all')
  const [note, setNote] = useState<Note | null>(null)
  const [past, setPast] = useState<Step[]>([])
  /** Archives on their way into the library. */
  const [jobs, setJobs] = useState<Job[]>([])
  const [report, setReport] = useState<Report & { id: string }>()
  const [files, setFiles] = useState<PreviewFile[]>([])
  const [plugins, setPlugins] = useState<Plugin[]>()
  /** Another one after each change of the load order. */
  const [sorted, setSorted] = useState({})
  const [installed, setInstalled] = useState<DeploymentState>()
  const [launch, setLaunch] = useState<LaunchState>()
  /** What is about to start. */
  const [starting, setStarting] = useState<string[]>([])
  /** The same for a second press before the first one shows. */
  const begun = useRef(new Set<string>())
  /** Nothing keeps Skyrim from starting any more. */
  const [launching, setLaunching] = useState(false)
  const [checks, setChecks] = useState(0)
  const again = useCallback(() => setChecks((n) => n + 1), [])
  /** Load orders before each change on Plugins. */
  const [turns, setTurns] = useState<PluginLine[][]>([])
  const [started, setStarted] = useKept('started', false)
  const [theme, setTheme] = useKept<Theme>('theme', 'dark')
  const [wanted, setSize] = useKept('size', 1)
  /** How wide the window would be at 100 %. */
  const [width, setWidth] = useState(innerWidth)
  const sizes = sizesFor(width)
  /** A smaller window can have no room for the size that was chosen. */
  const size = sizes.filter((one) => one <= wanted).at(-1) ?? 1
  /** The library keeps the pins of the tools. Purge is not one of them. */
  const [pins, setPins] = useKept('pins', [PURGE])
  const [runs, setRuns] = useKept<Record<string, Record<string, number>>>('runs', {})
  /** Which kinds of tools Atrium asked about in each profile. */
  const [asked, setAsked] = useKept<Record<string, string[]>>('asked', {})
  const asking = useRef<Note | null>(null)
  const [deployed, setDeployed] = useKept<Deployed | null>('deployed', null)
  /** The game or the library are changing in Settings, and an import. */
  const locked = useRef({ settings: false, import: false })
  const lock = (on: boolean) => {
    locked.current.settings = on
  }

  /** How often it changed who never changes. */
  const [told, tell] = useReducer((n: number) => n + 1, 0)
  /** The window of a tool from `BESIDE` that is open, at which place or person, and what stood in the
   * corner before. */
  const [popup, setPopup] = useState<{
    kind: string
    at?: string
    who?: Chosen
    note: Note | null
  }>()
  const go = useCallback((next: Page, item?: string) => {
    setPage(next)
    setAt(item)
    setPopup(undefined)
  }, [])
  const reloading = useRef<() => void>(() => {})
  const notSaved = useCallback((err: unknown) => {
    const actions = [{ label: 'Reload', go: () => reloading.current() }]
    setNote({ kind: 'cross', title: 'Not saved', text: failure(err).message, actions })
  }, [])
  const state = useProfile(dispatch, notSaved)
  const { draft, now, save, perform, reload } = state
  const installing = useMemo(
    () =>
      new Set(
        jobs.flatMap(({ failed, nexus, site }) =>
          failed ? [] : (site ?? (nexus ? `${nexus.modId}-${nexus.fileId}` : [])),
        ),
      ),
    [jobs],
  )
  const using = useRef<(pages: number[], versions?: Variant[][]) => void>(() => {})
  const sites = useSites(props.sites, (err) =>
    setNote({ kind: 'cross', title: 'Can’t open this', text: failure(err).message }),
  )
  /** What needs an answer would be behind the window of a site. */
  const front = useCallback(() => {
    props.sites?.({ type: 'front' }).catch(() => undefined)
  }, [props.sites])
  useEffect(() => {
    if (note?.kind === 'cross') front()
  }, [note, front])
  const bodies = useBodies(props.desk, state.data?.variants)
  const opened = state.data && pick(state.data)
  const shownRows = draft && draft.id === opened?.id ? draft.rows : opened?.rows
  const on = useMemo(
    () => new Set(shownRows?.flatMap((row) => (row.enabled ? row.variantId : []))),
    [shownRows],
  )
  const runtime = launch?.game?.runtime && shortGame(launch.game.runtime)
  // It asks for the pages of all versions, which would keep the library waiting.
  const nexus = useNexus(state.data ? props.nexus : undefined, setNote, go, {
    variants: state.data?.variants,
    installing,
    skse: !!launch?.game?.skse,
    runtime,
    on,
    bodies: new Set([...on].flatMap((id) => bodies[id] ?? [])),
    use: (...what) => using.current(...what),
    sites,
  })
  const data = useMemo(
    () => state.data && { ...state.data, variants: withPages(state.data.variants, nexus.sources) },
    [state.data, nexus.sources],
  )
  const updates = useMemo(
    () => updatesOf(data?.variants ?? [], nexus.sources, nexus.runtime),
    [data?.variants, nexus.sources, nexus.runtime],
  )
  const [failed, setFailed] = useState<Failure>()
  const [moving, setMoving] = useState(false)
  const move = () => setMoving(true)
  const open = useCallback(async () => {
    setNote(null)
    setFailed(undefined)
    setPast([])
    try {
      return await reload()
    } catch (err) {
      setFailed(failure(err))
    }
  }, [reload])
  reloading.current = () => void open()

  const saved = data && pick(data)
  const profile = useMemo(
    () => saved && (draft?.id === saved.id ? { ...saved, ...draft } : saved),
    [saved, draft],
  )
  const variants = useMemo(() => new Map(data?.variants.map((v) => [v.id, v])), [data?.variants])
  const conflicts = useMemo(
    () => (data && profile ? conflictsOf(files, profile.rows, data.variants) : none),
    [files, profile?.rows, data?.variants],
  )
  const unresolved = useMemo(() => {
    const { winner } = judge(profile?.policy ?? { rules: [], overrides: {} })
    return conflicts.pairs.filter((pair) => winner(pair) < 0).length
  }, [conflicts, profile?.policy])

  /** The output of tools that have ended, on its way into the profile. */
  const arriving = useRef(new Set<Promise<void>>())
  /** Why the last one did not get there. */
  const lost = useRef<Error>(undefined)
  /** Waits for it, or a deploy or start right after a tool would have the output from before. */
  async function outputs() {
    const { desk } = props
    const ends = ({ awaited, processes }: OpenRun) =>
      awaited && processes.length > 0 && processes.every(({ ended }) => ended !== null)
    // A notice said so before.
    lost.current = undefined
    while (desk && (await desk.ask('openRuns')).some(ends))
      await new Promise((go) => setTimeout(go, 100))
    await Promise.all(arriving.current)
    if (lost.current) throw lost.current
  }

  /** Which outfits were missing when a deploy last said so, by profile. */
  const [missing, setMissing] = useKept<Record<string, string>>('missing', {})
  const sent = useRef<Row[]>([])
  const deploy = useDeploy({
    api: deployment,
    state: installed,
    onState: setInstalled,
    save: async () => {
      await outputs()
      const own = await save()
      sent.current = pick(now.current.data!)!.rows
      return own
    },
    show: setNote,
    move,
    keep: async (paths) => {
      const { desk } = props
      const found = desk && (await writersOf(desk, paths))
      if (!found) return
      return async () => {
        const names: string[] = []
        for (const { event, files } of found) {
          const target = await save()
          const name = freeName(event, now.current.data!.variants)
          await desk.ask('capture', {
            capture: { event: event.id, name, from: null, files },
            target,
          })
          await perform({ type: 'load' })
          names.push(name)
        }
        const text = `${paths.length === 1 ? 'The change is a mod' : 'The changes are mods'} now, which you can disable.`
        return { kind: 'check', title: 'Added ' + list(names), text }
      }
    },
    update: async (outfits) => {
      const target = await save()
      const done = (await props.desk?.ask('update', { target, outfits })) ?? null
      // The profile has the results already, so a change on the page has to know them.
      if (done?.made || done?.failed?.off) await perform({ type: 'load' })
      return done
    },
    stopUpdate: () => void props.desk?.cancel(),
    progress: props.desk?.progress,
    told: {
      has: (these) => missing[saved!.id] === these,
      add: (these) => setMissing({ ...missing, [saved!.id]: these }),
    },
    onDone: async ({ deployed: own }) => {
      const mods = new Map(now.current.data!.variants.map((v) => [v.id, v.modId]))
      const rows = sent.current.map((r) => ({ ...r, modId: mods.get(r.variantId)! }))
      setDeployed(own && { id: own.id, rows })
      // Old output of tools goes with a deployment.
      await perform({ type: 'load' }).catch(notSaved)
    },
  })

  // The library keeps a copy that is still deployed, so its search ends with the next deploy.
  useEffect(() => {
    if (!ending || !installed || installed.deployed?.id === ending) return
    setEnding(undefined)
    const search = searches.find(({ trial }) => trial === ending)
    if (!search) return
    endSearch(search).catch((err) =>
      setNote({ kind: 'cross', title: 'Can’t end the search', text: failure(err).message }),
    )
  }, [installed])

  const game = launch?.game
  const loot = useLoot({
    api: props.loot,
    off: !props.loot
      ? 'Open the desktop app to use LOOT'
      : !game?.valid || game.source === 'demo'
        ? 'LOOT needs the folder of Skyrim. Choose it in Settings'
        : undefined,
    open: page === 'plugins',
    profile: saved?.id,
    check: report?.analysis?.id,
    plugins,
    save,
  })

  const searches = useSearches(props.desk, state.data)
  /** The copy whose search ends once something else is deployed. */
  const [ending, setEnding] = useState<string>()
  const live = useRuns(
    props.desk,
    setNote,
    (event) => {
      setNote(null)
      go('logs')
      setShown(event)
    },
    (event) => {
      // The search on that page asks how it went.
      const tried = searches.some(({ trial }) => trial === event.profileId)
      if (tried && event.kind === 'game') go('problems')
      const output = tried || !event.details.output ? Promise.resolve() : takeOutput(event)
      arriving.current.add(output)
      void output
        .then(() => {
          arriving.current.delete(output)
          // The card of the profile has the number of saves, which are back there by now.
          return act({ type: 'status' })
        })
        .catch(() => undefined)
      return tried && event.kind === 'game'
    },
  )
  /** Keeps the mod with the output of a tool up to date. A run that went badly has its own note. */
  async function takeOutput(event: Event) {
    const { subject, details, profileId } = event
    const { verdict } = details
    const same = 'Its output stays as it was.'
    if (verdict === 'unclear')
      setNote({
        kind: 'warning',
        title: `${subject}: Unclear`,
        text: 'Atrium did not see how it ended. ' + same,
      })
    if (verdict !== 'good') return
    try {
      await save()
      const own = now.current.data!.profiles.find((p) => p.id === profileId)
      if (!own) return
      const ask = { event: event.id, target: target(own) }
      const { name, made } = await props.desk!.ask('captureOutput', ask)
      if (made === 'nothing')
        return setNote({ kind: 'warning', title: `${subject} wrote nothing`, text: same })
      await perform({ type: 'load' })
      if (made === 'same')
        return setNote({ kind: 'check', title: `${name} is up to date`, text: 'No file changed.' })
      deploy.forgive()
      const title = (made === 'added' ? 'Added ' : 'Updated ') + name
      // What waits for it uses it without another press.
      if (deploy.works() || begun.current.has('game')) return
      setNote({ kind: 'check', title, text: `Deploy ${own.name} to use it.` })
    } catch (err) {
      const text = failure(err).message
      const title = `Can’t keep the output of ${subject}`
      setNote({ kind: 'cross', title, text })
      lost.current = Error(`${title}. ${text}`)
    }
  }
  const [shown, setShown] = useState<Event>()
  /** Opens the last run of a tool, or of Skyrim. */
  async function showRun(tool?: string) {
    try {
      const kinds = [tool ? 'tool' : 'game']
      const query = { kinds, profileId: saved!.id, search: tool, limit: 50 }
      const events = await props.desk!.ask('events', { query })
      const last = events.find(({ subject }) => !tool || subject === tool)
      if (last) return setShown(last)
      throw Error('Atrium has no record of this run any more.')
    } catch (err) {
      setNote({ kind: 'cross', title: 'Can’t show the last run', text: failure(err).message })
    }
  }
  /** The tools that start or run, and Skyrim as `game`. */
  const running = useMemo(() => {
    const named = new Map(launch?.tools.map(({ name, id }) => [name, id]))
    const ids = live.map(({ game, subject }) => (game ? 'game' : (named.get(subject) ?? '')))
    return [...starting, ...ids]
  }, [starting, live, launch?.tools])

  const headings = useSections({ desk: props.desk, profile: saved, save, show: setNote })
  const { notes, edit } = useNotes(props.desk, variants.size)
  const [editing, setEditing] = useState<string[] | null>(null)

  const collections = useCollections({
    desk: props.desk,
    api: props.collections,
    library,
    nexus,
    page,
    go,
    data: state.data,
    save,
    load: replace,
    refresh: () => perform({ type: 'load' }),
    open: (id) =>
      turnTo(id, async () => {
        await perform({ type: 'select', id })
        go('mods')
      }).catch((err) =>
        setNote({ kind: 'cross', title: 'Can’t open the profile', text: failure(err).message }),
      ),
    show: setNote,
  })

  const [turning, during] = useSwitch()
  // A notice can open a profile long after it came.
  const there = useRef(installed)
  there.current = installed
  const covered = !!turning?.covers
  /** Opens another profile and deploys it. A deploy that is not possible has its own notice. */
  async function turnTo(
    id: string,
    open: () => Promise<unknown> = () => perform({ type: 'select', id }),
  ) {
    const { profiles, selectedId } = now.current.data!
    const next = profiles.find((p) => p.id === id)
    // Without a folder there is nothing to deploy to. The button Deploy asks for one.
    if (!next || id === selectedId || there.current?.folder === null) return open()
    // A notice can come during a switch, and the screen belongs to that one.
    if (deploy.works()) throw Error(held ?? HOLDS.deploy)
    await during(next, () =>
      deploy.after(async () => {
        await open()
        const { rows, revision } = pick(now.current.data!)!
        const { deployed, outdated } = there.current ?? {}
        const same = deployed?.id === id && deployed.revision === revision && !outdated
        return !!deployment && !same && (rows.length > 0 || hasFiles(there.current))
      }),
    )
  }

  // Mods of the library, the load order, the game folder and what is deployed matter to problems.
  const all = state.data?.variants
  const since = useMemo(() => ({}), [all, sorted, checks, installed])
  const working = !!deploy.run
  const current = !!saved && installed?.deployed?.id === saved.id
  const done =
    current && !draft && !installed.outdated && installed.deployed?.revision === saved.revision
  /** For the pages that make a mod with a program beside Atrium. */
  const maker = {
    desk: props.desk,
    profile: saved?.id,
    deployed: current ? installed : undefined,
    version: `${saved?.revision} ${told}`,
    told: tell,
    busy: working,
    playing: live.some((run) => run.game),
    done,
    save,
    newest: async (id: string) => {
      await save()
      const { profiles, selectedId } = now.current.data!
      const own = profiles.find((p) => p.id === id)
      return own && { target: target(own), open: id === selectedId, name: own.name }
    },
    added: async () => {
      await perform({ type: 'load' })
      deploy.forgive()
    },
    turnOff,
    deploy: (after: () => unknown) => deploy.before(after),
    show: setNote,
  }
  /** Its program is beside Atrium, and it is one of the tools. */
  const has = (kind: string) =>
    !!launch?.tools.some((tool) => tool.kind === kind && tool.status === 'ready')
  const outfits = useOutfits({ ...maker, there: has('outfits') })
  const clothing = useClothing({ ...maker, there: has('clothing') }, popup?.kind === 'clothing')
  const looks = useLooks({ ...maker, there: has('looks') }, popup?.kind === 'looks')
  /** What Tools says about one of these windows if nothing waits for the user. */
  const calm = (used: boolean | undefined): Waits | undefined =>
    !current
      ? { status: 'Deploy first', text: 'It looks at the mods that are in the game', calm: true }
      : used
        ? { status: 'In the game', text: 'All that you chose there is saved', calm: true }
        : used === false
          ? { status: 'Not used yet', text: 'Press Run to see what it does', calm: true }
          : undefined
  /** What waits in a window that makes a mod for people. */
  const people = (
    { is, failed, used }: typeof clothing | typeof looks,
    what: string,
  ): Waits | undefined =>
    is?.needed
      ? {
          status: 'Not saved yet',
          text: 'Something changed since the last save. Press Run, then Save and deploy',
          news: what + ' not saved yet',
        }
      : failed
        ? {
            status: 'Did not work',
            text: `In your last game: ${failed}`,
            news: what + ' that did not work',
          }
        : calm(used)
  const waits: Record<string, Waits | undefined> = {
    outfits: outfits.waits ?? calm(outfits.used),
    clothing: people(clothing, 'clothes'),
    looks: people(looks, 'looks'),
  }
  /** Why Skyrim and the tools cannot start now. */
  const held = deploy.run ? HOLDS[deploy.run.kind] : outfits.building ? BUILDING : undefined
  const busy = working || !!collections.work
  const health = useHealth({
    api: props.problems,
    nexus,
    profile: saved,
    open: page === 'problems',
    busy:
      busy ||
      collections.installing ||
      moving ||
      starting.length > 0 ||
      jobs.some((job) => !job.failed),
    playing: live.some((run) => run.game),
    since,
    save,
    show: setNote,
  })

  // Opening Atrium: the library first, then what the last deploy left behind.
  const { check } = deploy
  const checking = useRef(check)
  checking.current = check
  const begin = useCallback(async () => {
    const first = await open()
    if (!first) return
    if (!pick(first)?.rows.length) setPage('library')
    if (deployment) void checking.current()
  }, [open, deployment])
  useEffect(() => void begin(), [begin])
  // Lists remember their place only as long as this is open, so each test starts without it.
  useEffect(() => () => left.clear(), [])
  useEffect(keepFocus, [])

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme
  }, [theme])
  const { zoom } = props
  useEffect(() => {
    if (!zoom) return
    // A window that cannot do it stays as it is.
    void zoom(size).catch(() => {})
    let timer: ReturnType<typeof setTimeout>
    // Only when it is still. Before that, the page can have its old size.
    const measure = () => {
      clearTimeout(timer)
      timer = setTimeout(() => setWidth(innerWidth * size), 200)
    }
    measure()
    const press = (e: KeyboardEvent) => {
      const next = (e.ctrlKey || e.metaKey) && !e.altKey && resized(size, e.key)
      if (!next) return
      e.preventDefault()
      if (sizesFor(innerWidth * size).includes(next)) setSize(next)
    }
    addEventListener('resize', measure)
    document.addEventListener('keydown', press)
    return () => {
      clearTimeout(timer)
      removeEventListener('resize', measure)
      document.removeEventListener('keydown', press)
    }
  }, [zoom, size, setSize])

  // Works out files and load order again after every save.
  const id = saved?.id
  const revision = saved?.revision
  useEffect(() => {
    if (!preview || !id || revision === undefined) return
    let wanted = true
    const own = { id, revision }
    void (async () => {
      const next = await preview.inspect({ target: own, draft: null })
      if (!wanted) return
      setReport({ ...next, id })
      if (!next.analysis) {
        setFiles([])
        setPlugins(undefined)
        return
      }
      const analysis = next.analysis.id
      const [list, shared] = await Promise.all([
        preview.plugins(analysis, own, null),
        conflictFiles(preview, analysis, () => wanted),
      ])
      if (!wanted) return
      setPlugins(list)
      setFiles(shared)
    })().catch(async (err) => {
      // A save can have changed the profile meanwhile, and then this runs again. After the update
      // of a deploy only the library knows it.
      const stale = failure(err).code === 'STALE_PROFILE'
      const now = stale ? perform({ type: 'load' }).then((next) => pick(next)!) : save()
      const latest = await now.catch(() => own)
      if (!wanted || latest.revision !== revision) return
      const actions = [{ label: 'Try again', go: again }]
      const text = failure(err).message
      setNote({ kind: 'cross', title: 'Can’t check the mods', text, actions })
    })
    return () => {
      wanted = false
    }
  }, [preview, id, revision, checks, again, save, perform])
  // Nothing of another profile may show up in this one.
  useEffect(() => {
    setFiles([])
    setPlugins(undefined)
    setReport(undefined)
    setPast([])
    setTurns([])
    setNote((note) => (note === asking.current ? null : note))
  }, [id])

  /** Works on the open profile unless there is another. */
  const act = useCallback(
    async (action: LaunchAction, other?: Target) => {
      const own = other ?? (await save())
      const next = await launcher!(own, action)
      if (next && !other) setLaunch({ ...next, profile: own.id })
      return next
    },
    [launcher, save],
  )
  // Which tools there are depends on the mods that are on, and on what is deployed.
  const still = !busy && !collections.installing && !jobs.some((job) => !job.failed)
  const loaded = useRef('')
  useEffect(() => {
    if (!launcher || !id || (!still && loaded.current === id)) return
    loaded.current = id
    act({ type: 'status' }).catch(() => {
      // The screens that need it say what is missing.
    })
  }, [launcher, id, revision, installed, still, act])
  // Tools that came with Atrium are in the list from the start. Whoever removes one keeps it off.
  useEffect(() => {
    const given = asked.programs ?? []
    const mine = (launch?.offers ?? []).map(({ kind }) => kind).filter((kind) => kind in BESIDE)
    const kinds = mine.filter((kind) => !given.includes(kind))
    if (!still || !kinds.length) return
    setAsked({ ...asked, programs: [...given, ...kinds] })
    act({ type: 'setUpTools', kinds }).catch(() => {
      // They are still behind the button Add tool.
    })
  }, [still, launch, asked, setAsked, act])
  /** Asks once for each tool and profile, when nothing else is said or done. Only an answer counts. */
  useEffect(() => {
    if (!still || !id || launch?.profile !== id) return
    const known = asked[id] ?? []
    const others = launch.offers?.filter(({ kind }) => !(kind in BESIDE)) ?? []
    // Outfit builder finds BodySlide itself, and hardly needs it.
    const spare = has('outfits') ? ['bodyslide', 'outfitstudio'] : []
    const offers = others.filter(({ kind }) => ![...known, ...spare].includes(kind))
    // Its mod can go while the question is there.
    if (!offers.length) return setNote((note) => (note === asking.current ? null : note))
    if (note) return
    const kinds = offers.map(({ kind }) => kind)
    const answer = () => {
      setAsked({ ...asked, [id]: [...known, ...kinds] })
      setNote(null)
    }
    asking.current = setUpNote(
      offers,
      () => {
        answer()
        act({ type: 'setUpTools', kinds }).catch((err) =>
          setNote({ kind: 'cross', title: 'Can’t set this up', text: failure(err).message }),
        )
      },
      answer,
    )
    setNote(asking.current)
  }, [still, note, id, launch, asked, setAsked, act])

  const see = (kind: string) => () => {
    setNote(null)
    setPopup({ kind, note: null })
  }
  useReport({
    tools: [
      {
        ...{ name: 'NPC clothing', got: 'had new clothes' },
        ...{ of: clothing, open: see('clothing') },
      },
      { name: 'NPC looks', got: 'had a look', of: looks, open: see('looks') },
    ],
    free: still && !note && !popup,
    show: setNote,
  })
  useEdited({
    desk: props.desk,
    free: still && !note && !!id && !live.length && !starting.length,
    variants: () => now.current.data!.variants,
    save,
    reload: () => perform({ type: 'load' }),
    show: setNote,
  })

  const programs = usePrograms({
    desk: props.desk,
    launch: launch?.profile === id ? launch : undefined,
    profile: saved && target(saved),
    variants: data?.variants ?? NONE,
    free: still && !!id && !live.length && !starting.length && !deploy.run,
    note,
    asked: asked.programs ?? NONE,
    answer: useCallback(
      (id) => setAsked({ ...asked, programs: [...(asked.programs ?? []), id] }),
      [asked, setAsked],
    ),
    show: setNote,
    act,
    start: (id) => attempt(id, () => start(id, { type: 'runTool', id })),
    rows: () => latest().rows,
    turnOff,
    deploy: (after) => deploy.before(after),
    browse: (page) => {
      setNote(null)
      go('browse', String(page))
    },
  })

  const sorts = useRef(0)
  /** Shows the new order at once. Only the answer to the last one counts. */
  async function sortList(ids: string[]) {
    const turn = ++sorts.current
    setLaunch(
      (old) => old && { ...old, tools: ids.map((id) => old.tools.find((t) => t.id === id)!) },
    )
    try {
      const next = await launcher!(await save(), { type: 'orderTools', ids })
      if (next && turn === sorts.current) setLaunch((old) => ({ ...next, profile: old?.profile }))
    } catch (err) {
      await act({ type: 'status' })
      throw err
    }
  }

  /** The open profile with every change so far, also those that React did not draw yet. */
  function latest() {
    const own = pick(now.current.data!)!
    const { draft } = now.current
    return draft?.id === own.id ? { ...own, ...draft } : own
  }
  function turnOff(id: string) {
    const rows = latest().rows.map((r) => (r.variantId === id ? { ...r, enabled: false } : r))
    change({ rows })
  }
  function change({ sections, ...next }: Partial<Draft> & { sections?: Section[] }) {
    const old = latest()
    const rows = next.rows ?? old.rows
    const policy = policyForRows(next.policy ?? old.policy, rows, now.current.data!.variants)
    const same = sameRows(rows, old.rows) && samePolicy(policy, old.policy)
    if (same && !sections) return
    const step = { rows: old.rows, policy: old.policy, sections: headings.latest(), page, view }
    setPast((past) => [...past.slice(-99), step])
    if (!same) {
      state.edit({ rows, policy })
      deploy.forgive()
    }
    if (sections) void headings.write(sections)
  }
  // A version can have left the library since then.
  const isThere = (step: Step) => step.rows.every((row) => variants.has(row.variantId))
  function undo() {
    const steps = past.filter(isThere)
    const step = steps.pop()
    setPast(steps)
    if (!step) return
    state.edit({ rows: step.rows, policy: step.policy })
    if (step.sections && step.sections !== headings.latest()) void headings.write(step.sections)
    setView(step.view)
    go(step.page)
  }
  const undoing = useRef(undo)
  undoing.current = undo
  useEffect(() => {
    if (!['mods', 'conflicts', 'problems'].includes(page)) return
    const press = (e: KeyboardEvent) => {
      const typing = (e.target as Element).closest?.('input, select, textarea, dialog')
      const undoes =
        (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'z'
      if (!undoes || typing) return
      e.preventDefault()
      undoing.current()
    }
    document.addEventListener('keydown', press)
    return () => document.removeEventListener('keydown', press)
  }, [page])

  // Ctrl+F goes to the search of what is open, since the one of the browser is off.
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      const searches =
        (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f'
      if (!searches || e.defaultPrevented) return
      e.preventDefault()
      const top = [...document.querySelectorAll('dialog')].at(-1) ?? document
      const all = top.querySelectorAll<HTMLInputElement>('[type=search]')
      const search = [...all].find((one) => !one.closest('[hidden]'))
      search?.focus()
      search?.select()
    }
    document.addEventListener('keydown', press)
    return () => document.removeEventListener('keydown', press)
  }, [])

  // A button that is off while it works loses the focus, and gets it back afterwards.
  useEffect(() => {
    let last: Element | null = null
    const forget = () => (last = null)
    const keep = (e: FocusEvent) => (last = e.target as Element)
    const watch = new MutationObserver(() => {
      if (document.activeElement === document.body && last?.matches(':enabled'))
        (last as HTMLElement).focus()
    })
    watch.observe(document.body, { subtree: true, attributeFilter: ['disabled'] })
    document.addEventListener('pointerdown', forget, true)
    document.addEventListener('focusin', keep)
    return () => {
      watch.disconnect()
      document.removeEventListener('pointerdown', forget, true)
      document.removeEventListener('focusin', keep)
    }
  }, [])

  /** Installs these archives. One that failed before gets another try. */
  const receive = useCallback(
    (offers: Offer[]) => {
      if (!offers.length) return
      setStarted(true)
      setJobs((jobs) => {
        const same = (a: Offer) => (b: Offer) =>
          a.site || b.site
            ? a.site === b.site
            : !!a.nexus && a.nexus.modId === b.nexus?.modId && a.nexus.fileId === b.nexus.fileId
        const news = offers.filter((offer) => !jobs.some((j) => !j.failed && same(offer)(j)))
        return [...jobs.filter((job) => !job.failed || !news.some(same(job))), ...news]
      })
    },
    [setStarted],
  )
  const knowing = useRef(nexus.know)
  knowing.current = nexus.know
  const arrived = useRef(collections.arrived)
  arrived.current = collections.arrived
  useEffect(() => {
    if (!props.nexus) return
    const sub = props.nexus.collected((id) => void arrived.current(id).catch(notSaved))
    return () => void sub.then((stop) => stop())
  }, [props.nexus, notSaved])
  const collecting = useRef<typeof collections.add>(undefined)
  collecting.current = page === 'collections' && collections.ready ? collections.add : undefined
  const browsed = useRef(false)
  browsed.current ||= page === 'browse'
  useEffect(() => {
    if (!library) return
    const sub = library.drop((result) => {
      const offers =
        'Ok' in result
          ? result.Ok.map((offer) => knowing.current(offer, now.current.data?.variants ?? []))
          : []
      // Nothing can be dropped behind a window, but downloads end whenever they want.
      const behind = document.querySelector('dialog[open]:not(.at-versions, .at-inst)')
      const loaded = offers.some((offer) => offer.nexus || offer.site)
      if (behind && !loaded) return
      if ('Ok' in result) {
        // Downloads that belong to a collection never come here.
        if (collecting.current && !loaded)
          void collecting.current(offers).then(({ mods, error }) => {
            if (mods.length) receive(mods)
            else if (error) setNote({ kind: 'cross', title: 'Can’t add this', text: error })
          })
        else receive(offers)
      } else setNote({ kind: 'cross', title: 'Can’t import this', text: result.Err.message })
    })
    return () => void sub.then((stop) => stop())
  }, [library, receive, now])
  /** Asks for archives, and says whether there are any. */
  async function offer() {
    try {
      const offers = await library!.choose()
      receive(offers)
      return offers.length > 0
    } catch (err) {
      setNote({ kind: 'cross', title: 'Can’t import this', text: failure(err).message })
      return false
    }
  }

  // Nothing may be lost when the window closes.
  useEffect(
    () =>
      onCloseGuard?.((close) => {
        if (busy || locked.current.settings || locked.current.import) {
          const text = 'Wait until it is done, or cancel it. Then close Atrium.'
          setNote({ kind: 'warning', title: 'Atrium is still working', text })
          return true
        }
        if (!now.current.draft) return false
        void save().then(close, notSaved)
        return true
      }),
    [onCloseGuard, busy, now, save, notSaved],
  )
  // Windows reloads the page on F5 and from the right-click menu.
  useEffect(() => {
    const ask = (event: BeforeUnloadEvent) => {
      const { settings, import: adding } = locked.current
      if (now.current.draft || busy || settings || adding) event.preventDefault()
    }
    window.addEventListener('beforeunload', ask)
    return () => window.removeEventListener('beforeunload', ask)
  }, [now, busy])

  if (!data || !saved || !profile)
    return (
      <div className="at-first" aria-busy={!failed}>
        {failed ? (
          <Rescue failed={failed} desk={props.desk} open={() => void begin()} />
        ) : (
          <Empty late text="Opening your library" />
        )}
      </div>
    )

  /** Changes the mods of these profiles. */
  async function editRows(profileIds: string[], turn: (rows: Row[]) => Row[]) {
    await collections.settling.current
    const { profiles, variants, selectedId } = now.current.data!
    if (profileIds.includes(selectedId!)) {
      change({ rows: turn(latest().rows) })
    }
    const others = profiles.filter((p) => p.id !== selectedId && profileIds.includes(p.id))
    if (!others.length) return
    const saves = others.map((p): Action => {
      const rows = turn(p.rows)
      return {
        type: 'save',
        target: target(p),
        rows,
        policy: policyForRows(p.policy, rows, variants),
      }
    })
    // Saving a profile also opens it, so this one is opened again.
    await perform(...saves, { type: 'select', id: selectedId! }).catch(notSaved)
  }

  /** Gives mods to profiles in their newest version or in the one named. Null takes them out. */
  function assign(profileIds: string[], modIds: string[], version?: string | null) {
    const { variants } = now.current.data!
    const family = new Map(variants.map((v) => [v.id, v.modId]))
    return editRows(profileIds, (rows) =>
      modIds.reduce((rows, modId) => {
        const own = (row: Row) => family.get(row.variantId) === modId
        if (version === null) return rows.filter((row) => !own(row))
        // The newest version comes first.
        const variantId = version ?? variants.find((v) => v.modId === modId && !isProgram(v))?.id
        if (!variantId || isProgram({ id: variantId })) return rows
        if (!rows.some(own)) return [...rows, { variantId, enabled: true }]
        return rows.map((row) => (own(row) ? { ...row, variantId } : row))
      }, rows),
    )
  }

  /** Turns on the mods from these pages in the open profile, and one version of each of the others. */
  using.current = (pages, versions = []) => {
    const all = withPages(now.current.data!.variants, nexus.sources)
    const variants = all.filter((v) => !isProgram(v))
    const family = new Map(variants.map((v) => [v.id, v.modId]))
    const rows = [...latest().rows]
    for (const page of pages) {
      const own = [
        ...new Set(variants.filter((v) => nexusId(v.archive) === page).map((v) => v.modId)),
      ]
      const at = rows.findIndex((row) => own.includes(family.get(row.variantId)!))
      const on = rows.some((row) => row.enabled && own.includes(family.get(row.variantId)!))
      // One page can have several mods. Problems says it if none of them is on.
      if (on || own.length !== 1) continue
      if (at >= 0) rows[at] = { ...rows[at], enabled: true }
      else rows.push({ variantId: variants.find((v) => v.modId === own[0])!.id, enabled: true })
    }
    for (const found of versions) {
      const same = found.filter((v) => !isProgram(v))
      if (!same.length) continue
      const [{ id, modId }] = same
      // Only the person knows which one of several mods is meant.
      if (same.some((v) => v.modId !== modId)) continue
      const at = rows.findIndex((row) => family.get(row.variantId) === modId)
      const now = same.find((v) => v.id === rows[at]?.variantId)?.id ?? id
      if (at < 0) rows.push({ variantId: now, enabled: true })
      else rows[at] = { ...rows[at], variantId: now, enabled: true }
    }
    change({ rows })
  }

  /** Offers the ZIPs that the library kept of these versions. */
  async function reinstall(ids: string[]) {
    const offers: Offer[] = []
    const failed: string[] = []
    let text = ''
    for (const id of ids) {
      const { modId, name, version, author, category, archive } = variants.get(id)!
      const about = { name, version, author, category }
      const own = { as: modId, about, stored: true, choices: archive?.choices }
      try {
        offers.push({ ...(await library!.reinstall(id)), ...own })
      } catch (err) {
        failed.push(name)
        text = failure(err).message
      }
    }
    if (failed.length) setNote({ kind: 'cross', title: `Can’t reinstall ${list(failed)}`, text })
    receive(offers)
  }

  const fixes = fixesOf({
    ...{ variants, plugins, nexus, updates, latest, change, go, reinstall },
    tools: launch?.tools ?? [],
    running,
    held,
    run: (id) => void run(id),
    recover: () => void deploy.check(),
    update: () => void deploy.update().then(health.again),
    find: () => void findGame(),
    report: () => void showRun(),
    settings: (name) => opener('settings', SAVES + name)?.(),
    async unclash(one, other) {
      try {
        await props.problems!.setClash(one, other, false)
      } catch (err) {
        setNote({ kind: 'cross', title: 'Can’t take this back', text: failure(err).message })
      }
      health.again()
    },
  })
  /** Shows a tool, or Skyrim as `game`, as starting until this is done. */
  async function attempt(tool: string, task: () => Promise<unknown>) {
    if (running.includes(tool) || begun.current.has(tool) || deploy.works()) return
    begun.current.add(tool)
    setStarting((all) => [...all, tool])
    setNote(null)
    try {
      await task()
    } catch (err) {
      const { message } = failure(err)
      const title = tool === 'game' ? 'Can’t launch' : 'Can’t run this tool'
      setNote({ kind: 'cross', title, text: message })
    } finally {
      begun.current.delete(tool)
      setStarting((all) => all.filter((t) => t !== tool))
    }
  }
  async function start(tool: string, action: LaunchAction) {
    if (await act(action)) ran(tool)
  }
  const ran = (tool: string) =>
    setRuns({ ...runs, [profile!.id]: { ...runs[profile!.id], [tool]: Date.now() } })
  /** What a button does that opens the window of a tool, maybe at one place or person. Without the
   * tool, nothing. */
  const opener = (kind: string, at?: string, who?: Chosen) =>
    launch?.tools.some((tool) => tool.kind === kind && tool.status === 'ready')
      ? () => setPopup({ kind, at, who, note })
      : undefined
  const run = (id: string) => {
    const tool = launch?.tools.find((tool) => tool.id === id)
    if (!tool || !isOwn(tool)) return programs.run(id)
    ran(id)
    opener(tool.kind!)?.()
  }
  /** Starts Skyrim, once it has the files of the profile, or `bare` without them. */
  async function play(bare = false) {
    const launchIt = async (state: LaunchState) => {
      setLaunching(true)
      try {
        await start('game', { type: 'runGame', skse: !!state.game?.skse, screen: screen() })
      } finally {
        setLaunching(false)
      }
    }
    let [first, made] = [false, false]
    await attempt('game', async () => {
      await outputs()
      const state = (await act({ type: 'check' }))!
      const { checks } = state
      const own = checks.filter((c) => FOLDER.includes(c.label) && c.level !== 'ok')
      const blocked = own.filter((c) => c.level === 'blocked').length
      const other = checks.find((c) => c.level === 'blocked' && !own.includes(c))
      if (other) return setNote(cannotLaunch(other, state.blockers - blocked))
      first = !bare && (blocked > 0 || (own.length > 0 && !off))
      // What Atrium made of the mods can be older than them.
      made = !bare && !first && !off && !!current && Object.keys(waits).some(has)
      if (!first && !made) await launchIt(state)
    })
    // SKSE can be one of the mods, so it is only there after that.
    const after = () => attempt('game', async () => launchIt((await act({ type: 'status' }))!))
    if (first) await deploy.before(after)
    else if (made) await deploy.update(after)
  }
  function cannotLaunch({ label, detail }: Check, blockers: number): Note {
    const known = health.problems?.find((p) => p.level === 'blocked' && p.text === detail)
    const problem = known ?? {
      ...{ key: label, level: 'hint' as const, title: label, text: detail },
      ...{ files: [], mods: [], fix: null, silenced: false },
    }
    const way = fixes.wayOf(problem)
    const help = way && !way.off && !way.choices ? way : undefined
    const solve = async () => {
      setNote(null)
      await tellSolved(props.desk, profile!.id, [[problem, help!]])
      await help!.go()
    }
    const all = { label: blockers > 1 ? 'Show all' : 'Open Problems', go: () => go('problems') }
    const named = PLUGIN.test(label) || label.includes('/')
    return {
      kind: 'cross',
      title: 'Can’t launch' + (blockers > 1 ? `, ${count(blockers, 'problem')}` : ''),
      text: known ? `${known.title}. ${detail}` : named ? `${label}: ${detail}` : detail,
      actions: [
        ...(help ? [{ label: help.label, go: solve }] : []),
        ...(help && blockers < 2 ? [] : [all]),
      ],
    }
  }
  async function findGame() {
    const actions = [{ label: 'Open Settings', go: () => go('settings', 'Game') }]
    const title = 'Can’t find Skyrim'
    try {
      const state = await act({ type: 'detect' })
      if (state?.game?.valid) return again()
      const text = 'It is in none of the Steam libraries. Choose its folder yourself.'
      setNote({ kind: 'cross', title, text, actions })
    } catch (err) {
      setNote({ kind: 'cross', title, text: failure(err).message, actions })
    }
  }

  const changes =
    current && deployed?.id === saved.id ? changesOf(profile.rows, variants, deployed) : undefined
  const purge = () => void deploy.purge()
  const nothing = hasFiles(installed) ? undefined : 'Nothing is deployed'
  const tools = sortTools(launch?.tools ?? [], pins.includes(PURGE))
  const off = !deployment
    ? 'Open the desktop app to deploy.'
    : !profile.rows.length && !hasFiles(installed)
      ? 'This profile has no mods.'
      : outfits.building
        ? BUILDING
        : undefined
  const beside = tools
    .filter((tool) => tool.pinned)
    .map((tool) =>
      tool.id === PURGE
        ? {
            ...tool,
            mark: <Icon name="purge" />,
            busy: deploy.run?.kind === 'purge',
            go: purge,
            off: held ?? nothing,
          }
        : {
            ...tool,
            mark: <Mark tool={tool} />,
            busy: running.includes(tool.id),
            off: isOwn(tool) ? undefined : held,
            go: () =>
              ['missing', 'undeployed'].includes(tool.status)
                ? go('tools', tool.id)
                : void run(tool.id),
          },
    )
  /** What a window with rules for people needs. */
  const frame = {
    name: saved.name,
    off: running.includes('game') ? 'Close Skyrim to save this.' : (held ?? off),
    percent: deploy.run?.percent,
    deploy: current ? undefined : () => void deploy.press(),
    supply: (page: number, name: string) => {
      const files = ownFiles(data.variants).get(page) ?? []
      if (!files.some(({ id }) => on.has(id)))
        return (
          <Quick
            {...{ nexus, name, id: page }}
            mark={files.length ? 'In library' : ''}
            idle
            className="at-btn t-strong primary"
          />
        )
      // It is in the game and still does nothing, such as one for another version of Skyrim.
      const why = done ? undefined : (held ?? off)
      return (
        <button
          className="at-btn t-strong primary"
          disabled={!!why}
          {...hint(why)}
          onClick={() => (done ? go('browse', String(page)) : void deploy.press())}
        >
          {done ? `Look at ${name}` : `Deploy ${name}`}
        </button>
      )
    },
    browse: () => go('browse', popup?.kind),
    close: () => setPopup(undefined),
  }
  const settings = {
    launch,
    installed,
    act,
    purge,
    working,
    choose:
      deployment &&
      (async () => {
        const next = await deployment.choose()
        if (next) setInstalled(next)
        deploy.forgive()
      }),
    onGame: again,
    nexus,
    desk: props.desk,
    move,
  }
  const mover = moving && props.desk && (
    <MoveLibrary desk={props.desk} save={save} lock={lock} close={() => setMoving(false)} />
  )
  if (!started && !data.variants.length)
    return (
      <>
        <FirstStart
          {...settings}
          start={() => {
            setStarted(true)
            go('library')
          }}
        />
        {mover}
        <Hints />
      </>
    )
  /** Takes what the library made of a profile. */
  function replace(workspace: Workspace) {
    // Undo would take back something else now.
    setPast([])
    setTurns([])
    state.load(workspace)
  }
  async function endSearch({ profile: id, trial }: Search, off?: string) {
    const stays = installed?.deployed?.id === trial
    let told: Note | null = null
    async function back() {
      await save()
      if (stays) await perform({ type: 'select', id })
      else replace(await props.desk!.ask('endSearch', { trial }))
      if (off) {
        const own = pick(now.current.data!)!
        const rows = own.rows.map((row) =>
          row.variantId === off ? { ...row, enabled: false } : row,
        )
        await perform({ type: 'save', target: target(own), rows, policy: own.policy })
        const title = 'Disabled ' + variants.get(off)!.name
        told = { kind: 'check', title, text: `You can enable it again in the mods of ${own.name}.` }
      }
      if (stays) setEnding(trial)
    }
    await (stays ? turnTo(id, back) : back())
    // What keeps it from being deployed matters more.
    if (told) setNote((note) => (stays && note) || told)
  }
  function openFolder(id: string) {
    props
      .desk!.ask('modFolder', { id })
      .catch((err) =>
        setNote({ kind: 'cross', title: 'Can’t open the folder', text: failure(err).message }),
      )
  }
  const undoable = past.some(isThere)
  const mods = {
    data,
    profile,
    variants,
    conflicts,
    plugins,
    report: report?.id === saved.id ? report : undefined,
    at,
    go,
    change,
    notes,
    editMods: props.desk && setEditing,
    openFolder: props.desk && openFolder,
    openSettings: opener('settings') && ((name: string) => opener('settings', SAVES + name)!()),
  }
  // Behind a window nothing can be pressed, and a deploy can have a question. The offer to set up
  // tools can wait.
  const inside = popup && popup.note !== note && note !== asking.current
  const notice = note && <Notice note={note} close={note.close ?? (() => setNote(null))} />
  return (
    <div className="at-app">
      <Sidebar
        page={page}
        go={(next) => {
          // Pressed again, it leads back from one collection to all of them.
          if (page === next && next === 'collections') collections.choose(undefined)
          go(next)
        }}
        profile={turning?.profile.name ?? profile.name}
        covered={covered}
        waiting={Object.values(waits)
          .flatMap((one) => one?.news ?? [])
          .join(', ')}
        unresolved={unresolved}
        stopping={health.stopping}
        halted={collections.halted}
        deploy={{
          run: deploy.run,
          stopped: deploy.stopped?.kind,
          done,
          off,
          changes: installed && (changes?.total ?? 0),
          press: () => void deploy.press(),
          cancel: deploy.cancel,
        }}
        pins={beside}
        launch={{
          busy: running.includes('game'),
          ready: launching,
          running: live.find((run) => run.game),
          title:
            (installed && !done && !off ? 'Deploy and start Skyrim' : 'Start Skyrim') +
            (game?.skse ? ' with SKSE' : ''),
          go: () => void play(),
        }}
      />
      {covered && <ProfileSwitch profile={turning!.profile} run={deploy.run} />}
      <main hidden={covered}>
        <Guard page={page}>
          {page === 'library' && library && (
            <Library
              {...mods}
              api={library}
              offer={offer}
              assign={assign}
              onGone={(ids) => {
                setPast((all) => all.filter((s) => !s.rows.some((r) => ids.includes(r.variantId))))
              }}
              perform={perform}
              {...{ nexus, updates, shelf, setShelf, reinstall }}
            />
          )}
          {browsed.current && (
            <Guard page="browse" hidden={page !== 'browse'}>
              <Browse
                hidden={page !== 'browse'}
                at={page === 'browse' ? at : undefined}
                nexus={nexus}
                variants={data.variants}
                rows={profile.rows}
                links={data.bookmarks}
                openLink={library?.open}
                perform={perform}
                settings={() => go('settings', 'Downloads')}
                collections={
                  props.collections && {
                    api: props.collections,
                    shelf: collections,
                    runtime,
                    show: () => go('collections'),
                  }
                }
              />
            </Guard>
          )}
          {page === 'downloads' && (
            <Downloads
              nexus={nexus}
              variants={data.variants}
              reinstall={reinstall}
              show={(modId) => {
                setShelf('all')
                go('library', modId)
              }}
              browse={() => go('browse')}
            />
          )}
          {page === 'collections' &&
            (library && props.desk && props.collections ? (
              <Collections
                {...mods}
                shelf={collections}
                desk={props.desk}
                api={props.collections}
                library={library}
                nexus={nexus}
                runtime={runtime}
                edit={editRows}
                save={save}
                receive={receive}
                browse={() => go('browse', 'collections')}
                tell={setNote}
              />
            ) : (
              <Empty text="Open the desktop app to use collections." />
            ))}
          {page === 'logs' && logs && (
            <Logs
              api={logs}
              desk={props.desk}
              reaches={!!installed?.game}
              save={save}
              show={setShown}
            />
          )}
          {page === 'profiles' && (
            <Profiles
              {...mods}
              unresolved={unresolved}
              launch={launch}
              installed={installed}
              changes={done ? 0 : changes?.total || undefined}
              {...{ turnTo, covered, held }}
              perform={perform}
              act={act}
              onPlugins={again}
              desk={props.desk}
              save={save}
              tell={setNote}
            />
          )}
          {page === 'mods' && (
            <Mods
              key={saved.id}
              {...mods}
              changes={changes?.changes}
              {...{ nexus, updates, offer, assign, save, reinstall }}
              problems={props.problems}
              api={library}
              sections={headings.sections}
              arrange={(sections) => void headings.write(sections)}
            />
          )}
          {page === 'plugins' && (
            <Plugins
              key={saved.id}
              {...mods}
              save={(lines) => {
                const own = report?.analysis?.id
                if (own === undefined) return
                void save()
                  .then((target) => preview!.plugins(own, target, lines))
                  .then(
                    (list) => {
                      setPlugins(list)
                      setSorted({})
                    },
                    (err) => {
                      setNote({ kind: 'cross', title: 'Not saved', text: failure(err).message })
                      again()
                    },
                  )
              }}
              refresh={again}
              past={turns}
              setPast={setTurns}
              {...{ loot, nexus }}
              desk={props.desk}
              saveProfile={save}
              load={replace}
              tell={setNote}
            />
          )}
          {page === 'conflicts' && (
            <Conflicts
              key={saved.id}
              {...mods}
              view={view}
              setView={setView}
              undo={undoable ? undo : undefined}
              preview={preview}
            />
          )}
          {page === 'problems' &&
            searches.map((search) => (
              <SearchPanel
                key={search.trial}
                desk={props.desk!}
                search={search}
                profile={saved}
                profiles={data.profiles}
                variants={variants}
                refresh={() => perform({ type: 'load' })}
                ending={ending === search.trial}
                open={async (id) => {
                  await turnTo(id)
                  setEnding(undefined)
                }}
                end={endSearch}
              />
            ))}
          {page === 'problems' &&
            (props.problems ? (
              <Problems
                key={saved.id}
                {...mods}
                health={health}
                fixes={fixes}
                nexus={nexus}
                undo={undoable ? undo : undefined}
                desk={props.desk}
                reaches={!!installed?.game}
                searching={searches.length > 0}
                save={save}
                refresh={() => perform({ type: 'load' })}
              />
            ) : (
              <Empty text="Open the desktop app to check for problems." />
            ))}
          {page === 'tools' && (
            <Tools
              tools={tools}
              offers={launch?.offers ?? []}
              programs={programs}
              at={at}
              pinPurge={(on) => setPins(on ? [PURGE] : [])}
              sort={sortList}
              running={running}
              held={held}
              live={live}
              desk={props.desk}
              runs={runs[saved.id] ?? {}}
              show={props.desk && (({ name }) => void showRun(name))}
              run={(id) => void run(id)}
              purge={{ go: purge, off: nothing, busy: working }}
              act={act}
              waits={waits}
              everybody={clothing.is?.npcs ?? looks.is?.plan?.npcs ?? []}
              tags={clothing.is?.types.tags ?? looks.is?.kinds.tags ?? {}}
              look={opener}
            />
          )}
          {page === 'settings' && (
            <Settings
              at={at}
              {...{ ...settings, theme, setTheme, save, replace, lock }}
              size={zoom && size}
              sizes={sizes}
              setSize={setSize}
              variants={data.variants}
              profile={profile!.id}
              monitor={props.monitor}
              refresh={() => perform({ type: 'load' })}
            />
          )}
        </Guard>
      </main>
      <Hints />
      {mover}
      {editing && (
        <EditMods
          mods={editing.map((id) => data.variants.find((v) => v.modId === id)!)}
          notes={notes}
          edit={async (change) => {
            await edit(change)
            const { name, author, category } = change
            if ([name, author, category].some((v) => v !== undefined))
              await perform({ type: 'load' })
          }}
          close={() => setEditing(null)}
        />
      )}
      {popup && (
        <Guard
          key={popup.kind}
          title={{ ...TOOLS, settings: 'Mod settings' }[popup.kind as keyof typeof BESIDE]}
          close={() => setPopup(undefined)}
        >
          {popup?.kind === 'outfits' && (
            <Outfits
              outfits={outfits}
              wardrobe={clothing}
              name={saved.name}
              off={running.includes('game') ? 'Close Skyrim to build outfits.' : (held ?? off)}
              percent={frame.percent}
              deploy={current ? undefined : () => void deploy.press()}
              update={current && !done ? () => void deploy.press() : undefined}
              browse={frame.browse}
              resolve={() => go('conflicts')}
              looks={opener('looks')}
              clothes={opener('clothing') && ((name) => opener('clothing', `clothes:${name}`)!())}
              close={() => setPopup(undefined)}
            >
              {inside && notice}
            </Outfits>
          )}
          {popup?.kind === 'clothing' && (
            <Clothing clothing={clothing} who={popup.who} at={popup.at} open={opener} {...frame}>
              {inside && notice}
            </Clothing>
          )}
          {popup?.kind === 'looks' && (
            <Looks looks={looks} who={popup.who} open={opener} {...frame}>
              {inside && notice}
            </Looks>
          )}
          {popup?.kind === 'settings' && props.desk && (
            <ModSettings
              key={saved.id}
              at={popup.at}
              desk={props.desk}
              profile={saved}
              others={data.profiles.filter(({ id }) => id !== saved.id)}
              installed={installed}
              off={running.includes('game') ? 'Close Skyrim to save your changes.' : held}
              deploy={{
                off: held ?? off,
                go: (at = popup.at) => {
                  setPopup(undefined)
                  void deploy.before(() => setPopup({ ...popup, at, note: null }))
                },
              }}
              save={save}
              refresh={() => perform({ type: 'load' })}
              repaired={health.again}
              tell={setNote}
              supply={frame.supply}
              close={() => setPopup(undefined)}
            >
              {inside && notice}
            </ModSettings>
          )}
        </Guard>
      )}
      {shown && (
        <EventDetails
          first={shown}
          desk={props.desk!}
          profile={saved}
          profiles={data.profiles}
          runs={live}
          refresh={() => perform({ type: 'load' })}
          save={save}
          tell={setNote}
          close={() => setShown(undefined)}
        />
      )}
      <div className="at-corner">
        {nexus.walk && <Walk nexus={nexus} walk={nexus.walk} offer={offer} />}
        {library && (
          <Imports
            jobs={jobs}
            setJobs={setJobs}
            api={library}
            nexus={nexus.api}
            {...{ front }}
            lost={(id) => {
              const load = nexus.loads?.find((load) => load.id === id)
              if (load?.site) void sites.openPage(load.site.page)
            }}
            data={data}
            profile={profile}
            save={save}
            refresh={() => perform({ type: 'load' })}
            assign={assign}
            tell={(told) =>
              // That all is well with one archive must not hide what is wrong with another.
              setNote((note) => (told.kind === 'check' && note?.kind === 'cross' ? note : told))
            }
            lock={(on) => {
              locked.current.import = on
            }}
          />
        )}
        <SettingUp task={programs.task} />
        {!inside && notice}
      </div>
      {collections.asked && (
        <InstallCollection
          shelf={collections}
          nexus={nexus}
          profiles={data.profiles}
          runtime={runtime}
          settings={() => go('settings', 'Downloads')}
        />
      )}
    </div>
  )
}
