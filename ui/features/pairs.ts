import type { PreviewApi, PreviewFile, Provider } from '../preview'
import type { Policy, Row, Rule, Variant } from '../types'

/** A file that several mods bring in different versions. */
export type Shared = {
  key: string
  /** The key in most mods, if the file goes elsewhere. A choice for it counts too. */
  also?: string
  path: string
  /** Every mod that has it, in mod order. */
  mods: (Provider & { mod: Variant })[]
}
/** Two mods with different versions of the same files. The first one is earlier in the mod order. */
export type Pair = { id: string; mods: [Variant, Variant]; files: Shared[]; kinds: string }
export type Conflicts = { files: Shared[]; pairs: Pair[]; byFile: Map<string, Pair[]> }

export const none: Conflicts = { files: [], pairs: [], byFile: new Map() }

// shortcut: asks for all conflicts in parts, have the backend work out the pairs once profiles with
// a hundred thousand of them get slow
export async function conflictFiles(
  api: Pick<PreviewApi, 'files'>,
  id: number,
  wanted: () => boolean,
  /** The ones in archives. */
  archives = false,
): Promise<PreviewFile[]> {
  const all: PreviewFile[] = []
  let total = 1
  // The backend decides how large a part is, and it puts the asked line in the middle.
  let half = 0
  while (all.length < total && wanted()) {
    const query = { text: '', filters: ['conflict' as const], selected: null }
    const page = await api.files(id, { ...query, around: all.length + half }, archives)
    half ||= page.files.length >> 1
    const fresh = page.files.slice(all.length - page.offset)
    if (!fresh.length) break
    all.push(...fresh)
    total = page.total
  }
  return all
}

const kinds: Record<string, string> = {
  textures: 'Textures',
  meshes: 'Meshes',
  interface: 'Interface',
  scripts: 'Scripts',
  sound: 'Sounds',
}
/** What a file is, from the first folder of its path. */
export function kindOf(path: string) {
  const [top, ...rest] = path.toLowerCase().split('/')
  if (rest.length) return kinds[top] ?? 'Other'
  return /\.es[mpl]$/.test(top) ? 'Plugins' : top.endsWith('.bsa') ? 'Archives' : 'Other'
}
export const allKinds = [...Object.values(kinds), 'Plugins', 'Archives', 'Other']

export function conflictsOf(files: PreviewFile[], rows: Row[], variants: Variant[]): Conflicts {
  const mods = new Map(variants.map((v) => [v.id, v]))
  const place = new Map(
    rows.flatMap((row, i) => (row.enabled ? [[row.variantId, i] as const] : [])),
  )
  const pairs = new Map<string, Pair>()
  const byFile = new Map<string, Pair[]>()
  const shared: Shared[] = []
  for (const file of files) {
    const having = file.providers
      .filter((p) => mods.has(p.variantId) && place.has(p.variantId))
      .map((p) => ({ ...p, mod: mods.get(p.variantId)! }))
      .sort((a, b) => place.get(a.variantId)! - place.get(b.variantId)!)
    const item = { key: file.key, also: file.also, path: file.path, mods: having }
    const own: Pair[] = []
    having.forEach((a, i) => {
      for (const b of having.slice(i + 1)) {
        // Two mods with the same version of a file do not disagree about it.
        if (a.digest === b.digest) continue
        const id = a.mod.modId + ' ' + b.mod.modId
        let pair = pairs.get(id)
        if (!pair) pairs.set(id, (pair = { id, mods: [a.mod, b.mod], files: [], kinds: '' }))
        pair.files.push(item)
        own.push(pair)
      }
    })
    if (!own.length) continue
    shared.push(item)
    byFile.set(file.key, own)
  }
  for (const pair of pairs.values()) {
    const found = new Set(pair.files.map((file) => kindOf(file.path)))
    pair.kinds = allKinds.filter((kind) => found.has(kind)).join(', ')
  }
  return { files: shared, pairs: [...pairs.values()], byFile }
}

/** What a tool made from the other mods. */
export const isMade = (mod: Variant) => mod.id.startsWith('made-')
/** What Outfit builder built, and what somebody built with BodySlide. The library asks the same. */
const isBuilt = (mod: Variant) => mod.archive?.filename === 'Files that Outfits wrote'
const isBuiltByHand = (mod: Variant) => /bodyslide/i.test(mod.archive?.filename ?? '')
/** The part of Mod settings for the game. It brings empty lists. */
const isPart = (mod: Variant) => mod.archive?.filename === 'Files that Mod settings wrote'

/** The keys under which there can be a choice for a file. The first one counts. */
const keysOf = ({ key, also }: Shared) => (also === undefined ? [key] : [key, also])

