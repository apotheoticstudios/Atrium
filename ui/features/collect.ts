import { useCallback, useEffect, useRef, useState } from 'react'
import type { Collection, CollectionsApi, Comparison, Member, Remark } from '../collections'
import type { Load } from '../nexus'
import type { Desk } from '../requests'
import type { LibraryApi, Offer, Profile, Progress, Row, Variant, Workspace } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'
import { isOpen, type Nexus, type Wanted } from './nexus'

/** Whether two of them are revisions of one collection. The library decides it the same way. */
export const related = (a: Collection, b: Collection) =>
  a.slug && b.slug
    ? a.slug === b.slug
    : a.info.name === b.info.name && a.info.author === b.info.author
export const pageOf = ({ slug }: Collection) =>
  slug ? 'https://www.nexusmods.com/skyrimspecialedition/collections/' + slug : undefined
export const linkOf = (slug: string, revision: number) =>
  `nxm://skyrimspecialedition/collections/${slug}/revisions/${revision}`

/** How a profile has a mod that is installed. */
export type Has = 'on' | 'off' | 'other' | 'none'
export function reader({ rows }: Profile, variants: Map<string, Variant>) {
  const own = new Map(rows.map((row) => [variants.get(row.variantId)?.modId, row]))
  return ({ versions }: Member): { has: Has; row?: Row } => {
    const row = own.get(variants.get(versions[0])?.modId)
    if (!row) return { has: 'none' }
    return { has: row.variantId !== versions[0] ? 'other' : row.enabled ? 'on' : 'off', row }
  }
}
/** Gives a profile these mods the way the collection has them. */
export const restored = (rows: Row[], mods: Member[], variants: Map<string, Variant>) =>
  mods
    .flatMap(({ versions }) => versions)
    .reduce((rows, variantId) => {
      const family = variants.get(variantId)?.modId
      const at = rows.findIndex((row) => variants.get(row.variantId)?.modId === family)
      const own = { variantId, enabled: true }
      return at < 0 ? [...rows, own] : rows.map((row, i) => (i === at ? own : row))
    }, rows)

/** What another revision changes, in a few lines. */
export function compared({ mods, loadOrder, pluginRules }: Comparison) {
  const newer = (mod: Comparison['mods'][number]) => mod.oldVersion !== mod.newVersion
  const both = mods.filter((mod) => mod.old !== null && mod.new !== null)
  const names = (list: Comparison['mods']) => list.map(({ name }) => name)
  return [
    { label: 'Added', names: names(mods.filter((mod) => mod.old === null)) },
    { label: 'Removed', names: names(mods.filter((mod) => mod.new === null)) },
    {
      label: 'Versions',
      names: both.filter(newer).map((mod) => `${mod.name} ${mod.oldVersion} → ${mod.newVersion}`),
    },
    { label: 'Changed', names: names(both.filter((mod) => !newer(mod))) },
    {
      label: 'Order',
      names: [...(loadOrder ? ['Load order'] : []), ...(pluginRules ? ['Rules for LOOT'] : [])],
    },
  ].filter(({ names }) => names.length)
}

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

/** Joins what was said about several mods. */
function joined(remarks: Remark[]) {
  const all = new Map<string, string[]>()
  for (const { message, names } of remarks)
    all.set(message, [...(all.get(message) ?? []), ...names])
  return [...all].map(([message, names]) => ({ message, names }))
}

export type Chosen = { id: string; profile?: string }
type Work = {
  /** The collection that a mod is installed for. Without one, a collection is added. */
  id?: string
  name: string
  done: number
  total: number
  /** How much of this one is done, from 0 to 1. */
  part: number
  stopping?: boolean
}
export type Collections = ReturnType<typeof useCollections>

