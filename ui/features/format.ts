import type { Metadata, Variant } from '../types'

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB']

/** Counts in steps of 1,024, as Windows does. */
export function bytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '0 B'
  let unit = 0
  // 999.5 and up would display as "1000", so move to the next unit first.
  while (n >= 999.5 && unit < UNITS.length - 1) {
    n /= 1024
    unit += 1
  }
  return `${unit > 1 && n < 99.95 ? Number(n.toFixed(1)) : Math.round(n)} ${UNITS[unit]}`
}
export const speedOf = (n: number) => bytes(n) + '/s'
/** "1.5 of 2.3 GB" */
export function part(done: number, total: number) {
  const [a, b] = [bytes(done), bytes(total)]
  return `${a.split(' ')[1] === b.split(' ')[1] ? a.split(' ')[0] : a} of ${b}`
}

/** What versions take up in the library, which keeps the ZIP and its files. Files that several mods
 *  have only count once there. */
export const space = (versions: Variant[]) =>
  versions.reduce((sum, { archive: a }) => sum + (a ? a.bytes + a.expandedBytes : 0), 0)

// A bare trailing number may be a year or part of the title, so it needs a "v" prefix or a dot.
const TRAILING_VERSION = /^(.*[^\s_-])[\s_-]+(?:v|(?=\d+\.\d))(\d+(?:\.\d+)*)$/i
// Nexus Mods adds the mod ID, the version with dashes for dots, and the upload time.
const DASHED = /^(.+?)-(\d+)-v?(\d[\w.]*(?:-[\w.]+)*)-(\d{10})$/i
// Since the middle of 2026 it is `SkyUI 12604 6.12 2026-12-06T13-45Z Ae46WdHwC`, with random letters.
const SPACED = /^(.+) (\d+) (?:v(?=\d))?(\S+) (\d{4}-\d\d-\d\dT\d\d)-(\d\d)Z [a-z\d]+(?:-\S*)?$/i
// The library counts code points and refuses longer values.
const clamp = (text: string, length: number) => [...text].slice(0, length).join('').trim()
/** What Nexus Mods knows about a mod, within the limits of the library. */
export function fitting({
  name,
  version,
  author,
  category,
}: Partial<Record<keyof Metadata, string | null>>) {
  const fit = (text: string | null | undefined, length: number) =>
    clamp((text ?? '').replace(/\p{Cc}/gu, ' '), length) || undefined
  return {
    name: fit(name, 64),
    version: fit(version, 40),
    author: fit(author, 80),
    category: fit(category, 40),
  }
}

function parts(filename: string) {
  const stem = filename
    .trim()
    .replace(/\.(zip|7z|rar|exe)$/i, '')
    .trim()
  // Browsers number a repeated download, as in "Oak 1.2 (1)".
  const download = stem.replace(/ ?\(\d+\)$/, '')
  const spaced = SPACED.exec(download)
  const [, name, id, version, time, minutes] = spaced ?? DASHED.exec(download) ?? []
  const nexus = id
    ? {
        name,
        id: Number(id),
        version: spaced ? version : version.replaceAll('-', '.'),
        minute: Math.floor((spaced ? Date.parse(`${time}:${minutes}Z`) / 1000 : Number(time)) / 60),
      }
    : null
  return { stem, download, spaced: !!spaced, nexus }
}

/** What the name of a file says. Many have no version in them. */
export function inferMetadata(filename: string): { name: string; version?: string } {
  const { stem, download, nexus } = parts(filename)
  const [, plain = stem, trailing] = TRAILING_VERSION.exec(download) ?? []
  const { name, version } = nexus ?? { name: plain, version: trailing }
  return { name: clamp(name, 64), version: version && clamp(version, 40) }
}

/** What the name of a file that Nexus Mods sent says about it. */
export const nexusFile = (filename: string) => parts(filename).nexus
/** Whether two names mean the same file. The newer kind has no seconds, and the page of a mod only
 * knows the older one. */
export function sameFile(a: string, b: string): boolean {
  const [x, y] = [a, b].map(parts)
  if (!x.nexus || !y.nexus) return false
  if (x.download.toLowerCase() === y.download.toLowerCase()) return true
  // shortcut: files of one mod from the same minute look alike, compare sizes if that happens.
  const timed = x.spaced || y.spaced
  return timed && x.nexus.id === y.nexus.id && x.nexus.minute === y.nexus.minute
}
/** The mod on Nexus Mods that an archive is from. */
export const nexusId = (archive: Variant['archive']) =>
  archive?.nexus?.modId ?? (archive ? nexusFile(archive.filename)?.id : undefined)
/** Whether an archive in the library is this file of its mod. */
export function isFile(
  archive: Variant['archive'],
  file: { fileId: number; filename: string },
): boolean {
  if (archive?.nexus?.fileId) return archive.nexus.fileId === file.fileId
  return sameFile(archive?.filename ?? '', file.filename)
}
/** The mod whose page this is the address of. */
export const pageId = (text: string) =>
  Number(/nexusmods\.com\/(?:games\/)?skyrimspecialedition\/mods\/(\d+)/i.exec(text)?.[1]) ||
  undefined
