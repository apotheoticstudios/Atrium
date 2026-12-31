import { act, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, test, vi } from 'vitest'
import { together, useOutfits } from '../features/builds'
import type { Note } from '../features/Notice'
import type { Outfits } from '../outfits'
import type { Desk } from '../requests'
import type { Progress } from '../types'

// What says to React that `act` is meant.
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const PLAN = { needed: true, installed: [['3BA'], []], builds: [], failed: [], causes: [] }
const target = { id: 'default', revision: 1 }

afterEach(() => vi.useRealTimers())

test('a build says how far it is, how long it takes, and can be stopped', async () => {
  vi.useFakeTimers()
  let tell: (progress: Progress) => void = () => {}
  let end: (failure: unknown) => void = () => {}
  let look: (plan: unknown) => void = () => {}
  const asked: string[] = []
  const desk = {
    ask: async (type: string) => {
      asked.push(type)
      if (type === 'buildOutfits') return new Promise((_, no) => (end = no))
      return asked.length > 1 ? new Promise((yes) => (look = yes)) : PLAN
    },
    progress: async (listen: typeof tell) => {
      tell = listen
      return () => {}
    },
    cancel: async () => end({ code: 'CANCELLED', message: '' }),
  } as unknown as Desk
  const deployed = {}
  const notes: unknown[] = []
  let shelf: ReturnType<typeof useOutfits>
  function Shelf() {
    shelf = useOutfits({
      ...{ there: true, desk, profile: 'default', deployed, busy: false, done: true },
      save: async () => target,
      newest: async () => ({ target, open: true, name: 'Default' }),
      added: async () => {},
      deploy: async () => {},
      show: (note) => typeof note === 'object' && note && notes.push(note),
    })
    return null
  }
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Shelf />))
  await act(async () => shelf.build())
  expect(shelf!.building).toBe(true)
  expect(shelf!.at).toBeUndefined()
  /** Some seconds later, so many are built. */
  const built = async (seconds: number, done: number) => {
    vi.advanceTimersByTime(seconds * 1000)
    const stage = 'Building outfits'
    await act(async () => tell({ stage, done, total: 412, cancellable: true }))
    return shelf.at
  }
  expect(await built(30, 0)).toEqual({ done: 0, total: 412 })
  expect(await built(30, 12)).toEqual({ done: 12, total: 412 })
  // Nobody can say it from two of them, or from a moment.
  expect((await built(6, 14))!.left).toBeUndefined()
  expect((await built(14, 32))!.left).toBe('6 min left')
  expect((await built(180, 212))!.left).toBe('3 min left')
  expect((await built(199, 412))!.left).toBeUndefined()
  // A stopped build says nothing, and then it looks at what is left.
  expect(asked).toEqual(['outfits', 'buildOutfits'])
  await act(async () => shelf.stop())
  expect(shelf!.building).toBe(false)
  expect(shelf!.at).toBeUndefined()
  expect(notes).toEqual([])
  expect(asked).toEqual(['outfits', 'buildOutfits', 'outfits'])
  expect(shelf!.looking).toBe(true)
  await act(async () => look(PLAN))
  expect(shelf!.looking).toBe(false)
  await act(async () => root.unmount())
})

test('after the last outfit there is nothing to stop, and the list is right at once', async () => {
  let keep: (mod: unknown) => void = () => {}
  const left = { needed: false, installed: [['3BA'], []], builds: [], failed: [], causes: [] }
  const desk = {
    ask: async (type: string) => {
      if (type === 'keepOutfits') return new Promise((yes) => (keep = yes))
      return type === 'buildOutfits' ? left : PLAN
    },
    progress: async () => () => {},
  } as unknown as Desk
  const deployed = {}
  let shelf: ReturnType<typeof useOutfits>
  function Shelf() {
    shelf = useOutfits({
      ...{ there: true, desk, profile: 'default', deployed, busy: false, done: true },
      save: async () => target,
      newest: async () => ({ target, open: true, name: 'Default' }),
      added: async () => {},
      deploy: async () => {},
      show: () => {},
    })
    return null
  }
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Shelf />))
  expect(shelf!.plan!.needed).toBe(true)
  await act(async () => shelf.build())
  expect([shelf!.building, shelf!.finishing, shelf!.plan!.needed]).toEqual([true, true, false])
  await act(async () => keep({ name: 'Outfits Output', made: 'new' }))
  expect([shelf!.building, shelf!.finishing]).toEqual([false, false])
  await act(async () => root.unmount())
})

