import type { Row, Variant } from '../types'

export type Change = 'add' | 'moved' | 'replace' | 'on' | 'off'
/** The mods of a profile when it was last deployed. */
export type Deployed = { id: string; rows: (Row & { modId: string })[] }

/** The items outside of the longest run that keeps its order, which is the fewest that moved. */
export function moved(before: string[], after: string[]): Set<string> {
  const place = new Map(before.map((id, i) => [id, i]))
  const both = after.filter((id) => place.has(id))
  const ends: number[] = []
  const previous: number[] = []
  both.forEach((id, i) => {
    let low = 0
    let high = ends.length
    while (low < high) {
      const middle = (low + high) >> 1
      if (place.get(both[ends[middle]])! < place.get(id)!) low = middle + 1
      else high = middle
    }
    previous[i] = low ? ends[low - 1] : -1
    ends[low] = i
  })
  const gone = new Set(both)
  for (let i = ends.at(-1) ?? -1; i >= 0; i = previous[i]) gone.delete(both[i])
  return gone
}

/** The rows with one of `fits` on, which are versions of one mod. The one that is there stays if it fits. */
export function turnedOn(rows: Row[], fits: string[], variants: Map<string, Variant>): Row[] {
  const modId = variants.get(fits[0])?.modId
  const own = fits.filter((id) => variants.get(id)?.modId === modId)
  const has = (row: Row) => variants.get(row.variantId)?.modId === modId
  const on = (row: Row) => ({
    variantId: own.includes(row.variantId) ? row.variantId : own[0],
    enabled: true,
  })
  return rows.some(has)
    ? rows.map((row) => (has(row) ? on(row) : row))
    : [...rows, { variantId: own[0], enabled: true }]
}

/** What is different since the last deploy, by mod. */
export function changesOf(rows: Row[], variants: Map<string, Variant>, deployed: Deployed) {
  const before = new Map(deployed.rows.map((row) => [row.modId, row]))
  const own = rows.map((row) => variants.get(row.variantId)!.modId)
  const shifted = moved([...before.keys()], own)
  const changes = new Map<string, Change[]>()
  rows.forEach((row, i) => {
    const old = before.get(own[i])
    const found: Change[] = []
    if (!old) found.push('add')
    else {
      if (shifted.has(own[i])) found.push('moved')
      if (old.variantId !== row.variantId) found.push('replace')
      if (old.enabled !== row.enabled) found.push(row.enabled ? 'on' : 'off')
    }
    if (found.length) changes.set(own[i], found)
  })
  const here = new Set(own)
  const removed = [...before.keys()].filter((id) => !here.has(id)).length
  return { changes, total: changes.size + removed }
}
