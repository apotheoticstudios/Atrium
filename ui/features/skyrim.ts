import type { NexusFile } from '../nexus'

/** The builds that a file is for. 1.6.1170 is 61170 here. */
type Range = { from: number; to: number }
/** `more` if the text leaves open that others work as well. */
type Said = { fits: Range[]; not: Range[]; more: boolean }

const number = (minor: string, build: string) => Number(minor) * 10000 + Number(build)
const all = (minor: number): Range => ({ from: minor * 10000, to: minor * 10000 + 9999 })
/** SKSE plugins for one side of these do not work on the other. */
const BREAKS = [60000, 60629, 70000]
const era = (build: number) => BREAKS.filter((start) => build >= start).length
/** The builds that only GOG has. */
const GOG = [60659, 61179]

// Mods have numbers such as 1.5.2 too, so only builds that exist count.
// shortcut: knows Skyrim 1.4 (VR) to 1.7, add the next one when it is out
const BUILD =
  /(?<![\d.])1([._ ])(?:(4)\1(15)|(5)\1(16|23|39|50|53|62|73|80|97)|(6)\1(\d{3,4})|(7)\1(\d{2,4})|([567])\.[x*])(?:\.0|\.1)?(?!\d|\.\d)/gi
/** A version without its build, where nothing but the game can be meant. */
const SHORT =
  /(?:for skyrim(?: [as]e)? v?|\bAE ?\(?|\b(?:and|or|for) SE v?|[(/ ](?=1\.[67]\+)|(?<=1\.[567]\+?(?: and |, ?| ?[/&] ?)))1\.([567])(?![.\d])(\+?)/gi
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
const BESIDE = /\b(?:no longer|not|n[’']t) (?:\w+ )?(?:required|needed?|necessary|tested|have)\b/i
const NOT = /\b(?:not?|never|incompatible|except)\b|n[’']t\b/i

/** One that is named like this does not mean that the others do not work. */
const ADDS = /\b(?:add(?:s|ed|ing)?|includ\w+|tested|confirmed|also|even|updated?|now)\b|\+\W*$/i
const ADDED = /^[\s)]*(?:(?:is|now) )?(?:support\b|compatib|works too)/i
const OTHERS =
  /\b(?:all|any|every)\b[^.\n]{0,25}\bversions?\b|\b(?:previous|older|earlier|other) versions?\b[^.\n]{0,20}\b(?:still|compatible|supported|works?)\b|\bS?SE ?(?:,|and|&|\/|\+) ?AE\b(?!\W{0,3}\d)/i
/** The numbers after it are those of the newer edition only. */
const WITH_SE = /\bS?SE ?(?:,|and|&|\/|\+) ?AE\b/
const KNOWN = '97|353|629|640|659|1130|1170|1179|99|104'
const SLIPS = [
  new RegExp(String.raw`\b1\.([567]),?(${KNOWN})\b`, 'g'),
  new RegExp(String.raw`(?<=(?:skyrim|[as]e) ?)1([567])(${KNOWN})\b`, 'gi'),
]

/** What a text says about the versions of Skyrim. */
function read(raw: string): Said {
  const text = SLIPS.reduce((text, slip) => text.replace(slip, '1.$1.$2'), raw)
  const said: Said = { fits: [], not: [], more: OTHERS.test(text) }
  const found = [...text.matchAll(BUILD)]
  for (const [i, match] of found.entries()) {
    const past = found[i - 1]
    const since = past ? past.index + past[0].length : 0
    const lead = text.slice(Math.max(since, match.index - 80), match.index)
    const rest = text.slice(match.index + match[0].length).slice(0, 24)
    const [, , vr, vrBuild, five, fiveBuild, six, sixBuild, seven, sevenBuild, any] = match
    const minor = vr ?? five ?? six ?? seven
    const range = any
      ? all(Number(any))
      : { from: number(minor, (vrBuild ?? fiveBuild ?? sixBuild ?? sevenBuild)!), to: 0 }
    if (!any) range.to = range.from
    const last = said.fits.at(-1)
    if (past && last && TO.test(lead)) {
      last.to = Math.max(last.to, range.to)
      last.from = Math.min(last.from, range.from)
      continue
    }
    const newer = NEWER.test(rest) || SINCE.test(lead)
    const older = OLDER.test(rest) || UP_TO.test(lead) || (!past && FROM_OLD.test(lead))
    if (newer) range.to = Infinity
    if (older) range.from = 0
    if (newer || older) {
      // This is all there is to it.
    } else if (UNDER.test(lead)) {
      said.not.push({ from: range.from, to: Infinity })
      Object.assign(range, { from: 0, to: range.from - 1 })
    } else if (OVER.test(lead)) Object.assign(range, { from: range.to + 1, to: Infinity })
    const clause = text
      .slice(0, match.index)
      .split(/[.!?;|](?=\s)|\n|,? \bbut\b|, use\b/i)
      .at(-1)!
    if (BESIDE.test(clause)) continue
    if (ADDS.test(clause) || ADDED.test(rest)) said.more = true
    said[NOT.test(clause) ? 'not' : 'fits'].push(range)
  }
  for (const {
    0: { length },
    1: minor,
    2: plus,
    index,
  } of text.matchAll(SHORT)) {
    const range = all(Number(minor))
    said.fits.push(plus ? { ...range, to: Infinity } : range)
    if (ADDED.test(text.slice(index + length))) said.more = true
  }
  if (WITH_SE.test(text) && said.fits.every(({ from }) => from >= 60000))
    said.fits.push({ from: 0, to: 59999 })
  return said
}

/** Descriptions can be long, but say this at the start. */
const MOST = 4000
const plain = (text: string | null) =>
  (text ?? '')
    .slice(0, MOST)
    .replace(/<br[^>]*>|<\/(?:p|li|div)>/gi, '\n')
    .replace(/<[^>]+>|\[\/?[^\]]+\]/g, ' ')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/&nbsp;|[ \t]+/g, ' ')

/** 3 if this says that it works, 1 if it says so about a build that is close, 0 if it is for
 * another Skyrim, and undefined if it says nothing. */
function judge({ fits, not, more }: Said, game: number) {
  const has = (ranges: Range[]) => ranges.some(({ from, to }) => from <= game && game <= to)
  if (has(not)) return 0
  if (!fits.length) return undefined
  if (has(fits)) return 3
  const ends = fits.flatMap(({ from, to }) => [from, to])
  return ends.some((end) => !GOG.includes(end) && era(end) === era(game)) ? 1 : more ? undefined : 0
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
type Named = Pick<NexusFile, 'name' | 'description'> & { filename?: string }
const nameOf = (file: Named) => file.name ?? file.filename ?? ''
/** What a file is called without anything about versions, to find the same one for another game. */
const core = (file: Named) =>
  nameOf(file)
    .replace(/(?<=[a-z])(?:AE|S?SE)\b/g, '')
    .replace(/skse(?:64)? ?v?\d[\d.x]+|\bv?\d+(?:[._ ]\d+)*(?:\.x)?[a-z]?\b\+?/gi, ' ')
    .replace(
      /\b(?:[as]e|sse|vr|ng|gog|steam|special|anniversary|edition|skyrim|versions?|for|and|or|up|to|the|in|only|newer|later|above|higher|earlier|older|lower|below|runtime|beta)\b/gi,
      ' ',
    )
    .replace(/[^\p{L}\p{N}]+/gu, '')
    .toLowerCase()

/** The number of a version such as 1.6.1170, if it is one. */
function buildOf(runtime: string | null | undefined) {
  const [, minor, build] = runtime?.match(/^1\.(\d)\.(\d+)/) ?? []
  return build ? number(minor, build) : undefined
}

/** How well a file fits this Skyrim: 3 if its author says so, 2 if that follows from the edition,
 * 1 if nobody knows, and 0 if it is for another one. */
export function fitOf(file: Named, files: Named[], runtime: string | null | undefined) {
  const game = buildOf(runtime)
  if (!game) return 1
  const [name, about] = [nameOf(file), plain(file.description)]
  const own = editions(name)
  const flat = own.has('ae') || own.has('se')
  if (own.has('vr') && !flat) return 0
  const named = judge(read(name), game)
  const told = named === 3 ? undefined : judge(read(about), game)
  const says = named === undefined ? told : Math.max(named, told ?? 0)
  if (says === 0) return 0
  const gog = GOG.includes(game)
  // Without this, the file for the other store could win.
  if (own.has(gog ? 'steam' : 'gog') && !own.has(gog ? 'gog' : 'steam')) return says === 3 ? 2 : 0
  if (says !== undefined) return says
  const only = (set: Set<string>) =>
    set.has('ae') === set.has('se') ? undefined : set.has('ae') ? 'ae' : 'se'
  const edition = (one: Named) => {
    const set = editions(nameOf(one))
    return only(set.has('ae') || set.has('se') ? set : editions(plain(one.description)))
  }
  const mine = edition(file)
  // An edition only tells something if there is the same file for the other one.
  const kin = core(file)
  const other = files.some((one) => core(one) === kin && (edition(one) ?? mine) !== mine)
  if (!mine || !other) return 1
  return (mine === 'ae') === game >= 60000 ? 2 : 0
}

/** The file that the author has put first. */
export function mainOf(files: NexusFile[]) {
  const main = files.filter((file) => file.category === 'MAIN')
  return main.find((file) => file.primary) ?? (main.length === 1 ? main[0] : undefined)
}
/** Whether a file is the main one of its page, for whichever Skyrim. */
export function isMain(file: NexusFile, files: NexusFile[]) {
  const main = mainOf(files)
  const mains = main ? [main] : files.filter((one) => one.category === 'MAIN')
  return file === main || (!!mains.length && mains.every((one) => core(one) === core(file)))
}

/** The newest main file for this Skyrim, if it is clear which. An old one has to do if nothing
 * newer is for it. */
export function pick(files: NexusFile[], runtime: string | null | undefined) {
  const lead = mainOf(files)
  if (!buildOf(runtime)) return lead
  const rank = new Map(files.map((file) => [file, fitOf(file, files, runtime)]))
  const best = (some: NexusFile[]) =>
    [...some].sort((a, b) => rank.get(b)! - rank.get(a)! || (b.date ?? 0) - (a.date ?? 0))[0]
  const mains = files.filter((file) => file.category === 'MAIN')
  const good = mains.filter((file) => rank.get(file))
  if (lead && rank.get(lead)) {
    const first = best(good.filter((file) => core(file) === core(lead)))
    return rank.get(first)! > rank.get(lead)! ? first : lead
  }
  const bad = new Set(mains.filter((file) => !rank.get(file)).map(core))
  const same = (some: NexusFile[]) => new Set(some.map(core)).size === 1
  if (good.length) {
    const sure = good.filter((file) => rank.get(file)! > 1 || bad.has(core(file)))
    // Without a first one, any other file could be needed as well.
    return same(sure) && (lead || sure.length === good.length) ? best(sure) : undefined
  }
  const kin = lead ? core(lead) : same(mains) ? core(mains[0]) : undefined
  const old = files.filter(
    (file) =>
      ['OLD_VERSION', 'ARCHIVED'].includes(file.category ?? '') &&
      rank.get(file)! > 1 &&
      core(file) === kin,
  )
  return best(old)
}

/** Whether the page only has main files for another Skyrim, as far as it says. */
export function lacks(files: NexusFile[], runtime: string | null | undefined) {
  const mains = files.filter((file) => file.category === 'MAIN')
  return mains.length > 0 && mains.every((file) => !fitOf(file, files, runtime))
}
/** The newest file that can take the place of one that does not work with this Skyrim. */
export function instead(own: NexusFile | undefined, files: NexusFile[], runtime: string | null) {
  const main = pick(files, runtime)
  if (!own || (main && core(main) === core(own))) return main === own ? undefined : main
  const fits = (file: NexusFile) => fitOf(file, files, runtime)
  return files
    .filter((file) => file !== own && file.category !== 'REMOVED' && core(file) === core(own))
    .filter((file) => fits(file) > 1)
    .sort((a, b) => (b.date ?? 0) - (a.date ?? 0))[0]
}
