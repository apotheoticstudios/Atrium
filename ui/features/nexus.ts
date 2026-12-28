import { useCallback, useEffect, useMemo, useState } from 'react'
import type { Account, NexusApi, NexusDetails, NexusFile } from '../nexus'
import type { Metadata, Offer, Progress } from '../types'
import { failure } from './failure'
import { fitting } from './format'
import { useKept } from '../kept'

/** A file of a mod on Nexus Mods. */
export type Wanted = {
  id: number
  file: number
  name: string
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
  // The same ones as `ARCHIVES` in the backend.
  if (own && ['zip', '7z', 'rar', 'exe'].includes(own)) return undefined
  return own
    ? `Atrium cannot import ${own} files.`
    : 'Atrium does not know what kind of file this is.'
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
export type Nexus = ReturnType<typeof useNexus>

/** The account and the download, which both go on while other pages are open. */
export function useNexus(desktop: NexusApi | undefined, receive: (offers: Offer[]) => void) {
  const api = useMemo(() => desktop && remember(desktop), [desktop])
  /** Whether mods with adult content show up. */
  const [adult, setAdult] = useKept('adult', true)
  /** Null if nobody is signed in, and undefined while that is not known. */
  const [account, setAccount] = useState<Account | null>()
  const [problem, setProblem] = useState('')
  const [job, setJob] = useState<Wanted & { progress?: Progress; cancelling?: boolean }>()
  const [failed, setFailed] = useState<Wanted & { message: string }>()
  /** The mod whose files are open in the browser, to be downloaded by hand. */
  const [sent, setSent] = useState<number>()

  const check = useCallback(async () => {
    setProblem('')
    try {
      setAccount(await api?.account())
    } catch (err) {
      setProblem(failure(err).message)
    }
  }, [api])
  useEffect(() => void check(), [check])
  useEffect(() => {
    if (!api) return
    const sub = api.progress((progress) => setJob((job) => job && { ...job, progress }))
    return () => void sub.then((stop) => stop())
  }, [api])

  async function byHand(wanted: Wanted) {
    await api!.open(wanted.id, wanted.file)
    setSent(wanted.id)
  }
  // shortcut: one download at a time, add a queue when Library > Downloads is built
  async function get(wanted: Wanted) {
    if (job) return
    setFailed(undefined)
    setSent(undefined)
    try {
      if (account === null || account?.premium === false) return await byHand(wanted)
      setJob(wanted)
      const offers = await api!.get(wanted.id, wanted.file)
      const nexus = { modId: wanted.id, fileId: wanted.file }
      receive(offers.map((offer) => ({ ...offer, nexus, about: wanted.about, as: wanted.as })))
    } catch (err) {
      const { code, message } = failure(err)
      if (code === 'CANCELLED') return
      if (code !== 'NEXUS_FREE') return setFailed({ ...wanted, message })
      await byHand(wanted).catch((err) => setFailed({ ...wanted, message: failure(err).message }))
    } finally {
      setJob(undefined)
    }
  }
  return {
    api,
    adult,
    setAdult,
    account,
    problem,
    check,
    job,
    failed,
    sent,
    get,
    cancel() {
      setJob((job) => job && { ...job, cancelling: true })
      api!.cancel().catch(() => setJob((job) => job && { ...job, cancelling: false }))
    },
    async signIn(key: string) {
      setAccount(await api!.signIn(key))
      setProblem('')
    },
    async signOut() {
      await api!.signOut()
      setAccount(null)
      setProblem('')
    },
  }
}