/** Who wins, after what the person decided. */
export function judge(policy: Policy) {
  const rules = new Set(policy.rules.map((rule) => rule.before + ' ' + rule.after))
  const losers = new Set(policy.rules.map((rule) => rule.before))
  const winners = new Set(policy.rules.map((rule) => rule.after))
  const ruled = (winner: Variant, loser: Variant) => rules.has(loser.modId + ' ' + winner.modId)
  // The library puts the output of a tool behind the other mods, unless the rules lead elsewhere.
  // Of two tools the later one wins, but only if neither has to lose to a mod. The part for the game
  // is before all mods, but only if it has to win over none.
  const beats = (winner: Variant, loser: Variant, later: boolean) => {
    if (ruled(winner, loser)) return true
    if (isPart(loser) && !isPart(winner) && !winners.has(loser.modId)) return true
    if (!isMade(winner) || isPart(winner)) return false
    if (!isMade(loser))
      return !(losers.has(winner.modId) && chain(policy.rules, winner.modId, loser.modId))
    if (losers.has(winner.modId) || losers.has(loser.modId)) return false
    if (isBuilt(winner) && isBuiltByHand(loser)) return true
    return later && !(isBuilt(loser) && isBuiltByHand(winner))
  }
  return {
    /** 0 or 1 for the winner of a pair, or -1 while nobody chose. */
    winner: ({ mods: [a, b] }: Pair) => (beats(a, b, false) ? 0 : beats(b, a, true) ? 1 : -1),
    /** Whether a rule decides about a pair. */
    ruled: ({ mods: [a, b] }: Pair) => ruled(a, b) || ruled(b, a),
    /** The mod whose copy of a file counts, unless a pair of it is still open. */
    file(file: Shared): { mod?: Variant; picked: boolean } {
      const key = keysOf(file).find((key) => Object.hasOwn(policy.overrides, key))
      const own = key && file.mods.find((m) => m.variantId === policy.overrides[key])
      if (own) return { mod: own.mod, picked: true }
      const natural = file.mods.find((m, i) =>
        file.mods.every((o, j) => o.digest === m.digest || beats(m.mod, o.mod, i > j)),
      )
      return { mod: natural?.mod, picked: false }
    },
  }
}

/** The mods that lead from one to another through the rules, or null if none do. */
export const chain = (rules: Rule[], from: string, to: string) => lead(linked(rules), from, to)

/** The mods that win over each one. */
function linked(rules: Rule[]) {
  const after = new Map<string, string[]>()
  for (const rule of rules) link(after, rule)
  return after
}
function link(after: Map<string, string[]>, rule: Rule) {
  const next = after.get(rule.before)
  if (next) next.push(rule.after)
  else after.set(rule.before, [rule.after])
}
function lead(after: Map<string, string[]>, from: string, to: string): string[] | null {
  const came = new Map<string, string | null>([[from, null]])
  const waiting = [from]
  for (const at of waiting) {
    if (at === to) {
      const path = []
      for (let step: string | null = at; step !== null; step = came.get(step)!) path.unshift(step)
      return path
    }
    for (const next of after.get(at) ?? []) {
      if (came.has(next)) continue
      came.set(next, at)
      waiting.push(next)
    }
  }
  return null
}

/** Mods that would each have to win over the next. */
export class Loop extends Error {
  constructor(readonly mods: string[]) {
    super('Loop')
  }
}

/** Decides about pairs that have no winner yet. Those that the rules want otherwise stay open. */
export function decideAll(
  policy: Policy,
  pairs: Pair[],
  winner: (pair: Pair) => 0 | 1,
  active: Set<string>,
): Policy {
  const rules = [...policy.rules]
  const overrides = { ...policy.overrides }
  const after = linked(rules.filter((rule) => active.has(rule.before) && active.has(rule.after)))
  for (const pair of pairs) {
    const won = winner(pair)
    const rule = { before: pair.mods[1 - won].modId, after: pair.mods[won].modId }
    if (lead(after, rule.after, rule.before)) continue
    rules.push(rule)
    link(after, rule)
    release(overrides, pair, pair.mods[1 - won].id)
  }
  return { rules, overrides }
}
/** Takes back what was picked by hand for files of a pair that has a winner now. */
function release(overrides: Policy['overrides'], { files }: Pair, loser: string | undefined) {
  for (const file of files) {
    for (const key of keysOf(file)) {
      // With a third mod in it, a choice against this winner goes and any other one stays.
      if (file.mods.length < 3 || overrides[key] === loser) delete overrides[key]
    }
  }
}

/** Makes one mod of a pair win all files that both have, or nobody for -1. */
export function decide(policy: Policy, pair: Pair, winner: number, active: Set<string>): Policy {
  const ids = pair.mods.map((mod) => mod.modId)
  const rules = policy.rules.filter(
    (rule) => !(ids.includes(rule.before) && ids.includes(rule.after)),
  )
  if (winner >= 0) {
    const [before, after] = winner ? ids : [ids[1], ids[0]]
    // Mods that are off are not in the list, so nobody could change them here.
    const live = rules.filter((rule) => active.has(rule.before) && active.has(rule.after))
    const loop = chain(live, after, before)
    if (loop) throw new Loop(loop.reverse())
    rules.push({ before, after })
  }
  const overrides = { ...policy.overrides }
  release(overrides, pair, winner >= 0 ? pair.mods[1 - winner].id : undefined)
  return { rules, overrides }
}

/** Gives files to a mod by hand. Choosing the mod that wins them anyway takes the choice back. */
export function pick(policy: Policy, files: Shared[], winner: Variant | null): Policy {
  const overrides = { ...policy.overrides }
  for (const key of files.flatMap(keysOf)) delete overrides[key]
  const rest = judge({ rules: policy.rules, overrides })
  for (const file of files) {
    if (winner && rest.file(file).mod?.id !== winner.id) overrides[file.key] = winner.id
  }
  return { ...policy, overrides }
}
