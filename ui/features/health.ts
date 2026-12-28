import { useCallback, useEffect, useRef, useState } from 'react'
import type { Problem, ProblemsApi } from '../problems'
import type { Profile, Target } from '../types'
import { failure, type Failure } from './failure'
import type { Note } from './Notice'

/** The problems of a profile, and what its mods need. Both go on while other pages are open. */
export function useHealth({
  api,
  profile,
  open,
  since,
  save,
  show,
}: {
  api: ProblemsApi | undefined
  /** The open profile as it is saved. */
  profile: Profile | undefined
  /** Whether Problems is on screen. Nothing is checked before that. */
  open: boolean
  /** Changes when something outside of the profile does that problems depend on. */
  since: unknown
  /** Saves what is open and says which profile that is. */
  save: () => Promise<Target>
  show: (note: Note) => void
}) {
  /** The last answer, which stays on screen during the next check. */
  const [found, setFound] = useState<{ id: string; list: Problem[] }>()
  const [failed, setFailed] = useState<Failure>()
  const [checking, setChecking] = useState(false)
  const [tries, setTries] = useState(0)
  const again = useCallback(() => setTries((n) => n + 1), [])
  const last = useRef(Promise.resolve())
  const turn = useRef(0)
  const id = profile?.id
  const revision = profile?.revision
  useEffect(() => {
    if (!api || !open || !id || revision === undefined) return
    const own = ++turn.current
    const wanted = () => turn.current === own
    setChecking(true)
    // A check can take minutes, so one that is out of date by its turn does not even start.
    last.current = last.current.then(async () => {
      if (!wanted()) return
      try {
        const list = await api.list({ id, revision })
        if (!wanted()) return
        setFound({ id, list })
        setFailed(undefined)
      } catch (err) {
        if (wanted()) setFailed(failure(err))
      }
      if (wanted()) setChecking(false)
    })
  }, [api, open, id, revision, tries, since])
  useEffect(() => {
    if (!api) return
    const sub = api.ended(again)
    return () => void sub.then((stop) => stop())
  }, [api, again])

  const [learning, setLearning] = useState<{ done: number; total: number; stopping?: boolean }>()
  useEffect(() => {
    if (!api) return
    const sub = api.progress((done, total) => setLearning((now) => now && { ...now, done, total }))
    return () => void sub.then((stop) => stop())
  }, [api])
  /** Asks Nexus Mods what the mods of this profile need. */
  async function learn() {
    if (learning || !profile) return
    setLearning({ done: 0, total: 0 })
    try {
      const own = new Set(profile.rows.map((row) => row.variantId))
      const sources = await api!.learn(profile.id)
      if (sources && !sources.some((source) => own.has(source.variantId)))
        show({
          kind: 'warning',
          title: 'Nothing to check',
          text: 'Atrium does not know of any mod in this profile that it is from Nexus Mods.',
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
  return {
    /** Undefined until the first check of this profile is done. */
    problems: found && found.id === id ? found.list : undefined,
    failed,
    checking,
    again,
    silence,
    learning,
    learn,
    stop() {
      setLearning((now) => now && { ...now, stopping: true })
      api!.stop().catch(() => setLearning((now) => now && { ...now, stopping: false }))
    },
  }
}
export type Health = ReturnType<typeof useHealth>
