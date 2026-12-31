import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { read, useKept } from '../kept'
import type { Problem, ProblemsApi } from '../problems'
import type { Profile, Target } from '../types'
import { failure, type Failure } from './failure'
import type { Source } from '../nexus'
import type { Nexus } from './nexus'
import type { Note } from './Notice'

/** How long nothing may change before a check, so that many changes make only one. */
const PAUSE = 1000
/** How long a check waits after something else needed the library. */
const LATER = 3000
const HOUR = 60 * 60 * 1000
/** How long an answer of Nexus Mods counts. */
const WEEK = 7 * 24 * HOUR
/** The same as `NEEDS_AT_ONCE` in the desktop. */
const AT_ONCE = 15
const nameOf = ({ modId, variantId }: Source) => modId + ':' + variantId

/** The problems of a profile, and what its mods need. Both go on while other pages are open. */
export function useHealth({
  api,
  nexus: { account, problem: offline, sources },
  profile,
  open,
  busy,
  playing,
  since,
  save,
  show,
}: {
  api: ProblemsApi | undefined
  nexus: Nexus
  /** The open profile as it is saved. */
  profile: Profile | undefined
  /** Whether Problems is on screen. */
  open: boolean
  /** Something goes on that the person waits for. A check starts after it. */
  busy: boolean
  /** Skyrim runs, so only the person starts a check. */
  playing: boolean
  /** Changes when something outside of the profile does that problems depend on. */
  since: unknown
  /** Saves what is open and says which profile that is. */
  save: () => Promise<Target>
  show: (note: Note) => void
}) {
  /** The last answer, which stays on screen during the next check. */
  const [found, setFound] = useState<{ id: string; list: Problem[] }>()
  const [failed, setFailed] = useState<{ id: string; error: Failure }>()
  const [checking, setChecking] = useState(false)
  const [tries, setTries] = useState(0)
  const id = profile?.id
  const revision = profile?.revision
  /** Another one for each state that needs a check, and the last one that had it. */
  const due = useMemo(() => ({}), [api, id, revision, tries, since])
  const done = useRef<object>(undefined)
  /** The person waits for the next check. */
  const asked = useRef(false)
  /** Starts the check that waits for its time. */
  const waiting = useRef<() => void>(undefined)
  const showing = useRef(open)
  showing.current = open
  const again = useCallback(() => {
    asked.current = true
    setChecking(true)
    setTries((n) => n + 1)
  }, [])
  useEffect(() => {
    if (!api || !id || revision === undefined || done.current === due) return
    if (busy || (playing && !asked.current)) return
    let wanted = true
    let timer: ReturnType<typeof setTimeout>
    const plan = (pause: number) => {
      timer = setTimeout(start, pause)
      waiting.current = start
    }
    async function start() {
      clearTimeout(timer)
      waiting.current = undefined
      setChecking(true)
      try {
        const list = await api!.list({ id: id!, revision: revision! })
        if (!wanted) return
        setFound({ id: id!, list })
        setFailed(undefined)
      } catch (err) {
        if (!wanted) return
        const error = failure(err)
        // Something else needed the library.
        if (error.code === 'CANCELLED' || error.code === 'LIBRARY_BUSY') return plan(LATER)
        setFailed({ id: id!, error })
      }
      done.current = due
      asked.current = false
      setChecking(false)
    }
    plan(asked.current || showing.current ? 0 : PAUSE)
    return () => {
      wanted = false
      waiting.current = undefined
      clearTimeout(timer)
      if (!asked.current) setChecking(false)
    }
  }, [api, id, revision, due, busy, playing])
  // Not everything that matters to problems tells when it changes, so look again for the person.
  useEffect(() => {
    if (!open) return
    if (waiting.current) waiting.current()
    else if (!checking) again()
  }, [open])
  useEffect(() => {
    if (!api) return
    const sub = api.ended(() => setTries((n) => n + 1))
    return () => void sub.then((stop) => stop())
  }, [api])

  /** When Nexus Mods was asked about the page of a version, by both. */
  const [known, setKnown] = useKept<Record<string, number>>('needs', {})
  const own = useMemo(() => {
    const rows = new Set(profile?.rows.map((row) => row.variantId))
    return (sources ?? []).filter((source) => rows.has(source.variantId))
  }, [profile?.rows, sources])
  const isOld = (at = 0) => at < Date.now() - WEEK
  const unknown = own.filter((source) => isOld(known[nameOf(source)]))
  function learned(about: Source[]) {
    const kept = Object.entries(read('needs', known)).filter(([, at]) => !isOld(at))
    setKnown(Object.fromEntries([...kept, ...about.map((s) => [nameOf(s), Date.now()])]))
  }
  const [learning, setLearning] = useState<{ done: number; total: number; stopping?: boolean }>()
  const [asking, setAsking] = useState(false)
  /** Why Atrium does not ask by itself for a while. */
  const [refused, setRefused] = useState('')
  const held = useRef(busy)
  held.current = busy
  const isDue = !!api && !!account && !refused && !busy && !learning && unknown.length > 0
  useEffect(() => {
    if (!isDue || asking) return
    const timer = setTimeout(async () => {
      setAsking(true)
      const pages = [...new Set(unknown.map((source) => source.modId))]
      const all = pages.length
      try {
        while (pages.length && !held.current) {
          const some = pages.slice(0, AT_ONCE)
          await api!.ask(some)
          learned(unknown.filter((source) => some.includes(source.modId)))
          pages.splice(0, AT_ONCE)
        }
      } catch (err) {
        setRefused(failure(err).message)
      }
      setAsking(false)
      if (pages.length < all) setTries((n) => n + 1)
    }, PAUSE)
    return () => clearTimeout(timer)
  }, [isDue, asking, own])
  useEffect(() => {
    if (!refused) return
    const timer = setTimeout(() => setRefused(''), HOUR)
    return () => clearTimeout(timer)
  }, [refused])

  useEffect(() => {
    if (!api) return
    const sub = api.progress((done, total) => setLearning((now) => now && { ...now, done, total }))
    return () => void sub.then((stop) => stop())
  }, [api])
  const stopped = useRef(false)
  /** Asks Nexus Mods what all mods of this profile need. */
  async function learn() {
    if (learning || !profile) return
    stopped.current = false
    setLearning({ done: 0, total: 0 })
    try {
      const rows = new Set(profile.rows.map((row) => row.variantId))
      const sources = await api!.learn(profile.id)
      if (!stopped.current) learned(own)
      setRefused('')
      if (sources && !sources.some((source) => rows.has(source.variantId)))
        show({
          kind: 'warning',
          title: 'Nothing to check',
          text: 'Atrium knows no page on Nexus Mods for the mods of this profile. In Library, choose a mod and press Find.',
        })
    } catch (err) {
      show({ kind: 'cross', title: 'Can’t check requirements', text: failure(err).message })
    }
    setLearning(undefined)
    again()
  }
  async function silence({ key }: Problem, silent: boolean) {
    try {
      await api!.silence(await save(), key, silent)
      const turned = (p: Problem) =>
        p.key === key && p.level !== 'blocked' ? { ...p, silenced: silent } : p
      setFound((now) => now && { ...now, list: now.list.map(turned) })
    } catch (err) {
      const title = silent ? 'Can’t hide this' : 'Can’t show this'
      show({ kind: 'cross', title, text: failure(err).message })
    }
  }
  /** Undefined until the first check of this profile is done. */
  const problems = found && found.id === id ? found.list : undefined
  const why = account === null ? 'Sign in to Nexus Mods in Settings.' : refused || offline
  return {
    problems,
    /** How many of them keep Skyrim from starting. */
    stopping: problems?.filter((p) => p.level === 'blocked' && !p.silenced).length ?? 0,
    failed: failed && failed.id === id ? failed.error : undefined,
    checking,
    /** The first check waits for something else. */
    held: busy,
    again,
    silence,
    learning,
    learn,
    /** Why Atrium does not know what some of the mods need. */
    unlearned: unknown.length && !learning && !asking ? why : '',
    stop() {
      stopped.current = true
      setLearning((now) => now && { ...now, stopping: true })
      api!.stop().catch(() => setLearning((now) => now && { ...now, stopping: false }))
    },
  }
}
export type Health = ReturnType<typeof useHealth>
