import type { Row } from '../types'

export function move(rows: Row[], from: number, to: number): Row[] {
  const valid = (index: number) => Number.isInteger(index) && index >= 0 && index < rows.length
  if (!valid(from) || !valid(to) || from === to) return rows
  const next = [...rows]
  next.splice(to, 0, ...next.splice(from, 1))
  return next
}

export function sameRows(a: Row[], b: Row[]): boolean {
  return (
    a.length === b.length &&
    a.every(
      (row, index) => row.variantId === b[index]?.variantId && row.enabled === b[index]?.enabled,
    )
  )
}