/** The collections in the library. Installing their mods goes on while other pages are open. */
export function useCollections({
  desk,
  api,
  library,
  nexus,
  open,
  data,
  refresh,
  show,
}: {
  desk: Desk | undefined
  api: CollectionsApi | undefined
  library: LibraryApi | undefined
  nexus: Nexus
  /** Whether the page is open. */
  open: boolean
  /** Whenever it is loaded again, the collections can be others too. */
  data: Workspace | undefined
  refresh: () => Promise<unknown>
  show: (note: Note) => void
}) {
  /** Undefined until the first answer. */
  const [all, setAll] = useState<Collection[]>()
  const [failed, setFailed] = useState('')
  const [tries, setTries] = useState(0)
  /** The mods of those that somebody looked at or that a profile has. */
  const [members, setMembers] = useState(new Map<string, Member[]>())
  const [chosen, choose] = useState<Chosen>()
  /** Why a mod could not be installed, by the ID of its collection and its position. */
  const [errors, setErrors] = useState(new Map<string, string>())
  const [work, setWork] = useState<Work>()
  const [remarks, setRemarks] = useState<{ title: string; all: Remark[] }>()
  /** The newest revision on Nexus Mods by the name of the collection there, or 0 if unknown. */
  const [newest, setNewest] = useState(new Map<string, number>())
  /** The mod whose page is open while a free account downloads one after another. */
  const [walk, setWalk] = useState<{ id: string; at: number }>()
  const online = useRef(nexus)
  online.current = nexus
  const known = useRef(members)
  known.current = members
  const ids = useRef<Set<string>>(undefined)
  const busy = useRef(false)
  const stopped = useRef(false)
  const token = useRef<number>(undefined)

  const put = useCallback(
    (id: string, list: Member[]) => setMembers((old) => new Map(old).set(id, list)),
    [],
  )
  useEffect(() => {
    if (!desk || !open || !data) return
    let wanted = true
    void (async () => {
      const list = await desk.ask('collections')
      if (!wanted) return
      const old = ids.current
      ids.current = new Set(list.map(({ id }) => id))
      setAll(list)
      setFailed('')
      // One that just arrived is what somebody waits for.
      const fresh = old && list.find(({ id }) => !old.has(id))
      if (fresh) choose({ id: fresh.id, profile: fresh.profiles[0] })
      for (const { id, profiles } of list) {
        if (!profiles.length && !known.current.has(id)) continue
        const mods = await desk.ask('collection', { id })
        if (!wanted) return
        put(id, mods)
      }
    })().catch((err) => wanted && setFailed(failure(err).message))
    return () => {
      wanted = false
    }
  }, [desk, open, data, tries, put])

  const own = all?.find(({ id }) => id === chosen?.id)
  const unread = !!own && !members.has(own.id)
  useEffect(() => {
    if (!open || !unread) return
    let wanted = true
    desk!.ask('collection', { id: own!.id }).then(
      (mods) => wanted && put(own!.id, mods),
      (err) => wanted && setFailed(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [desk, open, own?.id, unread, put])

  const slug = own?.slug
  const signedIn = !!nexus.account
  useEffect(() => {
    if (!open || !slug || !signedIn || newest.has(slug)) return
    setNewest((old) => new Map(old).set(slug, 0))
    // Without an answer, the page only does not say whether there is a newer one.
    nexus.api!.act({ type: 'collection', slug }).then(
      ({ answer }) =>
        setNewest((old) => new Map(old).set(slug, (answer as { revision: number }).revision)),
      () => undefined,
    )
  }, [open, slug, signedIn])

  useEffect(() => {
    if (!desk || !library) return
    const hear = ({ done, total }: Progress) =>
      setWork((now) => now && { ...now, part: total ? done / total : 0 })
    const subs = [
      desk.progress((progress) => token.current === undefined && hear(progress)),
      library.progress((update) => update.token === token.current && hear(update.progress)),
    ]
    return () => subs.forEach((sub) => void sub.then((stop) => stop()))
  }, [desk, library])

  // Opens the next page once the file of the last one is on its way.
  useEffect(() => {
    if (!walk) return
    const mods = members.get(walk.id) ?? []
    const waits = (mod: Member | undefined) => {
      const wanted = mod && !mod.optional ? wantedOf(mod) : undefined
      return loadOf(nexus.loads, wanted) ? undefined : wanted
    }
    if (waits(mods[walk.at])) return
    const at = mods.findIndex((mod, i) => i > walk.at && waits(mod))
    if (at < 0) return setWalk(undefined)
    setWalk({ id: walk.id, at })
    void nexus.get(waits(mods[at])!)
  }, [walk, members, nexus.loads])

  /** Does one thing after the other, until it is stopped. */
  async function each<T>(
    list: T[],
    about: (item: T) => { id?: string; name: string; token?: number },
    go: (item: T) => Promise<void>,
  ) {
    busy.current = true
    stopped.current = false
    for (const [done, item] of list.entries()) {
      const { token: own, ...rest } = about(item)
      token.current = own
      setWork({ ...rest, done, total: list.length, part: 0 })
      try {
        await go(item)
      } catch (err) {
        if (failure(err).code !== 'CANCELLED') throw err
        stopped.current = true
      }
      if (stopped.current) break
    }
  }
  /** Downloads go straight to their collection, which can keep the library busy for a while. */
  async function patient<T>(go: () => Promise<T>): Promise<T> {
    for (;;) {
      try {
        return await go()
      } catch (err) {
        if (failure(err).code !== 'LIBRARY_BUSY' || stopped.current) throw err
        await new Promise((resolve) => setTimeout(resolve, 1000))
      }
    }
  }
  async function finish(title: string, said: Remark[]) {
    busy.current = false
    token.current = undefined
    setWork(undefined)
    if (said.length) setRemarks({ title, all: joined(said) })
    await refresh().catch(() => undefined)
    // The library was busy when these arrived.
    const { loads, act } = online.current
    const wanted = [...known.current.values()].flat().map(wantedOf)
    for (const { modId, fileId, state } of loads ?? [])
      if (state === 'finished' && wanted.some((w) => w?.id === modId && w.file === fileId))
        await act({ type: 'download', modId, fileId })
  }

  return {
    ready: !!desk && !!api && !!library,
    all,
    failed,
    again: () => setTries((n) => n + 1),
    members,
    chosen,
    choose,
    errors,
    work,
    remarks,
    setRemarks,
    newest,
    walk,
    setWalk,
    stop() {
      stopped.current = true
      setWork((now) => now && { ...now, stopping: true })
      void (token.current === undefined ? desk!.cancel() : library!.cancel(token.current))
    },
    /** Adds collections. Answers with the files that are ordinary mods. */
    async add(offers: Offer[]): Promise<{ mods: Offer[]; error: string }> {
      if (busy.current) return { mods: [], error: 'Wait until the collection is installed.' }
      const mods: Offer[] = []
      const said: Remark[] = []
      let error = ''
      let last: string | undefined
      try {
        await each(
          offers,
          ({ token, filename }) => ({ name: filename, token }),
          async (offer) => {
            try {
              const { id, notes } = await patient(() => api!.add(offer.token))
              last = id
              said.push(...notes.map((message) => ({ message, names: [] })))
            } catch (err) {
              if (failure(err).code !== 'NOT_COLLECTION') throw err
              mods.push(offer)
              error = failure(err).message
            }
          },
        )
      } catch (err) {
        error = failure(err).message
      }
      await finish('Added', said)
      if (last) choose({ id: last, profile: all?.find(({ id }) => id === last)?.profiles[0] })
      return { mods, error }
    },
    /** Installs mods of a collection, one of them from a file if there is one. */
    async install(id: string, positions: number[], offer?: Offer) {
      if (busy.current) return
      const mods = known.current.get(id)!
      const said: Remark[] = []
      const bad: string[] = []
      let message = ''
      const key = (at: number) => id + ' ' + at
      setErrors((old) => {
        const next = new Map(old)
        positions.forEach((at) => next.delete(key(at)))
        return next
      })
      // The installers of later ones look for the files of earlier ones.
      const order = [...positions].sort((a, b) => mods[a].phase - mods[b].phase || a - b)
      await each(
        order,
        (at) => ({ id, name: mods[at].name, token: offer?.token }),
        async (at) => {
          const { name } = mods[at]
          try {
            const { variantId, notes } = await patient(() =>
              offer
                ? api!.install(id, at, offer.token)
                : desk!.ask('installCollected', { id, position: at }),
            )
            said.push(...notes.map((message) => ({ message, names: [name] })))
            const now = [...known.current.get(id)!]
            now[at] = { ...now[at], state: 'installed', versions: [variantId] }
            put(id, now)
          } catch (err) {
            if (failure(err).code === 'CANCELLED') throw err
            bad.push(name)
            message = failure(err).message
            setErrors((old) => new Map(old).set(key(at), message))
          }
        },
      )
      await finish('Look at these mods', said)
      if (bad.length === 1) show({ kind: 'cross', title: 'Can’t install ' + bad[0], text: message })
      else if (bad.length)
        show({
          kind: 'cross',
          title: `Can’t install ${bad.length} mods`,
          text: 'The collection says at each of them why.',
        })
    },
  }
}
