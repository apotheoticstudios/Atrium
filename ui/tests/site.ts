import { act } from 'react'
import type {
  Load,
  Loads,
  NexusAction,
  NexusApi,
  NexusDetails,
  NexusFile,
  NexusMod,
  NexusQuery,
  Source,
  Speed,
} from '../nexus'
import { going } from '../features/nexus'
import { app, offerOf, wait } from './app'

/** In seconds, as the desktop counts. */
export const NOW = Math.floor(Date.now() / 1000)

export const mod = (modId: number, more: Partial<NexusMod> = {}): NexusMod => ({
  modId,
  name: 'Mod ' + modId,
  summary: null,
  author: 'Sam',
  version: '2.0',
  createdAt: '2026-12-01T10:00:00Z',
  updatedAt: '2026-12-02T10:00:00Z',
  downloads: 61_000,
  endorsements: 5,
  fileSize: 2048,
  pictureUrl: 'https://staticdelivery.nexusmods.com/a.png',
  thumbnailLargeUrl: null,
  modCategory: { name: 'Armour' },
  tags: null,
  adultContent: false,
  ...more,
})
export const file = (fileId: number, more: Partial<NexusFile> = {}): NexusFile => ({
  fileId,
  groupId: 1,
  name: 'Pines',
  version: '2.0',
  category: 'MAIN',
  primary: 1,
  description: null,
  date: 1_600_000_000,
  sizeInBytes: '2048',
  filename: 'Pines-1-2-0-1600000000.zip',
  ...more,
})
export const details = (id: number, more: Partial<NexusDetails> = {}): NexusDetails => ({
  mod: mod(id),
  description: '',
  needs: [],
  files: [file(10)],
  ...more,
})
export const load = (fileId: number, more: Partial<Load> = {}): Load => ({
  id: '1-' + fileId,
  state: 'waiting',
  done: 0,
  total: null,
  error: null,
  at: null,
  modId: 1,
  fileId,
  filename: 'Pines-1-2-0-1600000000.zip',
  name: 'Pines',
  version: '2.0',
  author: 'Sam',
  ...more,
})
/** Nexus Mods with 30 mods and a Premium account, and the queue of the desktop. */
export function nexus(more: Partial<NexusApi> = {}) {
  const asked: NexusQuery[] = []
  const done: string[] = []
  const all: Loads = { downloads: [], problem: null }
  const known = {
    sources: [] as Source[],
    links: null as boolean | null,
    atOnce: 5,
    answer: null as unknown,
    speed: { seconds: [], running: [] } as Speed,
    zip: 1,
  }
  const hears = new Set<(loads: Loads) => void>()
  const works = new Set<(work: { id: string | null; done: number; total: number }) => void>()
  const tell = () => hears.forEach((cb) => cb({ ...all, downloads: [...all.downloads] }))
  const set = (id: string, change: Partial<Load>) => {
    all.downloads = all.downloads.map((l) => (l.id === id ? { ...l, ...change } : l))
    tell()
  }
  const remove = (gone: (load: Load) => boolean) => {
    all.downloads = all.downloads.filter((load) => !gone(load))
    tell()
  }
  /** Offers a complete download, as the desktop does. */
  const offer = ({ filename }: Load) => {
    const n = all.downloads.findIndex((l) => l.filename === filename)
    app.drop({ Ok: [offerOf(known.zip + n, filename)] })
  }
  /** What the desktop does with an action that Nexus Mods has no part in. */
  function obey(action: NexusAction) {
    if (action.type === 'download') {
      const { modId, fileId } = action
      const own = all.downloads.find((l) => l.modId === modId && l.fileId === fileId)
      if (own?.state === 'finished') offer(own)
      else if (own && going(own)) set(own.id, { state: 'waiting', error: null })
      else {
        const id = `${modId}-${fileId}`
        all.downloads = all.downloads.filter((l) => l !== own)
        all.downloads = [...all.downloads, load(fileId, { id, modId, name: '', filename: '' })]
        tell()
      }
    } else if (action.type === 'pause') set(action.id, { state: 'paused' })
    else if (action.type === 'resume') set(action.id, { state: 'waiting', error: null })
    else if (action.type === 'pauseAll')
      all.downloads.filter(going).forEach(({ id }) => {
        set(id, { state: action.on ? 'paused' : 'waiting' })
      })
    else if (action.type === 'remove') {
      const own = all.downloads.find((l) => l.id === action.id)!
      if (going(own)) set(own.id, { state: 'cancelled', at: NOW })
      else remove((l) => l === own)
    } else if (action.type === 'clear') remove((l) => !going(l) && l.state !== 'finished')
    else if (action.type === 'importAll')
      all.downloads.filter((l) => l.state === 'finished').forEach(offer)
    else if (action.type === 'handleLinks') known.links = action.on
    else if (action.type === 'atOnce') known.atOnce = action.most
  }
  const state = () => ({
    ...all,
    handlesLinks: known.links,
    atOnce: known.atOnce,
    sources: known.sources,
    answer: known.answer,
  })
  const api: NexusApi = {
    account: async () => ({ name: 'Sam', premium: true }),
    signIn: async () => ({ name: 'Sam', premium: false }),
    signOut: async () => void done.push('signOut'),
    mods: async (query) => {
      asked.push(query)
      const ids = Array.from({ length: 30 }, (_, i) => i + 1)
      const next = Math.min(query.offset + 20, 30)
      return { total: 30, mods: ids.slice(query.offset, next).map((id) => mod(id)), next }
    },
    facets: async () => ({ categories: { Armour: 3 }, tags: { Magic: 2 }, languages: {} }),
    details: async (id) => details(id),
    open: async (id, file) => void done.push(`open ${id} ${file}`),
    act: async (action) => {
      const { type, ...rest } = action
      if (type !== 'status') done.push([type, ...Object.values(rest)].join(' '))
      obey(action)
      return state()
    },
    loads: async (cb) => {
      hears.add(cb)
      return () => void hears.delete(cb)
    },
    work: async (cb) => {
      works.add(cb)
      return () => void works.delete(cb)
    },
    speed: async () => known.speed,
    collected: async () => () => {},
    ...more,
  }
  return {
    api,
    asked,
    done,
    all,
    known,
    state,
    set: (id: string, change: Partial<Load>) => run(() => set(id, change)),
    tell: () => run(tell),
    /** The file arrived, and is offered for import. */
    finish: (id: string, change: Partial<Load> = {}) =>
      run(() => {
        const { filename, name, version } = load(0)
        set(id, { filename, name, version, state: 'finished', done: 2048, total: 2048, ...change })
        offer(all.downloads.find((l) => l.id === id)!)
      }),
    report: (id: string | null, done: number, total: number) =>
      run(() => works.forEach((cb) => cb({ id, done, total }))),
  }
}
async function run(task: () => void) {
  await act(async () => task())
  await wait()
}
