import type { NexusFile } from '../nexus'

/** The builds that a file is for. 1.6.1170 is 61170 here. `open` if it can be for later ones too,
 * that its author did not know. */
type Range = { from: number; to: number; open?: boolean }
/** `more` if the text leaves open that others work as well. */
type Said = { fits: Range[]; not: Range[]; more: boolean }

const number = (minor: string, build: string) => Number(minor) * 10000 + Number(build)
const all = (minor: number): Range => ({ from: minor * 10000, to: minor * 10000 + 9999 })
/** SKSE plugins for one side of these do not work on the other. */
const BREAKS = [60000, 60629, 70000]
const era = (build: number) => BREAKS.filter((start) => build >= start).length
/** When the builds came out that broke older SKSE plugins, in seconds since 1970. Before that, no
 * author could know them, whatever “and newer” says. */
const SINCE_BUILD = [
  { build: 60000, date: 1636588800 },
  { build: 70000, date: 1787097600 },
]
/** The builds that only GOG has. */
const GOG = [60659, 61179]

// Mods have numbers such as 1.5.2 too, so only builds that exist count.
// shortcut: knows Skyrim 1.4 (VR) to 1.7, add the next one when it is out
const BUILD =
  /(?<![\d.])1([._ ])(?:(4)\1(15)|(5)\1(16|23|39|50|53|62|73|80|97)|(6)\1(\d{3,4})|(7)\1(\d{2,4})|([567])\.[x*])(?:\.\d){0,2}(?!\d|\.\d)/gi
