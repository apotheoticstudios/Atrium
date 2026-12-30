import { useEffect, useState } from 'react'
import type { NexusDetails } from '../nexus'
import type { Fits } from '../problems'
import type { Desk } from '../requests'
import type { Variant } from '../types'
import { older } from './format'

/** One of several mods that do the same job for a mod that needs one of them. */
export type Option = { id: number; name: string; note: string; fits?: Fits | null }
export type Choice = {
  /** The number that these have in common on the page. */
  id: number
  options: Option[]
  /** The one that the open profile uses already. */
  on?: Option
  /** The one that is right for the open profile, if something there says so. */
  advice?: Advice
  /** The one that the person picked. */
  picked?: Option
}
export type Advice = { option: Option; why: string }

/** What the open profile says about what is right for it. */
export type Taste = {
  /** The bodies that mods bring which are on. */
  bodies: ReadonlySet<Fits>
  runtime: string | null | undefined
  /** Whether the profile uses something of this page, or the library has something of it. */
  on: (id: number) => boolean
  here: (id: number) => boolean
}

const names: Partial<Record<Fits, string>> = {
  cbbe: 'CBBE',
  '3ba': 'CBBE 3BA',
  coco: 'COCO',
  tbd: 'Touched by Dibella',
  bhunp: 'BHUNP',
  unp: 'UNP',
  ube: 'UBE',
  himbo: 'HIMBO',
}
/** The body that others are made on top of. They use the same skins. */
const base: Partial<Record<Fits, Fits>> = {
  cbbe: 'cbbe',
  '3ba': 'cbbe',
  coco: 'cbbe',
  tbd: 'cbbe',
  bhunp: 'unp',
  unp: 'unp',
}

/** Which one of several is right, if the profile or the library say so clearly. */
export function adviceOf(options: Option[], taste: Taste): Advice | undefined {
  const sole = (all: Option[], why: string) =>
    all.length === 1 ? { option: all[0], why } : undefined
  const known = options.filter(({ fits }) => fits)
  if (!known.length)
    return sole(
      options.filter(({ id }) => taste.here(id)),
      'it is in your library',
    )
  const { bodies, runtime } = taste
  if (known.every(({ fits }) => fits === 'se' || fits === 'ae')) {
    if (!runtime) return undefined
    const own = older(runtime, '1.6') ? 'se' : 'ae'
    return sole(
      known.filter(({ fits }) => fits === own),
      `your Skyrim is ${runtime}`,
    )
  }
  const men = known.some(({ fits }) => fits === 'himbo')
  const all = [...bodies].filter((body) => (body === 'himbo') === men)
  // One that is made on top of another counts, not the other.
  const own = all.filter(
    (body) => base[body] !== body || !all.some((one) => one !== body && base[one] === body),
  )
  if (own.length !== 1) return undefined
  const [body] = own
  const why = `you use ${names[body]}`
  const same = known.filter(({ fits }) => fits === body)
  if (same.length) return sole(same, why)
  return sole(
    known.filter(({ fits }) => base[body] && base[fits!] === base[body]),
    why,
  )
}

/** Everything on a page of which one mod is enough. */
export function choicesOf({ needs }: NexusDetails, taste: Taste): Choice[] {
  const groups = new Map<number, Option[]>()
  for (const { choice, gameId, modId, modName, notes, fits } of needs) {
    if (choice == null || gameId !== '1704') continue
    const option = { id: Number(modId), name: modName ?? 'Mod ' + modId, note: notes ?? '', fits }
    groups.set(choice, [...(groups.get(choice) ?? []), option])
  }
  return [...groups].map(([id, options]) => ({
    id,
    options,
    on: options.find((option) => taste.on(option.id)),
    advice: adviceOf(options, taste),
  }))
}

/** The bodies in the library, by their versions. Their files say so, also without a page. */
export function useBodies(desk: Desk | undefined, variants: Variant[] | undefined) {
  const [bodies, setBodies] = useState<Record<string, Fits>>({})
  const size = variants?.length
  // The newest is first, so this also sees one that takes the place of another.
  const newest = variants?.[0]?.id
  useEffect(() => {
    if (!desk || !size) return
    let wanted = true
    // Without an answer, nothing is recommended.
    desk.ask('bodies').then(
      (all) => wanted && setBodies(all),
      () => undefined,
    )
    return () => void (wanted = false)
  }, [desk, size, newest])
  return bodies
}