export const nexusPageOf = (id: number) =>
  'https://www.nexusmods.com/skyrimspecialedition/mods/' + id
export function nexusPage(archive: Variant['archive']): string | undefined {
  const id = nexusId(archive)
  return id ? nexusPageOf(id) : undefined
}

const VERSION = /^v?(\d+(?:\.\d+)*)$/i
/** Whether version `a` is older than `b`. Only sure of plain numbers, so anything else is not. */
export function older(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => VERSION.exec(v.trim())?.[1].split('.').map(Number))
  if (!x || !y) return false
  const at = Array.from({ length: Math.max(x.length, y.length) }, (_, i) => i).find(
    (i) => (x[i] ?? 0) !== (y[i] ?? 0),
  )
  return at !== undefined && (x[at] ?? 0) < (y[at] ?? 0)
}

/** Words after a version that mean that it is not finished. Other ones, as in 1.2a, come later. */
const UNFINISHED = /^(?:alpha|beta|dev|pre|preview|rc|test|wip)$/
/** Below zero if version `a` is older than `b`. */
export function byVersion(a: string, b: string): number {
  const [x, y] = [a, b].map(
    (v) =>
      v
        .toLowerCase()
        .replace(/^\s*v(?=\d)/, '')
        .match(/\d+|[a-z]+/g) ?? [],
  )
  // Unfinished, then nothing or 0, then other words, then numbers.
  const rank = (part = '0') => (UNFINISHED.test(part) ? -1 : !/^\d/.test(part) ? 0.5 : Number(part))
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const words = !!x[i] && !!y[i] && !/^\d/.test(x[i])
    const order = rank(x[i]) - rank(y[i]) || (words ? x[i].localeCompare(y[i]) : 0)
    if (order) return order
  }
  return 0
}
/** Puts the newest version of each mod first. Equal ones stay in the order of the library. */
export function newestFirst<T extends { modId: string; version: string }>(variants: T[]): T[] {
  const own = new Map<string, T[]>()
  for (const v of variants) {
    const list = own.get(v.modId)
    if (list) list.push(v)
    else own.set(v.modId, [v])
  }
  return [...own.values()].flatMap((list) => list.sort((a, b) => byVersion(b.version, a.version)))
}

/** 61k, 2.4M */
export function short(n: number): string {
  const [size, unit] = n >= 999_500 ? [n / 1e6, 'M'] : n >= 1000 ? [n / 1000, 'k'] : [n, '']
  return Number(size.toFixed(unit && size < 9.95 ? 1 : 0)) + unit
}

const ENTITIES: Record<string, string> = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  nbsp: ' ',
}
/** From the hosts that the CSP of the window allows. Anything can stand behind the address. */
const PICTURE =
  /(?:\[img\b[^[:]*?|<img\b[^<>]*?\ssrc\s*=[\s"']*)(https:\/\/(?:staticdelivery|images|media)\.nexusmods\.com\/[^\s"'<>[\]]+\.(?:png|jpe?g|gif|webp))/gi
/** The picture of a page, then those in its description. The API has no others. */
export function pictures(first: string | null, description: string): string[] {
  const own = Array.from(description.matchAll(PICTURE), ([, at]) => at)
  return [...new Set(first ? [first, ...own] : own)].slice(0, 12)
}
/** The paragraphs of a description, which has forum codes and HTML in it. */
export function plain(text: string): string[] {
  return text
    .replace(/\s*<br\s*\/?>[^\S\n]*/gi, '\n')
    .replace(/<\/(p|div|li|h\d)>/gi, '\n')
    .replace(/<[^<>]*>/g, '')
    .replace(/\[(img|youtube|video)\b[^\]]*\][^[]*\[\/\1\]/gi, '')
    .replace(/\s*\[\*\]\s*/g, '\n• ')
    .replace(
      /\[(?:\/(?:[a-z]+|\*)|(?:b|i|u|s|left|right|center|line|list|url|size|color|font|quote|code|spoiler|heading|email|indent|sub|sup)(?:=[^\]]*)?)\]/gi,
      '',
    )
    .replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|([a-z]+));/gi, (all, dec, hex, name) => {
      if (name) return ENTITIES[name.toLowerCase()] ?? all
      const code = parseInt(dec ?? hex, dec ? 10 : 16)
      return code && code <= 0x10ffff ? String.fromCodePoint(code) : ''
    })
    .replace(/[\u200b-\u200f\u202a-\u202e\u2066-\u2069\ufeff]/g, '')
    .split(/\n\s*\n/)
    .map((part) => part.trim().replace(/[^\S\n]*\n\s*/g, '\n'))
    .filter((part) => part && part !== '•')
}
