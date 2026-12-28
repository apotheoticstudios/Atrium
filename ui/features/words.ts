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

export const fileName = (path: string) => path.split(/[\\/]/).at(-1)!

const day = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' })
const time = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' })
/** "3 Dec, 14:05" */
export const moment = (at: number) => `${day.format(at)}, ${time.format(at)}`
/** "14:05" today, "3 Dec" before that */
export const when = (at: number) =>
  new Date(at).toDateString() === new Date().toDateString() ? time.format(at) : day.format(at)