test('the same versions of many outfits of a mod are one choice', () => {
  const several = (mesh: string, sets: string[], versions: string[], mods: string[]) => ({
    ...{ mesh, sets, versions, chosen: sets[0]!, automatic: { name: sets[0]!, why: null } },
    from: Object.fromEntries(mods.map((mod, i) => [sets[i]!, mod])),
  })
  const groups = together([
    several('iron', ['Iron', 'Iron SMP'], ['', 'SMP'], ['Knights', 'Knights']),
    // The mod has them in another order here.
    several('steel', ['Steel SMP', 'Steel'], ['SMP', ''], ['Knights', 'Knights']),
    several('elven', ['Elven', 'Elven Short'], ['', 'Short'], ['Knights', 'Knights']),
    several('hide', ['Hide', 'Hide SMP'], ['', 'SMP'], ['Hunters', 'Hunters']),
    // Which of two mods is right can be another one for each outfit.
    several('robe', ['Robe', 'Robe SMP'], ['', 'SMP'], ['Knights', 'Hunters']),
    several('hood', ['Hood', 'Hood SMP'], ['', 'SMP'], ['Knights', 'Hunters']),
    several('cape', ['Cape', 'Cape SMP'], ['', 'SMP'], []),
    several('belt', ['Belt', 'Belt SMP'], ['', 'SMP'], []),
  ])
  const is = groups.map(({ mod, versions, of }) => [mod, versions, of.map(({ sets }) => sets)])
  expect(is).toEqual([
    [
      'Knights',
      ['', 'SMP'],
      [
        ['Iron', 'Iron SMP'],
        ['Steel', 'Steel SMP'],
      ],
    ],
    ['Knights', ['', 'Short'], [['Elven', 'Elven Short']]],
    ['Hunters', ['', 'SMP'], [['Hide', 'Hide SMP']]],
    [undefined, ['', 'SMP'], [['Robe', 'Robe SMP']]],
    [undefined, ['', 'SMP'], [['Hood', 'Hood SMP']]],
    [undefined, ['', 'SMP'], [['Cape', 'Cape SMP']]],
    [undefined, ['', 'SMP'], [['Belt', 'Belt SMP']]],
  ])
})

test('after a build the note says why something failed, and only the last choice is looked at', async () => {
  const fix = { why: 'The drive is full.', fix: 'Make room.', mod: null, sets: ['Robe'] }
  const asked: { type: string; answers?: { bodies: string[] } }[] = []
  let first: (plan: unknown) => void = () => {}
  const desk = {
    ask: async (type: string, { answers }: { answers?: { bodies: string[] } }) => {
      asked.push({ type, answers })
      if (type === 'keepOutfits') return { name: 'Outfits', made: 'same' }
      if (type === 'buildOutfits') return { ...PLAN, failed: [{ set: 'Robe' }], causes: [fix] }
      if (asked.length === 1) return new Promise((yes) => (first = yes))
      return PLAN
    },
    progress: async () => () => {},
  } as unknown as Desk
  const deployed = {}
  const notes: { title: string; text?: string }[] = []
  let shelf: ReturnType<typeof useOutfits>
  function Shelf() {
    shelf = useOutfits({
      ...{ there: true, desk, profile: 'other', deployed, busy: false, done: true },
      save: async () => target,
      newest: async () => ({ target, open: true, name: 'Default' }),
      added: async () => {},
      deploy: async () => {},
      show: (note) =>
        typeof note === 'object' && note && notes.push(note as (typeof notes)[number]),
    })
    return null
  }
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Shelf />))
  for (const body of ['CBBE', 'BHUNP', '3BA'])
    await act(async () => shelf.choose({ bodies: [body], presets: {} }))
  expect(asked).toHaveLength(1)
  await act(async () => first(PLAN))
  expect(asked.map(({ answers }) => answers!.bodies)).toEqual([[], ['3BA']])
  expect(shelf!.looking).toBe(false)
  await act(async () => shelf.build())
  expect(notes).toMatchObject([{ title: '1 outfit failed', text: 'The drive is full. Make room.' }])
  await act(async () => root.unmount())
})

