/** "1 file", "1,204 files" */
export function count(n: number, one: string, many = one + 's') {
  return `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`
}

/** "a, b and c", or "a, b and 4 more" */
export function list(names: string[], most = 3) {
  const all = names.length > most ? names.slice(0, most - 1) : names
  const last = names.length > most ? `${names.length - all.length} more` : undefined
  const parts = last ? [...all, last] : all
  return parts.length < 2
    ? (parts[0] ?? '')
    : `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}`
}

/** Whether all words of a search are in it, in any order. */
export const isFound = (text: string, query: string) => {
  const own = text.toLowerCase()
  const words = query.toLowerCase().split(/\s+/)
  // Women have men in them, and Guard 13 is not Guard 3. Leaf03 is Leaf 3.
  return words.every((word) =>
    word === 'men'
      ? /\bmen/.test(own)
      : /^\d+$/.test(word)
        ? new RegExp(`(^|\\D)0*${word}`).test(own)
        : own.includes(word),
  )
}

export const fileName = (path: string) => path.split(/[\\/]/).at(-1)!

const day = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' })
const time = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' })
/** "3 Dec, 14:05" */
export const moment = (at: number) => `${day.format(at)}, ${time.format(at)}`
/** "14:05" */
export const hour = (at: number) => time.format(at)
/** "8 s", "12 min", "1 h 20 min" */
export function lasted(milliseconds: number) {
  const minutes = Math.round(milliseconds / 60_000)
  if (milliseconds < 60_000) return `${Math.floor(milliseconds / 1000)} s`
  if (minutes < 60) return `${minutes} min`
  return `${Math.floor(minutes / 60)} h` + (minutes % 60 ? ` ${minutes % 60} min` : '')
}
/** "14:05" today, "3 Dec" before that */
export const when = (at: number) =>
  new Date(at).toDateString() === new Date().toDateString() ? time.format(at) : day.format(at)
/** How much a shape changes the body. The names of shapes rarely say it. Nobody sees less than 5 %,
 * and "3% fuller" beside the name Slim looks like a mistake. */
export const sized = (percent: number, than: string) =>
  Math.abs(percent) < 5
    ? `About as big as ${than}`
    : `${Math.abs(Math.round(percent))}% ${percent < 0 ? 'slimmer' : 'fuller'}`