/** A version without its build, where nothing but the game can be meant. */
const SHORT =
  /(?:for skyrim(?: [as]e)? v?|\bAE ?\(?|\b(?:and|or|for) SE v?|[(/ ](?=1\.[567]\+)|(?<=1\.[567](?:\.\d+)*\+?(?: and |, ?| ?[/&] ?)))1\.([567])(?![.\d])(\+?)/gi
const NAMES = String.raw`(?:(?:skyrim|special|anniversary|edition|versions?|runtimes?|game|update|steam|gog|the|v|[as]e|sse)\W*)*$`
const before = (words: string) => new RegExp(`(?:${words})\\W{0,2}${NAMES}`, 'i')
const UP_TO = before(String.raw`\b(?:up to|until|till)\b|<=|≤`)
const UNDER = before(String.raw`\b(?:before|prior to|below|older than|lower than|pre)\b|<`)
const OVER = before(String.raw`\b(?:after|newer than|higher than|above|later than)\b|>`)
const SINCE = before(String.raw`\b(?:since|at least|starting with|starting from)\b|>=|≥`)
const RANGE = String.raw`[\s)]*(?:-?to-?|[-–—~]+|through|thru)\s*${NAMES}`
const TO = new RegExp('^' + RANGE, 'i')
/** The start can be older than anything on Steam. */
const FROM_OLD = new RegExp(String.raw`(?<!\d)1\.\d[\d.]*` + RANGE, 'i')
const NEWER =
  /^(?:\+|[\s)]{0,2}(?:(?:and|or) )?(?:probably )?(?:newer|later|higher|above|up\b|upwards?|onwards?|- future))/i
const OLDER = /^[\s)]{0,2}(?:(?:and|or) )?(?:older|lower|below|earlier|prior|before)\b/i
/** What follows is about something other than whether the file works. */
const BESIDE =
  /\b(?:no longer|not|n[’']t) (?:\w+ ){0,2}(?:required|needed?|necessary|(?:re)?tested|have)\b/i
/** Nor does this say what the file is for, but “Use this if you are on” does. */
const IF = /\b(?:if|unless)\b/i
const THIS_IF = /\b(?:this|only)\b[^,]*\bif\b/i
/** It is about a file on another page. */
const ELSEWHERE = /https?:|\bhere\b|\bavailable (?:from|at|on|in|under)\b|\bget (?:the )?v?$/i
const NOT = /\b(?:not?|never|incompatible|except|other than)\b|n[’']t\b/i

/** One that is named like this does not mean that the others do not work. */
const ADDS =
  /\b(?:add(?:s|ed|ing)?|includ\w+|tested|confirmed|also|even|updated?|now)\b|(?<!\d)\+\W*$/i
const ADDED = /^[\s)]*(?:(?:is|now) )?(?:support\b|compatib|works too)/i
const OTHERS =
  /\b(?:all|any|every)\b[^.\n]{0,25}\bversions?\b|\b(?:compatible|works?) with (?:\w+ ){0,2}(?:older|earlier|previous|other)\b|\buniversal\b|\bBEES\b|\bbackported extended\b|\b(?:previous|older|earlier|other) versions?\b[^.\n]{0,20}\b(?:still|compatible|supported|works?)\b|\bspecial edition ?(?:,|and|or|&|\/|\+) ?(?:skyrim )?anniversary edition\b(?!\W{0,3}\d)|\bS?SE ?(?:,|and|&|\/|\+) ?AE\b(?!\W{0,3}\d)/i
/** The numbers after it are those of the newer edition only. */
const WITH_SE =
  /\bS?SE ?(?:,|and|&|\/|\+) ?AE\b|\bSpecial Edition ?(?:,|and|&|\/|\+|i|und|y|e|et) ?Anniversary Edition\b(?! ?v?\d)/
const KNOWN = '97|353|629|640|659|1130|1170|1179|99|104'
const SLIPS = [
  new RegExp(String.raw`\b1\.([567]),?(${KNOWN})\b`, 'g'),
  new RegExp(String.raw`(?<=(?:skyrim|[as]e) ?)1([567])(${KNOWN})\b`, 'gi'),
  // 1.6.117x
  /\b1\.(6)\.(1\d\d)x/gi,
]

/** What a text says about the versions of Skyrim. `own` is the version of the file, and `date`
 * when it was uploaded. */
function read(raw: string, own: string | null | undefined, date: number | null | undefined): Said {
  const text = SLIPS.reduce(
    (text, slip, i) => text.replace(slip, i < 2 ? '1.$1.$2' : '1.$1.$20 - 1.$1.$29'),
    raw,
  )
  // The next build that breaks something came out after this file.
  const known = SINCE_BUILD.find((next) => date && date < next.date)
  const last = known ? known.build - 1 : Infinity
  // Some mods have versions such as 1.6.2 themselves, and call them 1.6.x.
  const mine = own?.match(/^v?(1\.[567])\b/)?.[1]
  /** Adds what a part of the text says, if it is about this file. */
  function add(range: Range, from: number, to: number) {
    const [clause] = text
      .slice(0, from)
      .split(/[.!?;|](?=\s)|\n|,? \bbut\b|, (?:use|get|download|see)\b/i)
      .slice(-1)
    const [rest] = text.slice(to).split(/[.!?;|](?=\s)|\n|, (?:use|get|download|see)\b/i)
    if (BESIDE.test(clause) || ELSEWHERE.test(rest) || ELSEWHERE.test(clause)) return
    if (IF.test(clause) && !THIS_IF.test(clause)) return
    if (ADDS.test(clause) || ADDED.test(rest)) said.more = true
    if (NOT.test(clause)) return void said.not.push(range)
    if (range.to === Infinity && range.from <= last && known)
      Object.assign(range, { to: last, open: true })
    said.fits.push(range)
  }
  const said: Said = { fits: [], not: [], more: OTHERS.test(text) }
  const found = [...text.matchAll(BUILD)]
  let range: Range | undefined
  for (const [i, match] of found.entries()) {
    const past = found[i - 1]
    const since = past ? past.index + past[0].length : 0
    const end = match.index + match[0].length
    const lead = text.slice(Math.max(since, match.index - 80), match.index)
    const rest = text.slice(end, end + 24)
    const [, , vr, vrBuild, five, fiveBuild, six, sixBuild, seven, sevenBuild, any] = match
    if (any && mine === '1.' + any) continue
    const build = vrBuild ?? fiveBuild ?? sixBuild ?? sevenBuild
    const at = build ? number((vr ?? five ?? six ?? seven)!, build) : 0
    const own = any ? all(Number(any)) : { from: at, to: at }
    if (range && TO.test(lead)) {
      range.to = Math.max(range.to, own.to)
      range.from = Math.min(range.from, own.from)
      if (NEWER.test(rest))
        Object.assign(range, { to: Math.max(range.to, last), open: known !== undefined })
      continue
    }
    range = own
    const newer = NEWER.test(rest) || SINCE.test(lead)
    const older = OLDER.test(rest) || UP_TO.test(lead) || (!past && FROM_OLD.test(lead))
    if (newer) range.to = Infinity
    if (older) range.from = 0
    if (!newer && !older && UNDER.test(lead)) {
      said.not.push({ from: range.from, to: Infinity })
      range = { from: 0, to: range.from - 1 }
    } else if (!newer && !older && OVER.test(lead)) range = { from: range.to + 1, to: Infinity }
    add(range, match.index, end)
  }
  for (const match of text.matchAll(SHORT)) {
    const [whole, minor, plus] = match
    if (mine === '1.' + minor) continue
    const short = all(Number(minor))
    add(plus ? { ...short, to: Infinity } : short, match.index, match.index + whole.length)
  }
  if (WITH_SE.test(text) && said.fits.length && said.fits.every(({ from }) => from >= 60000))
    said.fits.push({ from: 0, to: 59999 })
  return said
}

/** Descriptions can be long, but say this at the start. */
const MOST = 4000
const plain = (text: string | null) =>
  (text ?? '')
    .slice(0, MOST)
    .replace(/<br[^>]*>|<\/(?:p|li|div)>/gi, '\n')
    .replace(/<[^>]+>|\[\/?(?:[a-z]+\d?|\*)(?:=[^\]]*)?\]/gi, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/&nbsp;|[ \t]+/g, ' ')

/** 4 if this says that it works, 1 if it says so about a build that is close, 0 if it is for
 * another Skyrim, and undefined if it says nothing. */
function judge({ fits, not, more }: Said, game: number) {
  const has = (ranges: Range[]) => ranges.some(({ from, to }) => from <= game && game <= to)
  if (has(not)) return 0
  if (!fits.length) return undefined
  if (has(fits)) return 4
  if (fits.some(({ to, open }) => open && game > to)) return undefined
  const ends = fits.flatMap(({ from, to }) => [from, to])
  if (more) return undefined
  // Those below are VR, or anything older.
  const near = ends.filter((end) => end >= 50000 && !GOG.includes(end))
  return near.some((end) => era(end) === era(game)) ? 1 : 0
}

/** The editions in a text. SE also is the end of many names. */
function editions(text: string) {
  const own = new Set<string>()
  if (/(?:\b|[a-z])AE\b|anniversary/.test(text) || /anniversary edition/i.test(text)) own.add('ae')
  if (/(?:\b|[a-z])S?SE\b/.test(text) || /special edition/i.test(text)) own.add('se')
  if (/\bNG\b|all versions/i.test(text)) own.add('ae').add('se')
  if (/\bVR\b/.test(text)) own.add('vr')
  if (/\bGOG\b/i.test(text)) own.add('gog')
  if (/\bsteam\b/i.test(text)) own.add('steam')
  return own
}
type Named = Pick<NexusFile, 'name' | 'description'> &
  Partial<Pick<NexusFile, 'filename' | 'version' | 'date'>>
const nameOf = (file: Named) => file.name ?? file.filename ?? ''
/** Pages can have hundreds of files, which are all compared with each other. */
function remember<T>(work: (file: Named) => T) {
  const known = new WeakMap<Named, T>()
  return (file: Named) => {
    if (!known.has(file)) known.set(file, work(file))
    return known.get(file)!
  }
}
/** What a file is called without anything about versions, to find the same one for another game.
 * “4K” and “Part 2” are no versions. */
const core = remember((file) =>
  nameOf(file)
    .replace(/(?<=[a-z])(?:AE|S?SE)\b/g, '')
    .replace(
      /skse(?:64)? ?v?\d[\d.x]+|(?<!\bpart )\bv?\d+(?:[._ ]\d+)*(?:\.x+)?[a-jl-z]?\b\+?/gi,
      ' ',
    )
    .replace(
      /\b(?:[as]e|sse|vr|ng|gog|steam|special|anniversary|edition|skyrim|versions?|for|and|or|up|to|the|in|only|newer|later|above|higher|earlier|older|lower|below|runtime|beta)\b/gi,
      ' ',
    )
    .replace(/[^\p{L}\p{N}]+/gu, '')
    .toLowerCase(),
)

const only = (set: Set<string>) =>
  set.has('ae') === set.has('se') ? undefined : set.has('ae') ? 'ae' : 'se'
/** The only edition that a file is for, if it is named like that. */
const edition = remember((file) => {
  const set = editions(nameOf(file))
  const text = plain(file.description)
  if (OTHERS.test(text)) return undefined
  if (set.has('ae') || set.has('se')) return only(set)
  // A mention of an edition can be about anything else.
  return /\b(?:only|solo|users?)\b/i.test(text) ? only(editions(text)) : undefined
})

/** A version of Skyrim without its fourth number, which is always 0. */
export const shortGame = (version: string) => version.replace(/^(\d+\.\d+\.\d+)\.0$/, '$1')

/** The number of a version such as 1.6.1170, if it is one. */
function buildOf(runtime: string | null | undefined) {
  const [, minor, build] = runtime?.match(/^1\.(\d)\.(\d+)/) ?? []
  return build ? number(minor, build) : undefined
}

/** Whether this Skyrim has large ESL plugins without the mod that brings them to older ones. */
export const hasBees = (runtime: string | null | undefined) => (buildOf(runtime) ?? 0) >= 61130

/** How well a file fits this Skyrim: 4 if its author says so, 3 if that follows from the edition,
 * 2 if nobody knows, 1 if the author only names a build that is close, and 0 if it is for another
 * one. */
export function fitOf(file: Named, files: Named[], runtime: string | null | undefined) {
  const game = buildOf(runtime)
  if (!game) return 2
  const [name, about] = [nameOf(file), plain(file.description)]
  const own = editions(name)
  const flat = own.has('ae') || own.has('se')
  if (own.has('vr') && !flat) return 0
  const named = judge(read(name, file.version, file.date), game)
  const told = named === 4 ? undefined : judge(read(about, file.version, file.date), game)
  const says = named === undefined ? told : Math.max(named, told ?? 0)
  if (says === 0) return 0
  const gog = GOG.includes(game)
  // Without this, the file for the other store could win.
  if (own.has(gog ? 'steam' : 'gog') && !own.has(gog ? 'gog' : 'steam')) return says === 4 ? 3 : 0
  if (says !== undefined) return says
  const mine = edition(file)
  // An edition only tells something if there is the same file for the other one.
  const kin = core(file)
  const other = files.some((one) => core(one) === kin && (edition(one) ?? mine) !== mine)
  if (!mine || !other) return 2
  return (mine === 'ae') === game >= 60000 ? 3 : 0
}

/** Engine Fixes and the like have a second file that loads them, which goes beside the game. */
export const isLoader = (file: NexusFile | undefined) =>
  !!file && /\bpreloader\b/i.test(nameOf(file))
/** The main files, without one that only loads another. */
function mainsOf(files: NexusFile[]) {
  const all = files.filter((file) => file.category === 'MAIN')
  const own = all.filter((file) => !isLoader(file))
  return own.length ? own : all
}
/** The file that the author has put first. */
export function mainOf(files: NexusFile[]) {
  const main = mainsOf(files)
  return main.find((file) => file.primary) ?? (main.length === 1 ? main[0] : undefined)
}
/** Whether a file is the main one of its page, for whichever Skyrim. */
export function isMain(file: NexusFile, files: NexusFile[]) {
  const main = mainOf(files)
  const mains = main ? [main] : mainsOf(files)
  return file === main || (!!mains.length && mains.every((one) => core(one) === core(file)))
}

/** The build that a file is for, if its author names a single one. */
function single(file: NexusFile) {
  const { fits } = read(nameOf(file) + '\n' + plain(file.description), file.version, file.date)
  const [{ from } = { from: 0 }] = fits
  return fits.every((range) => range.from === from && range.to === from) ? from : 0
}
/** Authors upload the files for each Skyrim together, in any order. */
const WEEK = 7 * 24 * 60 * 60
/** Whether a file is only for older versions of Skyrim than this one. */
function isBefore(file: NexusFile, game: number) {
  const { fits } = read(nameOf(file) + '\n' + plain(file.description), file.version, file.date)
  return fits.length
    ? fits.every(({ to }) => to >= 50000 && to < game)
    : game >= 60000 && edition(file) === 'se'
}
/** Where the same file can be for another Skyrim. */
const BESIDES = ['OPTIONAL', 'MISCELLANEOUS', 'OLD_VERSION', 'ARCHIVED']
/** The other file that this one does not work without, if its author says so. */
export const loaderOf = (file: NexusFile | undefined, files: NexusFile[]) =>
  /\brequires? the preloader\b/i.test(plain(file?.description ?? ''))
    ? files.find((one) => one.category === 'MAIN' && isLoader(one))
    : undefined
/** The newest main file for this Skyrim, if it is clear which. Another one with the same name has to
 * do if no main file is for it. */
export function pick(files: NexusFile[], runtime: string | null | undefined) {
  const lead = mainOf(files)
  const game = buildOf(runtime)
  if (!game) return lead
  const rank = new Map(files.map((file) => [file, fitOf(file, files, runtime)]))
  const best = (some: NexusFile[]) =>
    [...some].sort((a, b) => rank.get(b)! - rank.get(a)! || (b.date ?? 0) - (a.date ?? 0))[0]
  const mains = mainsOf(files)
  const good = mains.filter((file) => rank.get(file))
  if (lead && rank.get(lead)) {
    // An author who says nothing about the first file usually means that it is for everybody.
    if (rank.get(lead) === 2) return lead
    const same = files.filter((file) => file.category !== 'REMOVED' && core(file) === core(lead))
    const first = best(same.filter((file) => good.includes(file)))
    if (rank.get(first)! > 2) return first
    // SKSE and the like only work with the very build that they name.
    const besides = same.filter((file) => BESIDES.includes(file.category ?? ''))
    const exact = single(lead) && best(besides.filter((file) => single(file) === game))
    return exact || lead
  }
  const bad = mains.filter((file) => !rank.get(file))
  /** Whether one that says nothing came out long before the one for an older Skyrim. */
  const past = (file: NexusFile, one: NexusFile) =>
    rank.get(file) === 2 &&
    edition(file) !== 'ae' &&
    isBefore(one, game) &&
    (file.date ?? 0) < (one.date ?? 0) - WEEK
  /** Whether it is the one for this Skyrim because the same file is there for another one. */
  const rest = (file: NexusFile) => bad.some((one) => core(one) === core(file) && !past(file, one))
  const same = (some: NexusFile[]) => new Set(some.map(core)).size === 1
  if (good.length) {
    const sure = good.filter((file) => rank.get(file)! > 2 || rest(file))
    // Without a first one, any other file could be needed as well.
    return same(sure) && (lead || sure.length === good.length || same(good))
      ? best(sure)
      : undefined
  }
  const kin = lead ? core(lead) : same(mains) ? core(mains[0]) : undefined
  const old = files.filter(
    (file) => BESIDES.includes(file.category ?? '') && rank.get(file)! > 2 && core(file) === kin,
  )
  return best(old)
}

/** Whether the page only has main files for another Skyrim, as far as it says. */
export function lacks(files: NexusFile[], runtime: string | null | undefined) {
  const mains = mainsOf(files)
  return mains.length > 0 && mains.every((file) => !fitOf(file, files, runtime))
}
/** The newest file that can take the place of one that does not work with this Skyrim. */
export function instead(own: NexusFile | undefined, files: NexusFile[], runtime: string | null) {
  const main = pick(files, runtime)
  if (!own || (main && core(main) === core(own))) return main === own ? undefined : main
  const fits = (file: NexusFile) => fitOf(file, files, runtime)
  return files
    .filter(
      (file) =>
        file !== own &&
        !['REMOVED', 'UPDATE'].includes(file.category ?? '') &&
        core(file) === core(own),
    )
    .filter((file) => fits(file) > 2)
    .sort((a, b) => (b.date ?? 0) - (a.date ?? 0))[0]
}