test('only what is left waits for a yes to BodySlide, and a no loses nothing', async () => {
  const asked: string[] = []
  let yes = false
  const desk = {
    ask: async (type: string, { bodySlide }: { bodySlide?: boolean }) => {
      if (type === 'outfits') return { ...PLAN, needed: !yes }
      asked.push(bodySlide ? 'question' : type)
      if (type === 'keepOutfits') return { name: 'Outfits', made: 'same' }
      if (!bodySlide) return { ...PLAN, bodySlide: 3 }
      return yes ? { ...PLAN, needed: false, bodySlide: 0 } : null
    },
    progress: async () => () => {},
  } as unknown as Desk
  const deployed = {}
  const notes: unknown[] = []
  let shelf: ReturnType<typeof useOutfits>
  function Shelf() {
    shelf = useOutfits({
      ...{ there: true, desk, profile: 'fourth', deployed, busy: false, done: true },
      save: async () => target,
      newest: async () => ({ target, open: true, name: 'Default' }),
      added: async () => {},
      deploy: async () => {},
      show: (note) => typeof note === 'object' && note && notes.push(note),
    })
    return null
  }
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Shelf />))
  await act(async () => shelf.build())
  expect(asked.splice(0)).toEqual(['buildOutfits', 'question', 'keepOutfits'])
  const text = 'Only BodySlide can build these. Build again to start it.'
  expect(notes.splice(0)).toMatchObject([{ title: '3 outfits not built', text }])
  expect(shelf!.plan!.needed).toBe(true)
  yes = true
  await act(async () => shelf.build())
  expect(asked).toEqual(['buildOutfits', 'question', 'keepOutfits'])
  expect(notes).toMatchObject([{ title: 'Outfits are up to date' }])
  expect(shelf!.plan!.needed).toBe(false)
  await act(async () => root.unmount())
})

test('the note of a build stays when Atrium keeps the answers, and goes with a change of the user', async () => {
  let is: object = PLAN
  const desk = {
    ask: async (type: string) => {
      if (type === 'keepOutfits') return { name: 'Outfits', made: 'same' }
      if (type === 'buildOutfits') is = { ...PLAN, saved: { bodies: ['3BA'], presets: [] } }
      return is
    },
    progress: async () => () => {},
  } as unknown as Desk
  let shelf: ReturnType<typeof useOutfits>
  let note: Note | null = null
  function Shelf() {
    const [now, show] = useState<Note | null>(null)
    note = now
    const [deployed] = useState({})
    shelf = useOutfits({
      ...{ there: true, desk, profile: 'third', deployed, busy: false, done: true, show },
      save: async () => target,
      newest: async () => ({ target, open: true, name: 'Default' }),
      added: async () => {},
      deploy: async () => {},
    })
    return null
  }
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(<Shelf />))
  await act(async () => shelf.build())
  await act(async () => new Promise((yes) => setTimeout(yes, 20)))
  expect(shelf!.choice.bodies).toEqual(['3BA'])
  expect(note).toMatchObject({ title: 'Outfits are up to date' })
  await act(async () => shelf.choose({ bodies: ['3BA'], presets: { '3BA': 'Slim' } }))
  expect(note).toBeNull()
  await act(async () => root.unmount())
})
