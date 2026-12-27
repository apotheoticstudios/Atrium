import type { Relation, Summary } from '../preview'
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

export type Counts = Map<string, Summary['counts'][string]>
export type Relations = Map<string, Relation>
