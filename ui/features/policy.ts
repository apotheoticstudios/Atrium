import type { PreviewFile } from '../preview'
import type { Policy, Row, Variant } from '../types'

export function samePolicy(a: Policy, b: Policy) {
  return (
    a === b ||
    (a.rules.length === b.rules.length &&
      a.rules.every(
        (rule, i) => rule.before === b.rules[i].before && rule.after === b.rules[i].after,
      ) &&
      Object.keys(a.overrides).length === Object.keys(b.overrides).length &&
      Object.entries(a.overrides).every(
        ([key, id]) => Object.hasOwn(b.overrides, key) && b.overrides[key] === id,
      ))
  )
}

// Family rules follow version changes. Explicit winners belong to exact files
// and must never silently transfer to another version or a disabled row.
export function policyForRows(policy: Policy, rows: Row[], variants: Variant[]): Policy {
  const byId = new Map(variants.map((v) => [v.id, v.modId]))
  const families = new Set(rows.map((r) => byId.get(r.variantId)))
  const enabled = new Set(rows.filter((r) => r.enabled).map((r) => r.variantId))
  return {
    rules: policy.rules.filter((r) => families.has(r.before) && families.has(r.after)),
    overrides: Object.fromEntries(
      Object.entries(policy.overrides).filter(([, id]) => enabled.has(id)),
    ),
  }
}

// A null choice returns the file to the mod order.
export function withChoice(policy: Policy, key: string, id: string | null): Policy {
  const overrides = { ...policy.overrides }
  if (id === null) delete overrides[key]
  else overrides[key] = id
  return { ...policy, overrides }
}

// Count only overlaps with different bytes. Identical providers are still
// available in the file list, but do not inflate a mod's conflict count.
export function conflictCounts(files: PreviewFile[]) {
  const summary = new Map<string, { wins: number; losses: number }>()
  for (const { providers, winnerId } of files) {
    if (providers.length < 2 || providers.every((p) => p.digest === providers[0].digest)) continue
    const winner = providers.find((p) => p.variantId === winnerId)
    for (const { variantId, digest } of providers) {
      // A mod whose copy matches the winner loses nothing.
      if (variantId !== winnerId && digest === winner?.digest) continue
      const stats = summary.get(variantId) ?? { wins: 0, losses: 0 }
      if (variantId === winnerId) stats.wins++
      else stats.losses++
      summary.set(variantId, stats)
    }
  }
  return summary
}
export type Counts = ReturnType<typeof conflictCounts>

// How other mods relate to this one: it overwrites them, they overwrite it, or both.
// Providers run from lowest to highest priority, and a chosen winner beats them all.
export type Relations = Map<string, 'overwritten' | 'overwrites' | 'both'>
export function relatedMods(files: PreviewFile[], id: string): Relations {
  const related: Relations = new Map()
  for (const { providers, winnerId } of files) {
    const at = providers.findIndex((p) => p.variantId === id)
    if (at < 0) continue
    providers.forEach((p, i) => {
      if (p.digest === providers[at].digest) return
      const beaten = winnerId === id || (p.variantId !== winnerId && i < at)
      const relation = beaten ? 'overwritten' : 'overwrites'
      const known = related.get(p.variantId) ?? relation
      related.set(p.variantId, known === relation ? relation : 'both')
    })
  }
  return related
}
