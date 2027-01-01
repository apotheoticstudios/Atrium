import {
  Fragment,
  useCallback,
  useEffect,
  useLayoutEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefCallback,
  type RefObject,
  type ComponentProps,
  type CSSProperties,
  type SyntheticEvent,
} from 'react'
import { createPortal, flushSync } from 'react-dom'
import type { DeploymentState } from '../deployment'
import { keep, read, useKept } from '../kept'
import {
  TOOLS,
  type InSaves,
  type ModMenu,
  type ModSetting,
  type ModSettings as Found,
  type Saves,
  type Value,
  wanting,
} from '../modsettings'
import type { Desk } from '../requests'
import type { Profile, Target } from '../types'
import { Icon, type IconName } from '../icons'
import { Bench, Find, Part, Switch } from './Bench'
import { Track } from './Downloads'
import { failure } from './failure'
import { hint } from './Hint'
import { chordOf, codeOf, GOOD, isHeld, keyName, kindOf, mouseCode, pressOf } from './keys'
import { Keyboard, type KeyUse } from './Keyboard'
import type { Note } from './Notice'
import { inParts, RailLine, railKeys, type Worst } from './Rail'
import { Tool } from './Toolbar'
import { count, list, moment } from './words'

/** What is chosen at the left for the keys of all mods, and for all that changed. No mod has these names. */
const KEYS = ''
const CHANGED = '\n'
const EARLIER = '\t'
const FRESH = '\f'
const THEIRS = '\v'
/** The page for what is set in every save. The window can open there too, or at the mod behind it, or
 * at the first one of several, each in its line. */
export const SAVES = '\r'
/** What a setting was until a change here was saved. */
type Before = {
  at: number
  profile: string
  id: string
  value: Value
  /** Not Atrium changed it, but the game or somebody by hand, before `at`. */
  outside?: boolean
}
const LOG = 'changed-settings'
const LATEST = 500
/** How many changes the program gets at once. */
const AT_ONCE = 100
/** A page with more settings than this has its headlines at the left, but not hundreds of them. */
const TALL = 40
const MOST_HEADLINES = 30
const TWICE: Worst = { icon: 'warning', name: 'A key does two things', color: 'warning' }
const HARM: Worst = { icon: 'warning', name: 'Its author warns about a value', color: 'warning' }
const DAMAGED: Worst = {
  icon: 'warning',
  name: 'Its settings file is damaged',
  color: 'warning',
}
const NOT_SET: Worst = { icon: 'warning', name: 'Something is not set', color: 'warning' }
/** Before a game, a menu can have its names in other letters than after it, and so can two versions
 * of a mod. Skyrim does not tell them apart, but these files do. */
const small = (key: string) => {
  const own = /\.(?:json|toml)\n([^]*)/i.exec(key)?.[1] ?? ''
  return key.slice(0, key.length - own.length).toLowerCase() + own
}
const keyOf = (menu: Pick<ModMenu, 'name'>, id = '') => small(menu.name + '\n' + id)
/** There can be 27,000 settings, and each change asks for all of their IDs several times. */
const IDS = new WeakMap<ModSetting, string>()
const idOf = (menu: ModMenu, setting: ModSetting) => {
  const known = IDS.get(setting) ?? keyOf(menu, setting.id)
  IDS.set(setting, known)
  return known
}
/** A change that waits for Save: a value, or whether something is set in every save. */
type Draft = { value: Value; reset?: boolean } | { on: boolean }
/** In the order in which they were made, by `idOf`. A mod has no ID there, and everything no name. */
type Drafts = Record<string, Draft>
const DRAFTS = 'unsaved-settings'
const EVERYTHING = '\n'
const draftsOf = (profile: string): Drafts => {
  const kept = read<Record<string, Drafts>>(DRAFTS, {})[profile] ?? {}
  return Object.fromEntries(Object.entries(kept).map(([key, draft]) => [small(key), draft]))
}
const changesUntilNow = () =>
  read<Before[]>(LOG, []).map((before) => ({ ...before, id: small(before.id) }))
/** What was in the files the last time, by profile and mod: what its defaults added up to, and the
 * values that are not these. */
const SEEN = 'seen-settings'
type Seen = Record<string, [defaults: number, values: Record<string, Value>]>
/** Everything that Atrium keeps in the window has to fit into about five times as much. */
const MOST_SEEN = 1_000_000
/** Atrium can know a switch or a colour now that was only a number or a text to it when it kept this
 * value. Null if nobody can compare it with what is there now. */
const asNow = (setting: ModSetting, value: Value) => {
  if (setting.kind === 'toggle' && typeof value === 'number') return value !== 0
  if (setting.kind === 'color') return String(value).startsWith('#') ? value : null
  // A key can become a combination, which is a text.
  const isSame = typeof value === typeof setting.value
  return isSame || setting.kind === 'key' || setting.value === null ? value : null
}
/** Keeps what is in the files now. What was another value the last time goes into the log, unless
 * Atrium just saved it itself. */
function look(profile: string, { mods }: Found, isOwn: boolean) {
  const seen = read<Seen>(SEEN, {})
  const now: Seen = {}
  const news = new Map<string, Before>()
  for (const menu of mods) {
    // The menus in a save have the values of that save, and the next one has others.
    const settings = menu.pages
      .flatMap(({ settings }) => settings)
      .filter(({ place, value }) => place !== 'game' && place !== 'save' && value !== null)
    if (!settings.length) continue
    let sum = 0
    const values: Record<string, Value> = {}
    for (const { id, value, default: brought } of settings) {
      if (brought !== null)
        for (const letter of `${id}=${brought}\n`) sum = (sum * 31 + letter.codePointAt(0)!) | 0
      if (value !== brought) values[id] = value
    }
    const key = (menu.shared ? '' : profile) + '\n' + keyOf(menu)
    now[key] = [sum, values]
    const [before, old] = seen[key] ?? []
    // Another version of the mod, or another mod that wins the file, changes values too.
    if (isOwn || !old || before !== sum) continue
    for (const setting of settings) {
      const value = asNow(setting, old[setting.id] ?? setting.default)
      const id = idOf(menu, setting)
      if (value !== null && value !== setting.value)
        news.set(id, { at: Date.now(), profile, id, value, outside: true })
    }
  }
  const all = { ...seen, ...now }
  keep(SEEN, JSON.stringify(all).length > MOST_SEEN ? now : all)
  if (!news.size) return
  // Some mods write a value after each game, and one line of it is enough.
  const log = read<Before[]>(LOG, []).filter(
    (one) => !(one.outside && one.profile === profile && news.has(small(one.id))),
  )
  keep(LOG, [...log, ...news.values()].slice(-LATEST))
}
/** The next save that is loaded gives its settings to all others. */
const TAKE = '\t'
/** What waits for a mod that is gone. Off means that nobody wants it any more. */
const goneOf = (name: string) => small(TAKE + name)
const order = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
type Line = { menu: ModMenu; setting: ModSetting }
type Use = { menu: ModMenu; setting: ModSetting; value: Value }
/** Two keys of one mod that are the same from the start are meant so, such as for two menus. */
const isMeant = (...both: [Use, Use]) =>
  both[0].menu.name === both[1].menu.name &&
  both.every(({ setting, value }) => value === setting.default)
/** MCM Helper brings the menu of SkyUI. Most of its keys only count in the inventory and the like, so
 * the same key can do something else outside. */
const isInside = ({ menu, setting }: Line) =>
  menu.name === 'SkyUI_SE' && !setting.id.includes('Hotkey')
type Beside = Found['game'][number]
const makerOf = ({ by }: Beside) => by ?? 'Skyrim'
/** After the key of one that only counts in menus. */
const INSIDE = '\n'
/** No setting has such an ID. */
const idBeside = ({ by, title }: Beside) => '\n' + (by ? by + ': ' : '') + title
/** Two that have the same key. With another key, they are another pair. */
const pairOf = (value: Value, ...both: [string, string]) =>
  [pressOf(value), ...both.sort()].join('\n')
/** All that a setting can be, if each value has a name. */
const namesOf = (setting: ModSetting): [Value, string][] => {
  if (setting.kind === 'slider' || setting.kind === 'number') return setting.names ?? []
  // The file can have another spelling than its explanation.
  const isNow = (word: string) => String(setting.value).toLowerCase() === word.toLowerCase()
  if (setting.kind === 'text')
    return (setting.words ?? []).map((word) => [isNow(word) ? setting.value : word, word])
  if (setting.kind !== 'list') return []
  const isPlace = typeof setting.value === 'number'
  return setting.options.map((option, i) => [
    isPlace ? i : option,
    plain(setting.labels[i] ?? option),
  ])
}
const ON = /^(on|yes|true|enabled?|active)$/i
const OFF = /^(off|no|false|disabled?|inactive)$/i
/** What off and on are. Some mods write a switch as a number, or as a list of two words. */
const switchOf = (setting: ModSetting): [off: Value, on: Value] | undefined => {
  if (setting.kind === 'toggle') return [false, true]
  const names = namesOf(setting)
  const find = (words: RegExp) => names.find(([, name]) => words.test(name.trim()))?.[0]
  const [off, on] = [find(OFF), find(ON)]
  if (names.length !== 2 || off === undefined || on === undefined) return
  // A file can have another number than its explanation says.
  return [off, on, null].includes(setting.value) ? [off, on] : undefined
}
/** A number as the game writes it, but never without a decimal that counts. */
const written = (setting: ModSetting, value: Value) => {
  if (typeof value !== 'number') return String(value ?? '')
  const short = String(Number(value.toFixed(6)))
  if (setting.kind !== 'slider' || !setting.format) return short
  return setting.format.replace(/\{(\d*)\}/, (_, digits: string) => {
    const text = value.toFixed(Math.min(Number(digits), 6))
    return Number(text) === Number(short) ? text : short
  })
}
const inWords = (setting: ModSetting, value: Value) => {
  if (value === null) return 'not known'
  const both = switchOf(setting)
  if (both?.includes(value)) return value === both[1] ? 'On' : 'Off'
  if (setting.kind === 'key') return keyName(value)
  return namesOf(setting).find(([own]) => own === value)?.[1] ?? written(setting, value)
}
const ICONS: Record<ModSetting['kind'], IconName | undefined> = {
  ...{ toggle: 'switch', slider: 'number', number: 'number', list: 'choice' },
  ...{ text: 'text', color: 'colour', key: 'key', shown: undefined },
}
/** What nobody can set is no setting. */
const isSetting = ({ kind }: ModSetting) => kind !== 'shown'
/** Any other can be set, also if nobody knows its value yet: in a save that our part in the game has
 * not seen, or if the mod only writes its file in the game. */
const isFixed = ({ place }: ModSetting) => place === 'game'
/** A value as it looks in its control: a key as a key, and a colour with the colour itself. */
const Shown = ({
  setting,
  value,
  short = false,
}: {
  setting: ModSetting
  value: Value
  /** There is no room for the code of a colour. */
  short?: boolean
}) => {
  const words = inWords(setting, value) || (isSetting(setting) ? 'nothing' : '')
  if (setting.kind === 'key' && chordOf(value).key > 0) return <kbd>{words}</kbd>
  if (setting.kind !== 'color' || !value) return words
  return (
    <>
      <i className="patch" style={{ backgroundColor: String(value).slice(0, 7) }} />
      {!short && words}
    </>
  )
}
/** Menus can have the tags for colours and sizes in a text that the game knows. */
/** The file of an SKSE plugin, as guides name it. The menus of other mods have none that matters. */
const fileOf = ({ name }: ModMenu) => (name.includes('.') ? name : undefined)
const plain = (text: string) =>
  text
    .replace(/<br\b[^>]*>/gi, '\n')
    .replace(/<\/?(font|b|i|u|p|img)\b[^>]*>/gi, '')
    .trim()
/** Many files have their lines cut at one width, in the middle of a sentence. */
const joined = (text: string) => text.replace(/(\S.{40,}[\w,"')])\n(?=[a-z("'])/g, '$1 ')
const CODES =
  /scan[ -]?codes?\b|virtual[ -]?key|\bkey ?codes?\b|directx|directinput|\bdx\b|\bdik_|\b0x[\da-f]+|https?:|'\+'|with \+/i
/** Nobody has to know how a file writes a key, since pressing the key is enough here. */
const withoutCodes = (help: string) =>
  help
    .replace(/\s*[([][^()[\]]*[)\]]/g, (all) => (CODES.test(all) ? '' : all))
    .split('\n')
    .map((line) =>
      line
        .split(/(?<=[.!?;])\s+/)
        .map((sentence) => {
          const at = sentence.search(CODES)
          if (at < 0) return /^(default\W+)?-?\d+\s*(=|:|-|is\b)/i.test(sentence) ? '' : sentence
          // As in `Opens the menu, 0x24 is Home`.
          const before = sentence.slice(0, sentence.lastIndexOf(',', at)).trim()
          return !sentence.slice(0, at).includes(',') ||
            /^(for example|e\.g|see|or)\b/i.test(before)
            ? ''
            : `${before}.`
        })
        .filter(Boolean)
        .join(' '),
    )
    .filter(Boolean)
    .join('\n')
/** As in `0 = `, `1: ` or `2 - `. */
const NUMBER = /(^|[\s,;(|/])-?\d+\s*(?:[=-]>|[=:)–—-])\s*/g
const letters = (text: string) => text.replace(/[^\p{L}\p{N}]+/gu, '').toLowerCase()
const OFF_ON = /^((off|on|no|yes|false|true|disabled?|enabled?)\W*)+$/i
/** As in `Follows you, 0 = off, 1 = on`, which every switch is. In a sentence of its own, its dot
 * belongs to it. */
const SWITCH = (() => {
  const is = (number: number, words: string) =>
    `${number}\\s*(?:[=-]>|[=:–—-])\\s*(?:${words}|${number ? 'enabled?' : 'disabled?'})`
  const [off, on] = [is(0, 'off|no|false'), is(1, 'on|yes|true')]
  const gap = '[ \\t]*(?:[,;/|.]|or|and)?[ \\t]*'
  const both = `(?:${off}${gap}${on}|${on}${gap}${off})\\b(?![ \\t]*\\()`
  const alone = `(?<=^|[.!?][ \\t]+)${both}\\.?`
  return RegExp(`${alone}|(?<![.!?\\s])[ \\t,;:([-]*\\b${both}[ \\t]*[)\\]]?`, 'gim')
})()
/** What a setting is for. Nobody needs the numbers behind a switch or a list, or its names twice. */
export const helpOf = (setting: ModSetting) => {
  const isSwitch = setting.kind === 'toggle' && setting.place === 'plugin'
  // As in `Default[1]` of RaceMenu.
  const help = joined(plain(setting.help))
    .replace(/\bDefault\[(.+?)\]/g, 'Default: $1')
    .replace(/\b(default)(?: is|\s*[:=])\s*(?:(1|true)|0|false)\b/gi, (all, word, on) =>
      isSwitch ? `${word}: ${on ? 'On' : 'Off'}` : all,
    )
  if (setting.kind === 'key') return withoutCodes(help)
  const lines = help.split('\n')
  const bare = (line: string) => line.replace(NUMBER, '$1')
  if (setting.kind === 'toggle')
    return (
      lines
        .filter((line) => bare(line) === line || !OFF_ON.test(bare(line)))
        .join('\n')
        .replace(SWITCH, '')
        .replace(
          /(^|[,;(]\s*)(?:\w+\s*=\s*)?([01])\s*[=:]\s+(?=\S)/gm,
          (_, before, number) => before + (number === '1' ? 'On: ' : 'Off: '),
        )
        // As in `1 holds it, 0 lets it go.`
        .replace(
          /(^|[.,;(:]\s+)([01]) (?=[a-z]+s\b)(?!turns it|(?:second|minute|hour|day|time|unit|frame)s)/gm,
          (_, before, number) => before + (number === '1' ? 'On: ' : 'Off: '),
        )
        // As in `Set this to 0 if you have another lamp.`
        .replace(
          /\bset(?:t(ing))? (?:(?:this|it) )?to ([01])(?= (?:if|for|will|to(?! enable))\b)/gi,
          (all, ing = '', number) =>
            `${all[0] === 'S' ? 'T' : 't'}urn${ing} this ${number === '1' ? 'on' : 'off'}`,
        )
        .replace(
          /\b(if|when) set to ([01])\b/gi,
          (_, when, number) => `${when} ${number === '1' ? 'on' : 'off'}`,
        )
        .trim()
    )
  const names = (('names' in setting && setting.names) || []).map(([, name]) => letters(name))
  if (!names.length) return help
  const others = lines.filter((line) => letters(bare(line)) !== names.join(''))
  const rest = others.filter((line) => bare(line) === line || !names.includes(letters(bare(line))))
  const said = rest.length + names.length === others.length ? rest : others
  return said.join('\n').replace(/(^|[\s,;(])-?\d+\s*=\s*/g, '$1')
}
const WARNS = [
  /\bwarning\b|\bexperimental\b|\bunstable\b|\bown risk\b|not (be )?recommended|n't recommend/,
  /recommended to (leave|keep)|^(please )?(do not|don't|never|avoid) (chang|touch|edit|modif|disabl|us)/,
  /\b(can|may|might|could|will|caus\w*|lead\w* to) (\w+ ){0,4}(crash|ctds?\b)/,
  /\b(break|corrupt|damage|ruin)\w* (\w+ ){0,2}(saves?|game|things|quests?|scripts?|physics)\b/,
]
/** What speaks against a value. Only its author knows that, so these are their words. */
export const harmOf = (setting: ModSetting, value: Value) => {
  const { default: brought } = setting
  // What the mod came with is what its author wants.
  if (value === null || value === brought || (brought === null && value !== false)) return
  const help = plain(setting.help)
  const isFix = /\bfix(es)?\b.*\bcrash/i.test(`${nameOf(setting)}: ${help}`)
  if (isFix && value === false) return 'This is off, but it fixes a crash.'
  if (isFix || brought === null) return
  const said = help.split(/\n|(?<=[.!?])\s+/).find((sentence) => {
    const text = sentence.trim().toLowerCase().replaceAll('’', "'")
    if (!WARNS.some((words) => words.test(text))) return false
    // As in `Values lower than 0.25 are not recommended`.
    const than = (words: string) =>
      Number(text.match(RegExp(`\\b(?:${words})\\b[^\\d-]*(-?\\d+(?:\\.\\d+)?)`))?.[1] ?? NaN)
    const isFine =
      Number(value) >= than('lower|less|smaller|below|under') ||
      Number(value) <= than('higher|more|greater|larger|above|over')
    return !isFine
  })
  return said && `Its author says: “${said.trim()}”`
}
/** Longer explanations open on demand, so that the list can be looked through. */
const LONG = 240
/** One look finds something among so many settings, so there is no search. */
const FEW = 5
/** The same for categories among so many mods. */
const MANY = 12
/** What has no mod, and mods without a category. */
const OTHER = 'Other'
const categoryOf = ({ category }: ModMenu) => category ?? OTHER

type Props = {
  /** What the search has from the start, such as the name of one setting. */
  at?: string
  desk: Desk
  profile: Profile
  /** The other profiles, whose settings can be taken over. */
  others: Profile[]
  installed: DeploymentState | undefined
  /** Why nothing can change now. */
  off?: string
  /** Saves what is open and says what the revision of this profile is. */
  save: () => Promise<Target>
  /** For a new mod in the library. */
  refresh: () => Promise<unknown>
  /** A file is not damaged any more, so Problems has to look again. */
  repaired: () => void
  tell: (note: Note) => void
  /** The way to a mod that is missing. */
  supply: (page: number, name: string) => ReactNode
  close: () => void
  /** Opens this window again afterwards, at another place if there is one. */
  deploy: { off?: string; go: (at?: string) => void }
  /** What Atrium says meanwhile. */
  children?: ReactNode
}
/** Nobody reads these as words. */
const SHORT = /\b(hud|ui|npc|fov|fps|xp|hp|mcm|hdr|lod|dof|osd|ai|id)(s?)\b/gi
const inCapitals = (text: string) =>
  text.replace(SHORT, (_, short: string, s: string) => short.toUpperCase() + s)
const UNITS: Record<string, string> = {
  ms: 'ms',
  sec: 'seconds',
  secs: 'seconds',
  mb: 'MB',
  px: 'pixels',
  deg: 'degrees',
}
/** Files have names such as `bShowNumbers` or `max_size`, with a letter for the kind before them. */
export const nameOf = ({ title, id }: Pick<ModSetting, 'title' | 'id'>) => {
  // In a save, the ID is its place in the menu.
  const name = (plain(title).replace(/\s*:$/, '') || (id.includes('\t') ? 'Without a name' : id))
    // As in `fBlockLevel0Distance:TerrainManager`, with the section in the file of the game.
    .replace(/^([bfiu][A-Z]\w+):[A-Z]\w*$/, '$1')
  const isFromFile =
    /^[a-z]+([A-Z_]|\d+[A-Z_])\w*$|^[A-Z][a-z\d]+[A-Z_]\w*$|^[a-z]{2,}$|^[A-Z][a-z]{2,}\d+$/.test(
      name,
    )
  // As in `SUMMON_ANY`, and as in `LODObjectGamma` or `NPCsMakeMeals`.
  const isLoud = /^[A-Z]+(_[A-Z\d]+)+$/.test(name)
  const startsShort = /^[A-Z]{2,}(s[A-Z]|[a-z]{2})\w*$/.test(name)
  if (!isFromFile && !isLoud && !startsShort) return name
  const words = inCapitals(
    (isLoud ? name.toLowerCase() : name)
      .replace(/^([bfimrsu]|str|db)(?=\d?[A-Z])/, '')
      .replace(/_+/g, ' ')
      .replace(/([a-z]|\d(?=[A-Z][a-z]))(?=[A-Z])/g, '$1 ')
      .replace(/([A-Z])(?=[A-Z](?!s(?![a-z]))[a-z])(?!Sync)/g, '$1 ')
      .replace(/ [A-Z](?=[a-z])/g, (start) => start.toLowerCase())
      .replace(/([a-z]{3})(?=\d)/g, '$1 ')
      .replace(/\bmult(?=s?\b)/gi, 'multiplier')
      .replace(/\banim(?=s?\b)/gi, 'animation')
      .trim()
      // As in `HoldMs`, but not in `PixelsPerSec`.
      .replace(
        /(?<! per) (ms|secs?|mb|px|deg)$/i,
        (_, unit: string) => ` (${UNITS[unit.toLowerCase()]})`,
      ),
  )
  return words.charAt(0).toUpperCase() + words.slice(1)
}

/** The headline above a setting. Those of files are names too, as in `[SkillCaps\Alchemy]`. */
export const groupOf = ({ group, place }: Pick<ModSetting, 'group' | 'place'>) => {
  if (place !== 'plugin') return plain(group)
  // As `["Skyrim.esm"]` in TOML, which is the name of a plugin.
  const bare = group.replace(/^(["'])(.*)\1$/, '$2')
  const parts = / /.test(bare) ? [bare] : bare.split(/[\\/.:](?=[a-z])(?!es[mpl]\b)/i)
  // As `[HIDE]` or `[MODULE DATA]`, but not `[HUD]` or `[SKSE]`.
  const quiet = (part: string) =>
    /^(?!SKSE)[A-Z]{4,}( [A-Z]+)*$/.test(part) ? part[0] + part.slice(1).toLowerCase() : part
  return parts.map((title) => inCapitals(nameOf({ title: quiet(title), id: '' }))).join(' · ')
}

/** Those of a long page, each with what it is called there, as in `Overlays · Body`. */
const headlinesOf = (settings: ModSetting[]) => {
  const all = new Map<string, string>()
  for (const title of settings.length > TALL ? settings.map(groupOf) : []) {
    const first = title.split(' · ')[0]!
    if (!all.has(first)) all.set(first, title)
  }
  return all.size > 2 && all.size <= MOST_HEADLINES ? [...all] : []
}

/** Saving goes on after its window was closed. By the ID of the profile. */
const RUNNING = new Map<string, Promise<void>>()

const settingOf = ({ mods }: Found, key: string) => {
  const menu = mods.find((menu) => key.startsWith(keyOf(menu)))
  const all = menu?.pages.flatMap(({ settings }) => settings)
  return all?.find((setting) => idOf(menu!, setting) === key)
}
/** Whether something is set in every save. Nothing if there is no such thing. */
const isOn = (all: Found, key: string) => {
  if (key === TAKE) return all.saves?.take
  if (key === EVERYTHING) return all.saves?.on
  if (key.startsWith(TAKE))
    return all.saves?.gone?.some(({ name }) => key === goneOf(name)) || undefined
  const menu = all.mods.find((menu) => key === keyOf(menu))
  return menu ? !menu.leftOut : settingOf(all, key)?.kept
}
/** The drafts without those that the files have by now, or that only the game can change now. Else
 * one could come back much later, when the game has another value. */
const cleaned = (drafts: Drafts, files: Found): Drafts =>
  Object.fromEntries(
    Object.entries(drafts).filter(([key, draft]) => {
      if ('on' in draft) return isOn(files, key) !== draft.on
      const setting = settingOf(files, key)
      return !setting || (setting.value !== draft.value && setting.place !== 'game')
    }),
  )
/** The same list, with what the drafts say about every save. What is as before stays the same object. */
const withDrafts = (all: Found, drafts: Drafts): Found => {
  const on = (key: string) => {
    const draft = drafts[key]
    return draft && 'on' in draft ? draft.on : undefined
  }
  const mods = all.mods.map((menu) => {
    const keptOf = (setting: ModSetting) => {
      const draft = setting.kept === undefined ? undefined : drafts[idOf(menu, setting)]
      // A new value goes into every save.
      return draft ? !('on' in draft) || draft.on : setting.kept
    }
    const isSame = (page: ModMenu['pages'][number]) =>
      page.settings.every((setting) => keptOf(setting) === setting.kept)
    const isIn = on(keyOf(menu)) ?? !menu.leftOut
    if (isIn === !menu.leftOut && menu.pages.every(isSame)) return menu
    const pages = menu.pages.map((page) =>
      isSame(page)
        ? page
        : { ...page, settings: page.settings.map((one) => ({ ...one, kept: keptOf(one) })) },
    )
    return { ...menu, pages, leftOut: isIn ? undefined : (true as const) }
  })
  const { saves } = all
  const now = saves && { on: on(EVERYTHING) ?? saves.on, take: on(TAKE) ?? saves.take }
  const isSame = saves?.on === now?.on && saves?.take === now?.take
  if (isSame && mods.every((menu, i) => menu === all.mods[i])) return all
  return { ...all, mods, saves: saves && { ...saves, ...now } }
}

/** The settings of all mods. What changes here waits for Save, and Skyrim has it from its next launch. */
export function ModSettings({
  at: place = '',
  profile,
  others,
  installed,
  desk,
  off,
  save,
  refresh,
  repaired,
  tell,
  supply,
  close,
  deploy,
  children,
}: Props) {
  const there = installed?.deployed?.id === profile.id
  /** As the files have it. */
  const [files, setFiles] = useState<Found>()
  const [error, setError] = useState('')
  const [turn, setTurn] = useState(0)
  const isPlace = place.startsWith(SAVES)
  const [chosen, setChosen] = useState(isPlace ? place.slice(1) || SAVES : undefined)
  const [at, setAt] = useState(0)
  const [query, setQuery] = useState(isPlace ? '' : place)
  /** The double keys that the person wants, and those from before the page, so that no line moves away below the mouse. */
  const [fine, setFine] = useKept<string[]>('fine-keys', [])
  const [calm, setCalm] = useState(fine)
  /** The key that was pressed in the picture. Only what it does is shown then. */
  const [picked, setPicked] = useState<number>()
  /** The search in the open mod. */
  const [inside, setInside] = useState('')
  /** Only the mods of this category are in the list. */
  const [category, setCategory] = useState('')
  /** They are still there after the window was closed. */
  const [drafts, setDrafts] = useState(() => draftsOf(profile.id))
  const latest = useRef(drafts)
  /** What the drafts were before each change, for Ctrl+Z. */
  const past = useRef<Drafts[]>([])
  /** There was room to keep them. */
  const fits = useRef(true)
  /** Everything that changed since the window opened. It stays where it is, so that no line jumps. */
  const [touched, setTouched] = useState(new Set(Object.keys(drafts)))
  const [log, setLog] = useState(changesUntilNow)
  /** Why something could not be saved. Without a key, it is not about one setting. */
  const [refused, setRefused] = useState(new Map<string, string>())
  /** What goes on now. */
  const [state, setState] = useState('')
  /** How much of what is saved now is done, in percent. */
  const [percent, setPercent] = useState<number>()
  const [saved, setSaved] = useState(false)
  /** The profile whose settings stand beside the own ones. Of two, it can only be the other one. */
  const [source, setSource] = useState(others.length === 1 ? others[0].id : undefined)
  const [theirs, setTheirs] = useState<Map<string, Value>>()
  /** How often something was saved. */
  const rounds = useRef(0)
  const here = useRef(true)
  useEffect(() => {
    here.current = true
    return () => void (here.current = false)
  }, [])
  // Skyrim changes settings too, so they are read again when somebody comes back from it.
  useEffect(() => {
    const again = () => setTurn((n) => n + 1)
    addEventListener('focus', again)
    return () => removeEventListener('focus', again)
  }, [])
  // The window can open again before the last one has saved all.
  useEffect(() => {
    const going = RUNNING.get(profile.id)
    if (!going) return
    let wanted = true
    setState('Saving')
    void going.then(() => {
      if (!wanted) return
      rounds.current++
      setLog(changesUntilNow())
      put((drafts) => drafts)
      setState('')
      setTurn((n) => n + 1)
    })
    return () => {
      wanted = false
    }
  }, [profile.id])
  useEffect(() => {
    if (!there) return
    let wanted = true
    const before = rounds.current
    save()
      .then((target) => desk.ask('modSettings', { target }))
      .then(
        (all) => {
          // Saving reads them itself, and a list from before or during that is older.
          if (!wanted || rounds.current !== before) return
          if (!RUNNING.has(profile.id)) {
            put((drafts) => cleaned(drafts, all))
            look(profile.id, all, false)
            setLog(changesUntilNow())
          }
          setFiles(all)
          setError('')
        },
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [desk, off, turn, there])

  const compares = there && chosen === THEIRS
  useEffect(() => {
    if (!compares || !source) return
    let wanted = true
    setTheirs(undefined)
    desk.ask('otherSettings', { profileId: source }).then(
      (all) => {
        if (!wanted) return
        setTheirs(new Map(all.map(({ name, id, value }) => [keyOf({ name }, id), value])))
        setError('')
      },
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [desk, compares, source])

  const all = useMemo(() => files && withDrafts(files, drafts), [files, drafts])
  const byId = useMemo(() => {
    const lines = (all?.mods ?? []).flatMap((menu) =>
      menu.pages.flatMap(({ settings }) => settings.map((setting): Line => ({ menu, setting }))),
    )
    return new Map(lines.map((line) => [idOf(line.menu, line.setting), line]))
  }, [all])
  /** The drafts that change something. */
  const waiting = useMemo(
    () =>
      Object.entries(drafts).flatMap(([key, draft]) => {
        const line = byId.get(key)
        const was = 'on' in draft ? files && isOn(files, key) : line?.setting.value
        const isSame = was === ('on' in draft ? draft.on : draft.value)
        // The mod can be gone, or only the game can change the value now.
        const isOff = 'value' in draft && !!line && isFixed(line.setting)
        if (was === undefined || isSame || isOff) return []
        return [{ key, draft, line }]
      }),
    [files, byId, drafts],
  )

  function put(change: (drafts: Drafts) => Drafts) {
    const kept = read<Record<string, Drafts>>(DRAFTS, {})
    // Two windows can work on them, if one was closed while it saved.
    latest.current = change(fits.current ? draftsOf(profile.id) : latest.current)
    fits.current = keep(DRAFTS, { ...kept, [profile.id]: latest.current })
    setDrafts(latest.current)
  }
  const set = (some: [key: string, draft: Draft, isSaved: boolean][]) => {
    past.current.push(latest.current)
    put((drafts) => {
      const next = { ...drafts }
      for (const [key, draft, isSaved] of some) {
        delete next[key]
        // What goes into the files right now can be another value.
        if (!isSaved || state) next[key] = draft
      }
      return next
    })
    const keys = some.map(([key]) => key)
    setTouched((all) => new Set([...all, ...keys]))
    setRefused((all) => new Map([...all].filter(([key]) => key && !keys.includes(key))))
    setSaved(false)
    setError('')
  }
  const change = (some: (Use & { reset?: boolean })[]) =>
    set(
      some.map(({ menu, setting, value, reset }) => [
        idOf(menu, setting),
        { value, reset },
        value === setting.value,
      ]),
    )
  const undo = () => {
    past.current.push(latest.current)
    put(() => ({}))
    setRefused(new Map())
  }
  const shortcut = useRef((_: KeyboardEvent) => {})
  // Ctrl+S saves, and Ctrl+Z takes back one change after the other.
  shortcut.current = (e) => {
    const at = document.activeElement as HTMLElement
    const isOver = at.closest('dialog:not(.at-bench)')
    if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || isOver) return
    const key = e.key.toLowerCase()
    // A text that somebody types has its own.
    if (key === 'z' && at.matches('input:not([type=range], [type=color])')) return
    if (!['s', 'z'].includes(key)) return
    e.preventDefault()
    if (key === 's') {
      // What is typed counts when the field is left.
      flushSync(() => at.blur())
      document.querySelector<HTMLButtonElement>('.at-bench footer .primary')?.click()
      at.focus({ preventScroll: true })
    } else {
      const last = state ? undefined : past.current.pop()
      if (!last || !files) return
      put(() => cleaned(last, files))
      setRefused(new Map())
    }
  }
  useEffect(() => {
    const press = (e: KeyboardEvent) => shortcut.current(e)
    document.addEventListener('keydown', press)
    return () => document.removeEventListener('keydown', press)
  }, [])
  const flip = (key: string, on: boolean) => {
    const own: Parameters<typeof set>[0] = [[key, { on }, on === isOn(files!, key)]]
    const take = drafts[TAKE]
    // Taking a save turns everything on again.
    if (key === EVERYTHING && !on && take && 'on' in take && take.on)
      own.push([TAKE, { on: false }, !files!.saves!.take])
    set(own)
  }

  function saveAll() {
    past.current = []
    const work = saveNow().finally(() => RUNNING.delete(profile.id))
    RUNNING.set(profile.id, work)
  }
  /** One switch, or some values. Says for each why it was refused. */
  async function setAll(target: Target, part: typeof waiting): Promise<(string | null)[]> {
    const [{ key, draft, line }] = part
    if ('on' in draft) {
      const { on } = draft
      const menu = line?.menu ?? files!.mods.find((menu) => key === keyOf(menu))
      const [name, id] = [menu?.name ?? '', line?.setting.id ?? '']
      const gone = files!.saves?.gone?.find((menu) => key === goneOf(menu.name))
      const change: InSaves = gone
        ? { kind: 'forget', name: gone.name }
        : key === TAKE
          ? { kind: 'take', on }
          : { kind: 'keep', name, id, on }
      await desk.ask('setInSaves', { target, change })
      return [null]
    }
    const changes = part.flatMap(({ draft, line }) => {
      if ('on' in draft) return []
      const { menu, setting } = line!
      // Nobody but Atrium knows the default in the file of a plugin.
      const own = draft.reset && setting.place !== 'plugin'
      const value = own ? null : String(draft.value)
      return [{ name: menu.name, id: setting.id, value, missing: setting.missing }]
    })
    return desk.ask('setModSettings', { target, changes })
  }
  async function saveNow() {
    setState(waiting.length > 1 ? `Saving ${count(waiting.length, 'change')}` : 'Saving')
    setError('')
    const done = new Map<string, Draft>()
    const reasons = new Map<string, string>()
    // A value cannot go into a mod that is off, so it comes after On and before Off.
    const turnOf = ({ draft }: (typeof waiting)[number]) => ('on' in draft ? (draft.on ? 0 : 2) : 1)
    try {
      const target = await save()
      // Many values at once are much faster, but nobody would see how far it is.
      const parts: (typeof waiting)[] = []
      for (const one of [...waiting].sort((a, b) => turnOf(a) - turnOf(b))) {
        const last = parts.at(-1)
        const fits = last && turnOf(last[0]) === 1 && turnOf(one) === 1 && last.length < AT_ONCE
        if (fits) last.push(one)
        else parts.push([one])
      }
      for (const part of parts) {
        const sum = done.size + reasons.size
        if (sum) setPercent((sum / waiting.length) * 100)
        const refused = await setAll(target, part).catch((err: unknown) =>
          part.map(() => failure(err).message),
        )
        const log = read<Before[]>(LOG, [])
        part.forEach(({ key, draft, line }, i) => {
          const why = refused[i]
          if (why !== null) {
            const text = line && why.replace(line.setting.id, nameOf(line.setting))
            reasons.set(line ? key : '', text ?? why)
            return
          }
          done.set(key, draft)
          if ('value' in draft)
            log.push({ at: Date.now(), profile: profile.id, id: key, value: line!.setting.value })
        })
        keep(LOG, log.slice(-LATEST))
      }
      // What is in the files now, also other new settings of the same mod.
      const now = await desk.ask('modSettings', { target }).catch(() => undefined)
      if (now) {
        setFiles(now)
        look(profile.id, now, true)
      } else setTurn((n) => n + 1)
      // Somebody can have changed one of them again meanwhile.
      put((drafts) => {
        const isDone = ([key, draft]: [string, Draft]) =>
          JSON.stringify(done.get(key)) === JSON.stringify(draft)
        const rest = Object.entries(drafts).filter((one) => !isDone(one))
        return now ? cleaned(Object.fromEntries(rest), now) : Object.fromEntries(rest)
      })
    } catch (err) {
      reasons.set('', failure(err).message)
    }
    rounds.current++
    setLog(changesUntilNow())
    setRefused(reasons)
    setSaved(!reasons.size)
    setState('')
    setPercent(undefined)
    const [text] = reasons.values()
    if (text && !here.current)
      tell({ kind: 'cross', title: 'Not everything is saved in Mod settings', text })
  }

  /** Puts the part for the game into the profile, or a newer one. */
  async function add(from = '') {
    setState('Adding it')
    try {
      await desk.ask('setInSaves', { target: await save(), change: { kind: 'add' } })
      await refresh()
      deploy.go(SAVES + from)
      setTurn((n) => n + 1)
    } catch (err) {
      setError(failure(err).message)
    }
    setState('')
  }

  /** Puts the file of a mod in the place of a damaged one. */
  async function repair({ name }: ModMenu) {
    setState('Putting the file back')
    setError('')
    try {
      const changes = [{ name, id: '', value: null, missing: false }]
      const [why] = await desk.ask('setModSettings', { target: await save(), changes })
      if (why) setError(why)
      else repaired()
      setTurn((n) => n + 1)
    } catch (err) {
      setError(failure(err).message)
    }
    setState('')
  }

  async function makeMod() {
    setState('Making the mod')
    setError('')
    try {
      const made = await desk.ask('saveModSettings', { target: await save() })
      await refresh()
      const tools = list(made.lists.map((kind) => TOOLS[kind]))
      const what = [
        made.files && `${count(made.files, 'file')} with changed settings`,
        tools && `your choices in ${tools}`,
      ]
      const text = [
        `It is in your list of mods now, with ${what.filter(Boolean).join(' and ')}.`,
        'Add it to a collection to share it. After new changes, make it again.',
      ]
      if (made.private.length)
        text.push(
          `Not in it: ${list(made.private)}, because of a key, a password or a folder with your name.`,
        )
      const files = made.private.length > 3 ? made.private : undefined
      const note = { title: `Made the mod “${made.name}”`, text: text.join(' '), files }
      tell({ kind: made.private.length ? 'warning' : 'check', ...note })
    } catch (err) {
      setError(failure(err).message)
    }
    setState('')
  }

  const valueOf = useCallback(
    (menu: ModMenu, setting: ModSetting) => {
      const draft = drafts[idOf(menu, setting)]
      return draft && 'value' in draft ? draft.value : setting.value
    },
    [drafts],
  )
  /** The switches that others need, by the name of the mod and their ID. */
  const switches = useMemo(() => {
    const mods = (all?.mods ?? []).map((menu) => {
      const settings = menu.pages.flatMap(({ settings }) => settings)
      const own = settings.filter(({ kind }) => kind === 'toggle')
      return [menu.name, new Map(own.map((one) => [one.id, one]))] as const
    })
    return new Map(mods)
  }, [all])
  /** Why a setting does nothing now. */
  const idle = useCallback(
    (menu: ModMenu, { needs }: ModSetting, of = valueOf) =>
      wanting(needs, (id) => {
        const one = switches.get(menu.name)?.get(id)
        return one && { title: nameOf(one), value: of(menu, one) }
      }),
    [switches, valueOf],
  )
  /** A key as one value with those that other settings of its mod hold, such as Shift. */
  const wholeOf = useCallback(
    (menu: ModMenu, setting: ModSetting, of: typeof valueOf) => {
      const value = of(menu, setting)
      if (!setting.with || !(Number(value) > 0)) return value
      const held = setting.with.flatMap(([id, keys]) => {
        const other = byId.get(keyOf(menu, id))
        const now = other && Number(of(menu, other.setting))
        return keys.flatMap(([on, key]) => (on === now ? [key] : []))
      })
      return held.length ? [...held, value].join('+') : value
    },
    [byId],
  )
  const withHeld = useCallback(
    (menu: ModMenu, setting: ModSetting): ModSetting =>
      setting.with
        ? {
            ...setting,
            value: wholeOf(menu, setting, (_, { value }) => value),
            default: wholeOf(menu, setting, (_, one) => one.default),
          }
        : setting,
    [wholeOf],
  )
  /** The other way round: which settings a key with others changes. */
  const partsOf = ({ menu, setting, value, reset }: Use & { reset?: boolean }) => {
    const { key, held } = chordOf(value)
    if (!setting.with || !(key > 0)) return [{ menu, setting, value, reset }]
    const others = setting.with.flatMap(([id, keys]) => {
      const other = byId.get(keyOf(menu, id))
      if (!other) return []
      const [on] =
        keys.find(([, one]) => held.includes(one)) ??
        keys.find(([, one]) => held.some((code) => kindOf(code) === kindOf(one))) ??
        []
      return [{ ...other, value: other.setting.kind === 'toggle' ? !!on : (on ?? 0) }]
    })
    return [{ menu, setting: byId.get(idOf(menu, setting))!.setting, value: key }, ...others]
  }
  /** What each key does, by its number, and those that nothing uses, also nothing that is off. */
  const [keys, free] = useMemo(() => {
    const keys = new Map<number, Use[]>()
    const taken = new Set(all?.game.map(({ key }) => chordOf(key).key))
    // Without the keys of Skyrim, nobody knows.
    const known = all?.game.some(({ by }) => !by)
    for (const menu of all?.mods ?? [])
      for (const { settings } of menu.pages)
        for (const setting of settings) {
          const value = setting.kind === 'key' ? wholeOf(menu, setting, valueOf) : null
          const { key } = chordOf(value)
          if (!(key > 0)) continue
          taken.add(key)
          if (idle(menu, setting)) continue
          const use = { menu, setting: withHeld(menu, setting), value }
          keys.set(key, [...(keys.get(key) ?? []), use])
        }
    return [keys, known ? GOOD.filter((key) => !taken.has(key)).slice(0, 3) : []]
  }, [all, valueOf, idle, wholeOf, withHeld])
  /**
   * The keys of all mods by their names, first those that do more than one thing. They stay in this
   * order until the list comes again, so that none jumps away while somebody changes it.
   */
  const allKeys = useMemo(() => {
    const byKey = new Map<string, (Line & { own: ModSetting })[]>()
    for (const menu of all?.mods ?? [])
      for (const setting of menu.pages.flatMap(({ settings }) => settings))
        if (setting.kind === 'key' && setting.value !== null) {
          const own = withHeld(menu, setting)
          const inside = isInside({ menu, setting }) ? INSIDE : ''
          const code = chordOf(own.value).key > 0 ? pressOf(own.value) + inside : ''
          byKey.set(code, [...(byKey.get(code) ?? []), { menu, setting, own }])
        }
    // By the key to press, and first without others.
    const nameOfKey = ([, [{ own }]]: [string, { own: ModSetting }[]]) => {
      const { key, held } = chordOf(own.value)
      return [keyName(key), ...held.map(keyName)].join('\n')
    }
    const sorted = [...byKey].sort((a, b) => order.compare(nameOfKey(a), nameOfKey(b)))
    const lines = (some: typeof sorted) => some.flatMap(([, lines]) => lines)
    const used = sorted.filter(([code]) => code)
    const isNew = ({ menu, setting, value }: Use, other: string) =>
      !calm.includes(pairOf(value, idOf(menu, setting), other))
    const twice = used.filter(([code, lines]) => {
      if (code.endsWith(INSIDE)) return false
      const uses = lines
        .filter(({ menu, setting }) => !idle(menu, setting, (_, { value }) => value))
        .map(({ menu, own }) => ({ menu, setting: own, value: own.value }))
      return (
        all?.game.some(
          (other) => pressOf(other.key) === code && uses.some((one) => isNew(one, idBeside(other))),
        ) ||
        uses.some((one, i) =>
          uses
            .slice(i + 1)
            .some((other) => !isMeant(one, other) && isNew(one, idOf(other.menu, other.setting))),
        )
      )
    })
    return {
      lines: lines(sorted),
      twice: twice.map(([code, lines]) => ({ code, lines })),
      rest: [
        { title: 'Other keys', lines: lines(used.filter((one) => !twice.includes(one))) },
        { title: 'Without a key', lines: byKey.get('') ?? [] },
      ],
    }
  }, [all, idle, withHeld, calm])
  const harmed = useMemo(() => {
    const is = (menu: ModMenu, one: ModSetting) =>
      !isFixed(one) && harmOf(one, valueOf(menu, one)) && !idle(menu, one)
    const mods = (all?.mods ?? []).filter((menu) =>
      menu.pages.some(({ settings }) => settings.some((one) => is(menu, one))),
    )
    return new Set(mods.map(({ name }) => name))
  }, [all, valueOf, idle])
  const wanted = query.trim().toLowerCase()
  const has = useCallback(
    (menu: ModMenu, page: string, setting: ModSetting, wanted: string) => {
      const { title, help, group, id } = setting
      const key = setting.kind === 'key' ? inWords(setting, wholeOf(menu, setting, valueOf)) : ''
      const names = [nameOf(setting), groupOf(setting), title, group]
      const all = [...names, help, page, id, key].join('\n').toLowerCase()
      return isSetting(setting) && wanted.split(/\s+/).every((word) => all.includes(word))
    },
    [valueOf, wholeOf],
  )
  /** The mods with what the search finds in each, and all of them without one. */
  const found = useMemo(() => {
    const words = wanted.split(/\s+/)
    const look = (menu: ModMenu, title: string) => {
      // As in `skyui font`: what the name of the mod does not have, its settings need.
      const rest = words.filter((word) => !title.includes(word))
      const own = !rest.length
      const pages = own
        ? menu.pages
        : menu.pages.map((page) => ({
            ...page,
            settings: page.settings.filter((one) => has(menu, page.title, one, rest.join(' '))),
          }))
      const all = pages.flatMap(({ settings }) => settings)
      const any = all.length > 0 || (own && !!menu.damaged)
      // First the mod with that name, then settings with it, then where only an explanation has it.
      const isNamed = (one: ModSetting) => {
        const name = `${nameOf(one)}\n${one.title}`.toLowerCase()
        return rest.every((word) => name.includes(word))
      }
      const rank = own ? 0 : all.some(isNamed) ? 1 : 3
      return { menu, pages, any, rank, total: all.filter(isSetting).length }
    }
    const mods = (all?.mods ?? []).map((menu) => {
      const title = [plain(menu.title), menu.from, fileOf(menu)].join('\n').toLowerCase()
      const own = look(menu, title)
      // The category of the mod only helps where no name has what somebody searches.
      const category = menu.category?.toLowerCase() ?? ''
      if ((own.any && own.rank < 3) || !words.some((word) => category.includes(word))) return own
      const more = look(menu, `${title}\n${category}`)
      return more.any ? { ...more, rank: 2 } : own
    })
    return mods
      .filter(({ any }) => any)
      .sort((a, b) => a.rank - b.rank || order.compare(plain(a.menu.title), plain(b.menu.title)))
  }, [all, wanted, has])

  /** How many mods each category of Library has here. */
  const sizes = useMemo(() => {
    const sizes = new Map<string, number>()
    for (const menu of all?.mods ?? [])
      sizes.set(categoryOf(menu), (sizes.get(categoryOf(menu)) ?? 0) + 1)
    const last = (name: string) => +(name === OTHER)
    return new Map([...sizes].sort(([a], [b]) => last(a) - last(b) || order.compare(a, b)))
  }, [all])
  // After a deployment, there can be no such mod any more.
  const only = sizes.has(category) ? category : ''
  const listed = only ? found.filter(({ menu }) => categoryOf(menu) === only) : found

  /** The lines at the left. The open one stays in sight with its pages, also when the search ends. */
  const rail = useRef<HTMLDivElement>(null)
  const pane = useRef<HTMLElement>(null)
  useLayoutEffect(() => {
    const show = () => {
      const line = rail.current?.querySelector('[aria-current=true]')
      // Of very many pages, the line itself counts.
      for (const one of [line?.closest('.cats > div'), line])
        one?.scrollIntoView?.({ block: 'nearest' })
    }
    show()
    // In a wider window, fewer names need two lines, so all of them move.
    window.addEventListener('resize', show)
    return () => window.removeEventListener('resize', show)
    // Who comes from the details of a mod has chosen it before the list is there.
  }, [wanted, chosen, only, !all])

  /** Not as the mod brought it. If nobody knows that, not as it was saved. */
  const differs = useCallback(
    (menu: ModMenu, setting: ModSetting) =>
      valueOf(menu, setting) !== (setting.default ?? setting.value),
    [valueOf],
  )
  /** How many of each mod differ. */
  const changedOf = useMemo(() => {
    const numberOf = (menu: ModMenu) =>
      menu.pages.reduce(
        (sum, { settings }) => sum + settings.filter((one) => differs(menu, one)).length,
        0,
      )
    return new Map((all?.mods ?? []).map((menu) => [menu, numberOf(menu)]))
  }, [all, differs])
  /** One that was undone here stays, so that no line jumps. */
  const changed = useMemo(() => {
    const mods = found.flatMap(({ menu, pages }) => {
      const settings = pages
        .flatMap(({ settings }) => settings)
        .filter((setting) => differs(menu, setting) || touched.has(idOf(menu, setting)))
      return settings.length ? [{ menu, settings }] : []
    })
    const total = found.reduce((sum, { menu }) => sum + changedOf.get(menu)!, 0)
    return { total, mods }
  }, [found, touched, differs, changedOf])
  /** The newest first, as long as there is something to undo. */
  const earlier = useMemo(() => {
    return log
      .filter((before) => before.profile === profile.id)
      .reverse()
      .flatMap((before) => {
        const line = byId.get(before.id)
        if (!line || line.setting.place === 'game') return []
        const value = asNow(line.setting, before.value)
        // Nobody knew what it was before.
        if (value === null) return []
        const differs = valueOf(line.menu, line.setting) !== value
        const isShown = differs || touched.has(before.id)
        return isShown ? [{ ...line, before: { ...before, value }, differs }] : []
      })
  }, [byId, log, profile.id, touched, valueOf])

  /** What is set differently in the other profile. */
  const different = useMemo(() => {
    if (!theirs) return []
    return (all?.mods ?? []).flatMap((menu) => {
      const lines = menu.pages
        .flatMap(({ settings }) => settings)
        .flatMap((setting) => {
          const value = theirs.get(idOf(menu, setting))
          if (value === undefined || setting.place === 'game' || setting.value === null) return []
          const same = value === valueOf(menu, setting)
          return same && !touched.has(idOf(menu, setting)) ? [] : [{ setting, value, same }]
        })
      return lines.length ? [{ menu, lines }] : []
    })
  }, [all, theirs, touched, valueOf])

  /** What an update of its mod changed, and the file of the user does not have. Whoever went back to
   * the old value here wants that one. */
  const fresh = useMemo(() => {
    const own = log.filter((before) => before.profile === profile.id)
    const isBack = (id: string, value: Value) =>
      own.some((before) => before.id === id && before.value === value)
    return (all?.mods ?? []).flatMap((menu) => {
      const lines = menu.pages
        .flatMap(({ settings }) => settings)
        .filter(({ stale, place }) => stale && place !== 'game')
        .filter((setting) => !isBack(idOf(menu, setting), setting.value))
        .map((setting) => {
          const value = setting.default
          return { setting, value, same: value === valueOf(menu, setting) }
        })
      return lines.length ? [{ menu, lines }] : []
    })
  }, [all, log, profile.id, valueOf])

  if (!there || !all || !(all.mods.length || all.saves)) {
    const go = there ? () => setTurn((n) => n + 1) : () => deploy.go()
    return (
      <Bench
        title="Mod settings"
        close={close}
        note={children}
        state={
          !there
            ? `Deploy ${profile.name} to see its settings.`
            : all
              ? 'No mod in this profile has settings.'
              : error || 'Reading the settings'
        }
        works={there && !all && !error}
        buttons={
          (!there || (error && !all)) && (
            <button
              className="at-btn t-strong primary"
              disabled={!there && !!deploy.off}
              {...hint(there ? undefined : deploy.off)}
              onClick={go}
            >
              {there ? 'Try again' : 'Deploy'}
            </button>
          )
        }
      />
    )
  }

  // Where the search finds nothing, the pages for all mods are still there.
  const pinned = !wanted || !listed.length
  const goTo = (page: string) => {
    setCalm(fine)
    setPicked(undefined)
    setQuery('')
    setChosen(page)
  }
  const onKeys = chosen === KEYS && !wanted
  const onChanged = chosen === CHANGED && !wanted
  const onEarlier = chosen === EARLIER && !wanted && earlier.length > 0
  const onFresh = chosen === FRESH && !wanted && fresh.length > 0
  const onTheirs = compares && !wanted && others.length > 0
  const { saves } = all
  const onSaves = !!saves && !wanted && (chosen === SAVES || !all.mods.length)
  const open =
    onKeys || onChanged || onEarlier || onSaves || onFresh || onTheirs
      ? undefined
      : (listed.find(({ menu }) => chosen?.split('\n').includes(menu.name)) ?? listed[0])
  const pages = open?.pages.filter(({ settings }) => settings.length) ?? []
  const page = pages[at] ?? pages[0]
  /** Shift and the like that a key has in settings of their own. The key says and sets them too. */
  const parts = new Set(
    open?.menu.pages.flatMap(({ settings }) =>
      settings.flatMap((one) => (one.with ?? []).map(([id]) => small(id))),
    ),
  )
  const isAlone = ({ id }: ModSetting) => !parts.has(small(id))
  const shown = page?.settings.filter(isAlone) ?? []
  const headlines = pages.length === 1 ? headlinesOf(shown) : []
  const sought = inside.trim().toLowerCase()
  /** What the searches find, or nothing without one. */
  const hits =
    open && (sought || wanted)
      ? pages
          .map(({ title, settings }) => ({
            title,
            settings: settings.filter((one) => !sought || has(open.menu, title, one, sought)),
          }))
          .filter(({ settings }) => settings.length)
      : undefined
  /** The person said that these two can have the same key. */
  const isFine = (pair: string) => fine.includes(pair)
  const calmDown = (some: { pair: string }[]) =>
    setFine([...new Set([...fine, ...some.map(({ pair }) => pair)])])
  const warnAgain = (some: { pair: string }[]) =>
    setFine(fine.filter((own) => !some.some(({ pair }) => pair === own)))
  /** What else the key of a setting does now, and what it does if others are held or not held. */
  const alsoOf = ({ menu, setting }: Line) => {
    const value = setting.kind === 'key' ? wholeOf(menu, setting, valueOf) : null
    const { key } = chordOf(value)
    if (!(key > 0) || idle(menu, setting) || isInside({ menu, setting }))
      return { same: [], near: [], calm: [] }
    const uses = [
      ...all.game
        .filter((one) => chordOf(one.key).key === key)
        .map((one) => ({ ...one, id: idBeside(one), value: one.key, mod: makerOf(one) })),
      ...(keys.get(key) ?? [])
        .filter(
          (other) =>
            idOf(other.menu, other.setting) !== idOf(menu, setting) &&
            !isInside(other) &&
            !isMeant(other, { menu, setting: withHeld(menu, setting), value }),
        )
        .map((other) => ({
          id: idOf(other.menu, other.setting),
          value: other.value,
          mod: plain(other.menu.title),
          title: nameOf(other.setting),
        })),
    ]
    const isSame = (one: { value: Value }) => pressOf(one.value) === pressOf(value)
    const both = uses.filter(isSame).map(({ id, mod, title }) => ({
      id,
      pair: pairOf(value, id, idOf(menu, setting)),
      name: `${mod} (“${title}”)`,
    }))
    return {
      same: both.filter(({ pair }) => !isFine(pair)),
      calm: both.filter(({ pair }) => isFine(pair)),
      near: uses
        .filter((one) => !isSame(one))
        .map(({ value, mod, title }) => `${keyName(value)} is “${title}” in ${mod}`),
    }
  }
  const isTwice = (line: Line) => alsoOf(line).same.length > 0
  /** Only if others are held with it. */
  const pressing = (value: Value) => (chordOf(value).held.length ? keyName(value) + ': ' : '')
  /** What the picture of the keyboard says about each key. */
  const usesOf = () => {
    const uses = new Map<number, KeyUse>()
    for (const one of all.game) {
      const { key } = chordOf(one.key)
      const before = uses.get(key)
      const says = [...(before?.says ?? []), `${pressing(one.key)}${one.title}, in ${makerOf(one)}`]
      uses.set(key, { by: one.by ? 'mods' : (before?.by ?? 'game'), says })
    }
    for (const [key, own] of keys) {
      const says = own.map(
        ({ menu, setting, value }) =>
          `${pressing(value)}${nameOf(setting)}, in ${plain(menu.title)}`,
      )
      const by = own.some(isTwice) ? 'twice' : 'mods'
      uses.set(key, { by, says: [...(uses.get(key)?.says ?? []), ...says] })
    }
    return uses
  }
  const isPicked = ({ menu, setting }: Line) =>
    picked === undefined ||
    [setting.value, valueOf(menu, setting)].some((value) => chordOf(value).key === picked)
  const rowOf = (
    menu: ModMenu,
    plainly: ModSetting,
    more: {
      before?: Before
      use?: Value
      note?: ReactNode
      game?: CSSProperties
      /** The key that it stands below, and all that is there with it. */
      block?: { code: string; ids: string[] }
    } = {},
  ) => {
    const { before, block, ...rest } = more
    // An older value or one of another profile is only that of the key itself.
    const isWhole = !before && more.use === undefined
    const setting = isWhole ? withHeld(menu, plainly) : plainly
    const id = idOf(menu, setting)
    const value = isWhole ? wholeOf(menu, plainly, valueOf) : valueOf(menu, plainly)
    const { same, near, calm } = alsoOf({ menu, setting: plainly })
    const isBeside = (one: { id: string }) =>
      !!block && block.code === pressOf(value) && block.ids.includes(one.id)
    const [others, quiet] = [same, calm].map((all) => all.filter((one) => !isBeside(one)))
    const namesOf = (some: { name: string }[]) => {
      const names = some.map(({ name }) => name)
      return list(names.length > 3 ? [...names.slice(0, 2), `${names.length - 2} more`] : names)
    }
    const offers = same.length > 0 && free.length > 0 && !isFixed(setting) && (
      <>
        {'Free: '}
        {free.map((key) => (
          <Tool
            key={key}
            label={`Use ${keyName(key)} for ${nameOf(setting)}`}
            title="Use this key"
            onClick={() => change(partsOf({ menu, setting, value: key }))}
          >
            <kbd>{keyName(key)}</kbd>
          </Tool>
        ))}
      </>
    )
    const off = idle(menu, setting)
    return (
      <Row
        key={before ? id + before.at : id}
        {...{ id, setting, value }}
        {...rest}
        first={before ? before.value : setting.value}
        error={refused.get(id)}
        also={
          others.length > 0 && (
            <>
              Also used by {namesOf(others)}. {offers}
              <Tool
                className="fine"
                label={`The key of ${nameOf(setting)} is fine`}
                title="No more warnings about it"
                onClick={() => calmDown(others)}
              >
                This is fine
              </Tool>
            </>
          )
        }
        near={
          (near.length > 0 || quiet.length > 0 || (offers && !others.length)) && (
            <>
              {!others.length && offers}
              {near.length > 0 && `On the same key: ${list(near)}. `}
              {quiet.length > 0 && (
                <>
                  Also used by {namesOf(quiet)}, and you said that this is fine.
                  <Tool
                    label={`Warn again about the key of ${nameOf(setting)}`}
                    onClick={() => warnAgain(quiet)}
                  >
                    Warn again
                  </Tool>
                </>
              )}
            </>
          )
        }
        harm={isWhole && !off && harmOf(setting, value)}
        idle={off}
        set={(value, reset) =>
          change(
            isWhole ? partsOf({ menu, setting, value, reset }) : [{ menu, setting, value, reset }],
          )
        }
        keep={(on) => flip(id, on)}
      />
    )
  }
  /** Puts the changed settings of a mod back to its defaults, as one step for Ctrl+Z. */
  const resetAll = (menu: ModMenu, settings: ModSetting[]) => {
    const all = settings
      .filter((one) => !isFixed(one) && one.default !== null)
      .map((one) => withHeld(menu, one))
    const left = all.filter((one) => wholeOf(menu, one, valueOf) !== one.default)
    return (
      all.length > 1 && (
        <Tool
          label={'Reset this mod: ' + plain(menu.title)}
          title="Use the defaults of the mod"
          disabled={!left.length}
          onClick={() =>
            change(
              left.flatMap((setting): (Use & { reset?: boolean })[] =>
                partsOf({ menu, setting, value: setting.default, reset: true }),
              ),
            )
          }
        >
          Reset this mod
        </Tool>
      )
    )
  }
  const lineOfKey = ({ menu, setting }: Line, block?: { code: string; ids: string[] }) => {
    const help = [plain(menu.title), plain(setting.help)].filter(Boolean).join('\n')
    return rowOf(menu, { ...setting, help }, { block })
  }
  /** A key with all that it does. A setting that got another key here stays until the next look. */
  const doubleOf = ({ code, lines }: (typeof allKeys.twice)[number]) => {
    const shown = lines.filter(isPicked)
    if (!shown.length) return
    const game = all.game.filter(({ key }) => pressOf(key) === code)
    const now = lines.filter(
      ({ menu, setting }) =>
        pressOf(wholeOf(menu, setting, valueOf)) === code && !idle(menu, setting),
    )
    const ids = [...game.map(idBeside), ...now.map(({ menu, setting }) => idOf(menu, setting))]
    const uses = now.map(alsoOf)
    const [loud, quiet] = [uses.flatMap(({ same }) => same), uses.flatMap(({ calm }) => calm)]
    const name = keyName(lines[0].own.value)
    const quoted = `“${name}”`
    return (
      <Part
        key={code}
        title={
          ids.length > 1
            ? `${quoted} does ${ids.length} things`
            : ids.length
              ? `${quoted} does one thing now`
              : `${quoted} is free now`
        }
        about={
          (game.length > 0 || (quiet.length > 0 && !loud.length)) && (
            <>
              {game.map((one) => `${makerOf(one)} uses it for “${one.title}”. `)}
              {quiet.length > 0 && !loud.length && 'You said that this is fine.'}
            </>
          )
        }
        aside={
          loud.length > 0 ? (
            <Tool
              label={`This is fine for ${name}`}
              title="No more warnings about it"
              onClick={() => calmDown(loud)}
            >
              This is fine
            </Tool>
          ) : (
            quiet.length > 0 && (
              <Tool label={`Warn again about ${name}`} onClick={() => warnAgain(quiet)}>
                Warn again
              </Tool>
            )
          )
        }
      >
        <ul className="at-facts">{shown.map((line) => lineOfKey(line, { code, ids }))}</ul>
      </Part>
    )
  }
  const isOpen = (menu: ModMenu, setting: ModSetting) =>
    isSetting(setting) && !isFixed(setting) && valueOf(menu, setting) === null
  /** Whether anything is known about a setting of this mod, besides its name. */
  const ofOpen = open?.menu.pages.flatMap(({ settings }) => settings) ?? []
  /** Such as a menu with a button for a backup. */
  const isForGame = ofOpen.length > 0 && !ofOpen.some(isSetting)
  const explains =
    isForGame ||
    ofOpen.some(
      (one) =>
        one.default !== null || helpOf(one) || one.why || one.needs || isOpen(open!.menu, one),
    )
  /** What the line below a page says about one of its settings, or before anybody points at one. */
  const about = (key: string) => {
    const line = byId.get(key)
    if (!line) {
      const has = (is: (one: ModSetting) => unknown) =>
        pages.some(({ settings }) => settings.some(is))
      const text = isForGame
        ? 'Nothing to set here. This menu only has buttons and texts for the game.'
        : has((one) => isOpen(open!.menu, one))
          ? `“?” and “${UNKNOWN}”: ${OPEN}`
          : has(helpOf) && 'Point at a setting to see what it is for.'
      return <p className="t-small muted">{text}</p>
    }
    const { menu } = line
    const setting = withHeld(menu, line.setting)
    const { default: brought, why } = setting
    const isSame = setting.place === 'save' && brought === valueOf(menu, setting)
    const isKnown = isSetting(setting) && !isFixed(setting) && brought !== null && !isSame
    const off = !isFixed(setting) && idle(menu, setting)
    return (
      <>
        <b className="t-small">{nameOf(setting)}</b>
        {isKnown && (
          <span className="t-small muted">
            {setting.place === 'save' ? 'Before: ' : 'Default: '}
            <Shown {...{ setting }} value={brought} />
          </span>
        )}
        <p className="t-small">
          {[helpOf(setting), off, isOpen(menu, setting) && OPEN, isSetting(setting) && why]
            .filter(Boolean)
            .join('\n')}
        </p>
      </>
    )
  }
  const takeAll = (from: Offers) =>
    change(
      from.flatMap(({ menu, lines }) =>
        lines.map(({ setting, value }) => ({ menu, setting, value })),
      ),
    )
  const busy = off ?? (state || undefined)
  const sum = [...changedOf.values()].reduce((sum, number) => sum + number, 0)
  const unsaved = waiting.flatMap(({ key, line }) =>
    line && refused.has(key) ? [`“${nameOf(line.setting)}” of ${plain(line.menu.title)}`] : [],
  )
  const kept = all.mods
    .filter(({ leftOut }) => !leftOut)
    .flatMap(({ pages }) => pages.flatMap(({ settings }) => settings.filter(({ kept }) => kept)))
  const isIn = !!saves && saves.engine !== 'ready'
  const running = isIn && saves.on
  const troubled =
    running &&
    (saves.others.length > 0 ||
      saves.lacks.length > 0 ||
      saves.engine === 'old' ||
      all.mods.some(({ crashed, leftOut }) => crashed && leftOut) ||
      kept.some(({ failed }) => failed))
  /** The switch in the head: for everything, or for the open mod. */
  const every = onSaves
    ? isIn
      ? { key: EVERYTHING, on: saves.on }
      : undefined
    : running && open && (open.menu.leftOut || inASave(open.menu))
      ? { key: keyOf(open.menu), on: !open.menu.leftOut }
      : undefined
  /** Settings in files are the same for all saves. For those in a save, there is a switch. */
  const counts =
    open && open.menu.pages.some(({ settings }) => settings.some(isInAFile))
      ? 'Same in every save'
      : undefined
  /** What is set here goes into every save. */
  const counted = !!(running && open && !open.menu.leftOut && inASave(open.menu))
  /** Our part in the game is not there, so nothing in a save can be set. */
  const held =
    !!open &&
    !open.menu.damaged &&
    !isIn &&
    open.menu.pages.every((page) => page.settings.every(isFixed))
  const title = onKeys
    ? 'All keys'
    : onChanged
      ? 'Changed'
      : onEarlier
        ? 'Earlier changes'
        : onSaves
          ? 'In every save'
          : onFresh
            ? 'New from updates'
            : onTheirs
              ? 'From another profile'
              : open && plain(open.menu.title)
  return (
    <Bench
      title="Mod settings"
      close={() => {
        if (waiting.length && !state)
          tell({
            kind: 'warning',
            title: `${count(waiting.length, 'change')} not saved`,
            text: 'Open Mod settings again and press Save to use them.',
          })
        close()
      }}
      note={children}
      works={!!state && (percent ?? true)}
      state={
        error || refused.has('') || unsaved.length ? (
          <span className="warning" role="alert">
            {error ||
              refused.get('') ||
              `Not saved: ${unsaved.length > 3 ? count(unsaved.length, 'change') : list(unsaved)}. The reason is beside it.`}
          </span>
        ) : (
          busy ||
          (waiting.length
            ? `${count(waiting.length, 'change')}. Save to use ${waiting.length > 1 ? 'them' : 'it'} from the next launch.`
            : saved
              ? 'Saved for the next launch.'
              : sum
                ? `${count(sum, 'setting')} changed, all saved.`
                : 'Nothing changed yet.')
        )
      }
      buttons={
        <>
          {waiting.length > 0 && (
            <button
              className="at-btn t-strong"
              disabled={!!state}
              {...hint(
                waiting.length > 1 ? 'All of them. Ctrl+Z takes back only the last' : undefined,
              )}
              onClick={undo}
            >
              Undo changes
            </button>
          )}
          <button
            className="at-btn t-strong primary"
            disabled={!waiting.length || !!busy}
            {...hint(busy ?? (waiting.length || saved ? undefined : 'Change a setting first'))}
            onClick={saveAll}
          >
            Save
          </button>
        </>
      }
      rail={
        <>
          <Find
            text="Search all settings"
            value={query}
            set={(text) => {
              setQuery(text)
              setAt(0)
            }}
          />
          {all.mods.length > MANY && sizes.size > 1 && (
            <select
              className="t-small"
              aria-label="Which mods"
              value={only}
              onChange={(e) => {
                setCategory(e.currentTarget.value)
                setAt(0)
              }}
            >
              <option value="">All mods</option>
              {[...sizes].map(([name, size]) => (
                <option key={name} value={name}>
                  {name} ({size.toLocaleString('en-US')})
                </option>
              ))}
            </select>
          )}
          <div className="scroll" ref={rail} {...railKeys}>
            {allKeys.lines.length > 0 && pinned && (
              <RailLine
                name="All keys"
                icon="key"
                about="Every key that your mods use"
                here={onKeys}
                worst={allKeys.lines.some(isTwice) ? TWICE : undefined}
                end={allKeys.lines.length.toLocaleString('en-US')}
                go={() => goTo(KEYS)}
              />
            )}
            {saves && pinned && (
              <RailLine
                name="In every save"
                icon="save"
                about="Set them once for all your saves"
                here={onSaves}
                worst={troubled ? NOT_SET : undefined}
                end={running ? kept.length.toLocaleString('en-US') : 'Off'}
                go={() => goTo(SAVES)}
              />
            )}
            {fresh.length > 0 && pinned && (
              <RailLine
                name="New from updates"
                icon="downloads"
                about="New defaults from mod updates"
                here={onFresh}
                end={leftOf(fresh).toLocaleString('en-US')}
                go={() => goTo(FRESH)}
              />
            )}
            {pinned && (
              <RailLine
                name="Changed"
                icon="changed"
                about="Settings that are not at their default"
                here={onChanged}
                end={changed.total.toLocaleString('en-US')}
                go={() => goTo(CHANGED)}
              />
            )}
            {earlier.length > 0 && pinned && (
              <RailLine
                name="Earlier changes"
                icon="earlier"
                about="What you saved before, newest first"
                here={onEarlier}
                end={earlier.filter(({ differs }) => differs).length.toLocaleString('en-US')}
                go={() => goTo(EARLIER)}
              />
            )}
            {others.length > 0 && pinned && (
              <RailLine
                name="From another profile"
                icon="profiles"
                about="Copy settings from another profile"
                here={onTheirs}
                go={() => goTo(THEIRS)}
              />
            )}
            {listed.length > 0 && (
              <div className="cats">
                {listed.map(({ menu, total }) => (
                  <div key={menu.name}>
                    <RailLine
                      name={plain(menu.title)}
                      about={menu.from ? `From the mod “${menu.from}”` : fileOf(menu)}
                      here={menu === open?.menu}
                      own={changedOf.get(menu)! > 0}
                      worst={menu.damaged ? DAMAGED : harmed.has(menu.name) ? HARM : undefined}
                      end={menu.damaged || !total ? '' : total.toLocaleString('en-US')}
                      go={() => {
                        setChosen(menu.name)
                        setAt(0)
                        setInside('')
                      }}
                    />
                    {menu === open?.menu && !wanted && pages.length > 1 && (
                      <div
                        className="pages"
                        role="group"
                        aria-label={'Pages of ' + plain(menu.title)}
                      >
                        {pages.map(({ title }, i) => (
                          <Tool
                            key={i}
                            pressed={pages[i] === page && !hits}
                            onClick={() => {
                              setChosen(menu.name)
                              setAt(i)
                              setInside('')
                            }}
                          >
                            {plain(title) || 'Start'}
                          </Tool>
                        ))}
                      </div>
                    )}
                    {menu === open?.menu && !wanted && headlines.length > 0 && !menu.damaged && (
                      <Headlines
                        key={headlines.join()}
                        of={plain(menu.title)}
                        all={headlines}
                        pane={pane}
                        quiet={!!hits}
                        show={() => flushSync(() => setInside(''))}
                      />
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
          {all.problems.length > 0 && (
            <p className="t-small muted" tabIndex={0} {...hint(all.problems.join('\n'))}>
              {count(all.problems.length, 'file')} cannot be read
            </p>
          )}
        </>
      }
      head={
        <>
          <h2 className="t-strong">{inParts(title ?? 'Settings')}</h2>
          {(open || every || onKeys) && (
            <div className="every">
              {onKeys && (
                <Tool title="On paper, or as a PDF for your phone" onClick={() => print()}>
                  Print
                </Tool>
              )}
              {open && (inside || pages.flatMap((page) => page.settings).length > FEW) && (
                <Find text="Search this mod" value={inside} set={setInside} />
              )}
              {counts && <span className="t-small muted">{counts}</span>}
              {every && (
                <>
                  {!onSaves && <span className="t-small muted">In every save</span>}
                  <Switch
                    label={onSaves ? 'In every save' : title + ' in every save'}
                    on={every.on}
                    set={(on) => flip(every.key, on)}
                  />
                </>
              )}
            </div>
          )}
        </>
      }
    >
      <Told
        // A new one for each page, so that it starts at its top and explains nothing of the last one.
        key={open ? open.menu.name + '\n' + (hits ? '' : pages.indexOf(page!)) : chosen}
        of={explains && !hits && !open!.menu.damaged ? about : undefined}
      >
        <section className="at-pane at-mcm" aria-label={title} ref={pane}>
          {onChanged ? (
            <>
              <Part
                title="Share your settings"
                about="Makes one mod with all your changes, for a collection."
                aside={
                  <Tool
                    off={busy ?? (waiting.length ? 'Save your changes first' : undefined)}
                    onClick={() => void makeMod()}
                  >
                    Make a mod
                  </Tool>
                }
              />
              {changed.mods.map(({ menu, settings }) => (
                <Settings
                  key={menu.name}
                  settings={settings}
                  above={plain(menu.title)}
                  aside={resetAll(menu, settings)}
                >
                  {(setting) => {
                    const { value: was, default: brought } = withHeld(menu, setting)
                    const now = was === wholeOf(menu, setting, valueOf)
                    const note = (!now || brought !== null) && (
                      <>
                        {!now && (
                          <>
                            Was <Shown {...{ setting }} value={was} />
                            {brought !== null && '. '}
                          </>
                        )}
                        {brought !== null && (
                          <>
                            Default: <Shown {...{ setting }} value={brought} />
                          </>
                        )}
                      </>
                    )
                    return rowOf(menu, setting, { note })
                  }}
                </Settings>
              ))}
            </>
          ) : onEarlier ? (
            [true, false].map((outside) => {
              const lines = earlier.filter(({ before }) => !!before.outside === outside)
              const title = outside
                ? 'In the game, or by hand'
                : lines.length < earlier.length
                  ? 'In Atrium'
                  : ''
              return (
                lines.length > 0 && (
                  <Group key={title} title={title}>
                    {lines.map(({ menu, setting, before }) => {
                      const note = (
                        <>
                          {[plain(menu.title), groupOf(setting)].filter(Boolean).join(' · ') + '\n'}
                          Was <Shown {...{ setting }} value={before.value} />
                          {!outside && ` until ${moment(before.at)}`}
                        </>
                      )
                      return rowOf(menu, { ...setting, help: '' }, { before, note })
                    })}
                  </Group>
                )
              )
            })
          ) : onKeys ? (
            <>
              <KeySheet
                profile={profile.name}
                groups={[
                  ...[...new Set(['Skyrim', ...all.game.map(makerOf)])].map((maker): KeysOf => [
                    maker,
                    all.game
                      .filter((one) => makerOf(one) === maker)
                      .map(({ title, key }) => [title, key]),
                  ]),
                  ...all.mods
                    .map((menu): KeysOf => [
                      plain(menu.title),
                      menu.pages
                        .flatMap(({ settings }) => settings)
                        .filter((one) => one.kind === 'key' && !idle(menu, one))
                        .map((one) => [nameOf(one), wholeOf(menu, one, valueOf)]),
                    ])
                    .sort(([a], [b]) => order.compare(a, b)),
                ]}
              />
              <Keyboard
                uses={usesOf()}
                isKnown={all.game.some(({ by }) => !by)}
                chosen={picked}
                choose={setPicked}
              />
              {picked !== undefined && (
                <p className="t-small muted" role="status">
                  {all.game
                    .filter(({ key }) => chordOf(key).key === picked)
                    .filter(({ key }) => !allKeys.twice.some(({ code }) => code === pressOf(key)))
                    .map((one) => `${makerOf(one)} uses ${keyName(one.key)} for “${one.title}”. `)}
                  <Tool onClick={() => setPicked(undefined)}>Show all keys</Tool>
                </p>
              )}
              {allKeys.twice.map(doubleOf)}
              {allKeys.rest.map(({ title, lines }) => {
                const shown = lines.filter(isPicked)
                return (
                  shown.length > 0 && (
                    <Group key={title} title={title}>
                      {shown.map((line) => lineOfKey(line))}
                    </Group>
                  )
                )
              })}
            </>
          ) : onSaves ? (
            <EverySave
              {...{ saves, mods: all.mods, rowOf, supply, add }}
              page={() =>
                desk
                  .ask('runtimePage', { dotnet: false })
                  .catch((err) => setError(failure(err).message))
              }
              off={busy}
              held={deploy.off}
              take={(on) => flip(TAKE, on)}
              again={(menu) => flip(keyOf(menu), true)}
              isForgotten={(name) => goneOf(name) in drafts}
              forget={(name, on) => flip(goneOf(name), !on)}
            />
          ) : onFresh ? (
            <Take
              {...{ rowOf, from: fresh }}
              title={
                leftOf(fresh)
                  ? `${count(leftOf(fresh), 'setting')} with a new default`
                  : 'All new defaults are in use'
              }
              about="Mod updates brought new defaults. You still have the old ones."
              all={() => takeAll(fresh)}
            />
          ) : onTheirs ? (
            <Compare
              {...{ others, source, different, rowOf }}
              read={!!theirs || !!error}
              choose={setSource}
              all={() => takeAll(different)}
            />
          ) : open?.menu.damaged ? (
            <>
              <Part
                title={DAMAGED.name}
                about="So your settings of this mod do not count. The damaged file stays beside the new one, with “.damaged” at its end."
                aside={
                  <Tool off={busy} onClick={() => void repair(open.menu)}>
                    Use the file of the mod
                  </Tool>
                }
              />
              <p className="t-small muted">{open.menu.damaged}</p>
            </>
          ) : open ? (
            <>
              {held && (
                <Part
                  title="These are in your save"
                  about={
                    saves
                      ? 'Turn on “In every save” to change them here.'
                      : 'Change them in the game. Here you only see them.'
                  }
                  aside={
                    saves && (
                      <Tool
                        off={busy ?? deploy.off}
                        title={ADDS}
                        onClick={() =>
                          // That page says what is missing.
                          saves.lacks.length ? goTo(SAVES) : void add(open.menu.name)
                        }
                      >
                        Turn on
                      </Tool>
                    )
                  }
                />
              )}
              {!hits && open.menu.presets && (
                <div className="presets" role="group" aria-label="From the mod">
                  <span className="t-small muted">From the mod</span>
                  {open.menu.presets.map(({ title, values }) => {
                    const lines = values.flatMap(([id, value]) => {
                      const setting = byId.get(keyOf(open.menu, id))?.setting
                      if (!setting || isFixed(setting)) return []
                      return [{ setting, value, same: valueOf(open.menu, setting) === value }]
                    })
                    const from = [{ menu: open.menu, lines }]
                    const left = leftOf(from)
                    return (
                      <Tool
                        key={title}
                        pressed={!left}
                        title={left ? `Changes ${count(left, 'setting')}` : 'In use'}
                        onClick={() => takeAll(from)}
                      >
                        {nameOf({ title, id: title })}
                      </Tool>
                    )
                  })}
                </div>
              )}
              {hits ? (
                hits.map((page, i) => (
                  <Settings key={i} settings={page.settings} above={plain(page.title)}>
                    {(setting) => rowOf(open.menu, setting)}
                  </Settings>
                ))
              ) : (
                <Columns settings={shown} marked={counted}>
                  {(setting, game) => rowOf(open.menu, setting, { game })}
                </Columns>
              )}
              {hits && !hits.length && <p className="t-body">Nothing in {title} matches.</p>}
              {open.menu.partly && (
                <p className="t-small muted">
                  Its file only has what you changed. The rest is in its menu in the game.
                </p>
              )}
              {open.menu.shared && counts && <p className="t-small muted">Same in all profiles.</p>}
              {counted && (
                <p className="t-small muted">
                  {open.menu.unseen
                    ? 'These are the values of a new game.'
                    : 'These are from the save you played last.'}{' '}
                  Your changes go into every save.
                </p>
              )}
              {open.menu.leftOut && (
                <p className="t-small muted">
                  {open.menu.crashed && CRASHED + ' Turn it on to try again. '}
                  Each save keeps its own settings.
                </p>
              )}
            </>
          ) : (
            <p className="t-body">
              {found.length
                ? `Nothing in “${only}” matches, but ${count(found.length, 'other mod')} ${found.length > 1 ? 'do' : 'does'}.`
                : 'No settings match.'}
            </p>
          )}
        </section>
      </Told>
    </Bench>
  )
}

/** How far below the top of a pane something is now. */
const below = (pane: Element, one: Element) =>
  one.getBoundingClientRect().top - pane.getBoundingClientRect().top

/** The headlines of one long page, at the left. A press goes there. */
function Headlines({
  of,
  all,
  pane,
  quiet,
  show,
}: {
  of: string
  all: [string, string][]
  pane: RefObject<HTMLElement | null>
  /** The page is not there now. */
  quiet: boolean
  show: () => void
}) {
  const [at, setAt] = useState(0)
  const went = useRef(false)
  const places = useCallback(() => {
    const there = [...(pane.current?.querySelectorAll('.headline') ?? [])]
    return all.map(([, title]) => there.find((one) => one.textContent === title))
  }, [all, pane])
  useEffect(() => {
    const look = ({ target }: Event) => {
      if (target !== pane.current) return
      // The last ones cannot come to the top, so the press counts.
      if (went.current) return void (went.current = false)
      setAt(Math.max(0, places().filter((one) => one && below(pane.current!, one) < 60).length - 1))
    }
    document.addEventListener('scroll', look, true)
    return () => document.removeEventListener('scroll', look, true)
  }, [pane, places])
  return (
    <div className="pages" role="group" aria-label={'Headlines of ' + of}>
      {all.map(([name], i) => (
        <Tool
          key={name}
          pressed={at === i && !quiet}
          onClick={() => {
            show()
            const [on, to] = [pane.current!, places()[i]]
            const before = on.scrollTop
            // With as much room above it as the first one has.
            on.scrollTop = i && to ? before + below(on, to) - 16 : 0
            went.current = on.scrollTop !== before
            setAt(i)
          }}
        >
          {name || 'Start'}
        </Tool>
      ))}
    </div>
  )
}

/** Below a page, as in the game: what the setting under the pointer is for. */
function Told({ of, children }: { of?: (key: string) => ReactNode; children: ReactNode }) {
  const [key, setKey] = useState('')
  const point = ({ target }: SyntheticEvent) => {
    const line = (target as Element).closest<HTMLElement>('li[data-id]')
    if (line) setKey(line.dataset.id!)
  }
  return (
    <>
      <div className="told" onPointerOver={point} onFocus={point}>
        {children}
      </div>
      {of && (
        // Each control has this text itself.
        <div className="at-told" aria-hidden="true">
          {of(key)}
        </div>
      )}
    </>
  )
}

/** The settings of a page in two columns. Menus of the game say where each one is. */
function Columns({
  settings,
  marked,
  children,
}: {
  settings: ModSetting[]
  /** Each name leaves room for the mark that it is set in every save, so none moves. */
  marked: boolean
  children: (setting: ModSetting, place: CSSProperties) => ReactNode
}) {
  const isPlaced = settings.every(({ at }) => at !== undefined)
  // A row without anything takes no room.
  const places = settings.flatMap(({ at, head }) => [at, head].filter((at) => at !== undefined))
  const rows = [...new Set(places.map((at) => at >> 1))].sort((a, b) => a - b)
  const placeOf = (at: number | undefined) =>
    at === undefined || !isPlaced
      ? {}
      : { gridRow: rows.indexOf(at >> 1) + 1, gridColumn: (at % 2) + 1 }
  let last = ''
  return (
    <ul className="at-facts game" data-marked={marked || undefined}>
      {settings.map((setting, i) => {
        const title = groupOf(setting)
        const isNew = isPlaced ? setting.head !== undefined : title !== last
        last = title
        return (
          <Fragment key={i}>
            {isNew && title && (
              <li
                className={
                  'headline' +
                  (isPlaced ? '' : ' wide') +
                  (i && placeOf(setting.head).gridRow !== 1 ? '' : ' top')
                }
                style={placeOf(setting.head)}
              >
                <h3 className="t-strong">{title}</h3>
                {setting.about && <OfSection text={setting.about} />}
              </li>
            )}
            {children(setting, placeOf(setting.at))}
          </Fragment>
        )
      })}
    </ul>
  )
}

const isInAFile = ({ place, value }: ModSetting) =>
  place !== 'game' && place !== 'save' && value !== null
const inASave = ({ pages }: ModMenu) =>
  pages.some(({ settings }) => settings.some(({ place, kept }) => place === 'save' || kept))

const LACKS: Record<Saves['lacks'][number], string> = {
  skyrim: 'Needs Skyrim 1.6.1170 or newer. Yours is older.',
  skyui: 'Needs SkyUI.',
  library: 'Needs Address Library for your version of Skyrim.',
  runtime: 'Needs the newest Visual C++ Redistributable (x64). Without it, Skyrim can crash.',
}
const CRASHED = 'Skyrim closed twice while Atrium was at this mod, so it is left out.'
const ADDS = 'Add a small mod to this profile and deploy it'
/** What is set in every save, and what could not be. */
function EverySave({
  saves,
  mods,
  rowOf,
  supply,
  page,
  off,
  held,
  add,
  take,
  again,
  isForgotten,
  forget,
}: {
  saves: Saves
  mods: ModMenu[]
  rowOf: (menu: ModMenu, setting: ModSetting) => ReactNode
  supply: Props['supply']
  /** Opens the one of Microsoft with its runtime. */
  page: () => void
  off?: string
  /** Why nothing can be deployed now. */
  held?: string
  add: () => Promise<void>
  take: (on: boolean) => void
  /** Turns a mod on that was left out. */
  again: (menu: ModMenu) => void
  isForgotten: (name: string) => boolean
  forget: (name: string, on: boolean) => void
}) {
  const why = off ?? held ?? (saves.lacks.length ? 'Something is missing for it' : undefined)
  const button = (label: string) => (
    <button
      className={'at-btn t-strong' + (saves.lacks.length ? '' : ' primary')}
      disabled={!!why}
      {...hint(why ?? ADDS)}
      onClick={() => void add()}
    >
      {label}
    </button>
  )
  const lacks = saves.lacks.map((what) => (
    <div className="lack" key={what}>
      <p className="t-body warning">{LACKS[what]}</p>
      {what === 'skyui' && supply(12604, 'SkyUI')}
      {what === 'library' && supply(32444, 'Address Library')}
      {what === 'runtime' && (
        <button className="at-btn t-strong primary" onClick={page}>
          Open Microsoft’s page
        </button>
      )}
    </div>
  ))
  if (saves.engine === 'ready')
    return (
      <div className="first">
        <p className="t-body">
          Some mods keep their settings inside each save. A new character then starts without them.
        </p>
        <p className="t-body">
          Turn this on, and what you set here or in the game counts in every save.
        </p>
        {lacks}
        {button('Turn on')}
      </div>
    )
  if (!saves.on)
    return (
      <p className="t-body">
        Off. Each save keeps its own settings. Your choices are still here when you turn it on.
      </p>
    )
  const rows = mods.flatMap((menu) => {
    const settings = menu.pages.flatMap(({ settings }) => settings)
    const kept = settings.filter(({ kept }) => kept !== undefined)
    return kept.length && !menu.leftOut ? [{ menu, kept }] : []
  })
  const failed = rows.flatMap(({ menu, kept }) =>
    kept.filter(({ failed }) => failed).map((setting) => ({ menu, setting })),
  )
  const names = (some: ModMenu[]) => list(some.map(({ title }) => plain(title)))
  const silent = mods.filter(({ silent, leftOut }) => silent && !leftOut)
  const leftOut = mods.filter(({ leftOut, crashed }) => leftOut && !crashed)
  const crashed = mods.filter(({ leftOut, crashed }) => leftOut && crashed)
  const sum = rows.reduce((sum, { kept }) => sum + kept.length, 0)
  const { gone = [] } = saves
  return (
    <>
      {lacks.length > 0 && <div className="first">{lacks}</div>}
      {saves.engine === 'old' && (
        <div className="first">
          <p className="t-body">There is a newer version of the small mod for this.</p>
          {button('Update')}
        </div>
      )}
      {saves.others.length > 0 && (
        <p className="t-body warning">
          {list(saves.others)} does the same, so Atrium sets nothing. Use only one of them.
        </p>
      )}
      {crashed.map((menu) => (
        <div className="lack" key={menu.name}>
          <p className="t-body warning">
            {plain(menu.title)}: {CRASHED}
          </p>
          <button
            className="at-btn t-strong"
            aria-label={`Try ${plain(menu.title)} again`}
            onClick={() => again(menu)}
          >
            Try again
          </button>
        </div>
      ))}
      {sum > 0 && !saves.others.length && (
        <p className="t-body">
          {`${count(sum, 'setting')} of ${count(rows.length, 'mod')} ${sum > 1 ? 'count' : 'counts'} in every save.`}
          {failed.length > 0 &&
            ` ${failed.length.toLocaleString('en-US')} could not be set the last time.`}
        </p>
      )}
      {failed.length > 0 && (
        <Group title="Not set the last time">
          {failed.map(({ menu, setting }) =>
            rowOf(menu, { ...setting, help: [plain(menu.title), setting.help].join('\n').trim() }),
          )}
        </Group>
      )}
      <Part
        title="From one save to all others"
        about={
          saves.take
            ? 'The next save you load gives its settings to all others.'
            : 'Copies the settings of one save into all others.'
        }
        aside={
          <Tool pressed={saves.take} onClick={() => take(!saves.take)}>
            Use the next save I load
          </Tool>
        }
      />
      {rows.map(({ menu, kept }) => {
        const fine = kept.filter(({ failed }) => !failed)
        return (
          fine.length > 0 && (
            <Settings key={menu.name} settings={fine} above={plain(menu.title)}>
              {(setting) => rowOf(menu, setting)}
            </Settings>
          )
        )
      })}
      {!rows.length && (
        <p className="t-body">
          {saves.seen || mods.some(({ unseen }) => unseen)
            ? 'Nothing yet. Change a mod at the left or in the game, and every save gets it.'
            : 'Start Skyrim and load a save once. Then the settings are here.'}
        </p>
      )}
      {silent.length > 0 && (
        <p className="t-small muted">
          Did not answer in the game, so nothing was set: {names(silent)}
        </p>
      )}
      {leftOut.length > 0 && (
        <p className="t-small muted">Each save keeps its own: {names(leftOut)}</p>
      )}
      {gone.length > 0 && (
        <Part
          title="Waiting for their mods"
          about="These mods are off or gone. Their settings are kept until they are back."
        >
          <ul className="at-facts">
            {gone.map(({ name, title, settings }) => (
              <li key={name}>
                <div className="t-body">{plain(title)}</div>
                <span className="t-small muted">
                  {isForgotten(name) ? 'Forgotten when you save' : count(settings, 'setting')}
                </span>
                <Tool
                  label={
                    (isForgotten(name) ? 'Keep' : 'Forget') + ' the settings of ' + plain(title)
                  }
                  onClick={() => forget(name, !isForgotten(name))}
                >
                  {isForgotten(name) ? 'Keep' : 'Forget'}
                </Tool>
              </li>
            ))}
          </ul>
        </Part>
      )}
    </>
  )
}

/** Values from somewhere else beside the own ones. */
type Offers = { menu: ModMenu; lines: { setting: ModSetting; value: Value; same: boolean }[] }[]
const leftOf = (from: Offers) =>
  from.reduce((sum, { lines }) => sum + lines.filter(({ same }) => !same).length, 0)

/** Settings that can have another value, one after the other or all at once. */
function Take({
  title,
  about,
  from,
  rowOf,
  all,
}: {
  title: string
  about: string
  from: Offers
  rowOf: (menu: ModMenu, setting: ModSetting, more: { use: Value }) => ReactNode
  all: () => void
}) {
  return (
    <>
      <Part
        title={title}
        about={about}
        aside={
          <Tool disabled={!leftOf(from)} onClick={all}>
            Use all
          </Tool>
        }
      />
      {from.map(({ menu, lines }) => (
        <Settings
          key={menu.name}
          settings={lines.map(({ setting }) => setting)}
          above={plain(menu.title)}
        >
          {(setting) =>
            rowOf(menu, setting, { use: lines.find((line) => line.setting === setting)!.value })
          }
        </Settings>
      ))}
    </>
  )
}

/** What is set differently in another profile, to take it over. */
function Compare({
  others,
  source,
  different,
  read,
  rowOf,
  choose,
  all,
}: {
  others: Profile[]
  source?: string
  different: Offers
  /** Whether the settings of the other profile are here. */
  read: boolean
  choose: (id: string) => void
} & Pick<ComponentProps<typeof Take>, 'rowOf' | 'all'>) {
  const name = others.find(({ id }) => id === source)?.name
  const left = leftOf(different)
  return (
    <>
      {others.length > 1 && (
        <div className="from" role="group" aria-label="Profile">
          {others.map(({ id, name }) => (
            <Tool key={id} pressed={id === source} onClick={() => choose(id)}>
              {name}
            </Tool>
          ))}
        </div>
      )}
      {!name ? (
        <p className="t-body">Choose a profile to compare with.</p>
      ) : !read ? (
        <>
          <p className="t-body">Reading the settings of {name}</p>
          <Track name="Progress" at={undefined} />
        </>
      ) : !different.length ? (
        <p className="t-body">Nothing is different in {name}.</p>
      ) : (
        <Take
          {...{ rowOf, all }}
          from={different}
          title={
            left
              ? `${count(left, 'setting')} of ${name} ${left > 1 ? 'are' : 'is'} different`
              : `As in ${name} now`
          }
          about="These are your values. The buttons take the other ones."
        />
      )}
    </>
  )
}

/** Settings below the headlines that their mod gives them. */
function Settings({
  settings,
  above,
  aside,
  children,
}: {
  settings: ModSetting[]
  /** The page that they are from. */
  above: string
  /** Stands at the end of the first headline. */
  aside?: ReactNode
  children: (setting: ModSetting) => ReactNode
}) {
  const groups: { title: string; settings: ModSetting[] }[] = []
  for (const setting of settings) {
    const title = [above, groupOf(setting)].filter(Boolean).join(' · ')
    if (groups.at(-1)?.title !== title) groups.push({ title, settings: [] })
    groups.at(-1)!.settings.push(setting)
  }
  return groups.map(({ title, settings }, i) => (
    <Group
      key={i}
      title={title}
      aside={!i && aside}
      about={!above && settings[0]!.about && <OfSection text={settings[0]!.about} />}
    >
      {settings.map(children)}
    </Group>
  ))
}
/** What a file says of a whole section. Two lines are enough, and a hint has the rest. */
function OfSection({ text }: { text: string }) {
  const said = joined(plain(text))
  const inOne = said.replace(/([^\s.,:;!?])\n/g, '$1. ').replace(/\n/g, ' ')
  return (
    <span className="t-small muted of-section" {...hint(said.length > 100 ? said : undefined)}>
      {inOne}
    </span>
  )
}
function Group({
  title,
  aside,
  about,
  children,
}: {
  title: string
  aside?: ReactNode
  about?: ReactNode
  children: ReactNode
}) {
  const lines = <ul className="at-facts">{children}</ul>
  return title ? <Part {...{ title, aside, about }}>{lines}</Part> : <div>{lines}</div>
}

type Control = {
  id: string
  setting: ModSetting
  value: Value
  idle?: string
  set: (value: Value) => void
}
function Row({
  id: key,
  game,
  first,
  use,
  note,
  error,
  also,
  near,
  harm,
  idle,
  set,
  keep,
  ...control
}: Omit<Control, 'set' | 'idle'> & {
  /** Its place on a page as in the game. There, the line below all of them explains it. */
  game?: CSSProperties
  /** What Undo goes back to. */
  first: Value
  /** What another profile has there. */
  use?: Value
  /** What it was before, or what the mod has. */
  note?: ReactNode
  error?: string
  /** What else the same key does. */
  also?: ReactNode
  /** What it does with other keys held, which is no mistake. */
  near?: ReactNode
  /** What its author says against the value. */
  harm?: string | false
  /** Why it does nothing now. */
  idle?: string
  set: (value: Value, reset?: boolean) => void
  /** Whether it is set in every save. */
  keep: (on: boolean) => void
}) {
  const { setting, value } = control
  const id = useId()
  // A text can go on in the next line, without a name.
  const name = isSetting(setting) ? nameOf(setting) : plain(setting.title)
  const help = helpOf(setting)
  const [open, setOpen] = useState(false)
  const changed = first !== value
  const fixed = isFixed(setting)
  const other = !changed && setting.default !== null && setting.default !== value
  const icon = game ? undefined : switchOf(setting) ? 'switch' : ICONS[setting.kind]
  return (
    <li
      data-changed={changed || undefined}
      data-idle={(!!idle && !fixed) || undefined}
      data-id={key}
      style={game}
    >
      <div>
        {icon && <Icon name={icon} className="kind" />}
        <label
          className="t-body"
          htmlFor={fixed ? undefined : id}
          {...hint(
            setting.place === 'save' || !isSetting(setting) || name === plain(setting.title)
              ? undefined
              : `In its file: ${setting.id}`,
          )}
        >
          {name}
        </label>
        {(note || help) && (
          <span
            className="t-small muted help"
            id={id + 'help'}
            data-short={(!game && help.length > LONG && !open) || undefined}
          >
            {note}
            {note && help && '\n'}
            {help}
          </span>
        )}
        {!game && help.length > LONG && (
          <button
            className="more t-small"
            aria-expanded={open}
            aria-label={(open ? 'Less about ' : 'More about ') + name}
            onClick={() => setOpen(!open)}
          >
            {open ? 'Less' : 'More'}
          </button>
        )}
        {setting.missing && <span className="t-small muted">New in this version</span>}
      </div>
      {fixed ? (
        <span
          className="t-small muted fixed"
          tabIndex={setting.why ? 0 : undefined}
          {...hint(setting.why)}
        >
          {setting.value === null ? (
            'Only in the game'
          ) : (
            <Shown {...{ setting }} value={setting.value} />
          )}
        </span>
      ) : (
        <Field {...control} {...{ id, set, idle }} told={!!(note || help)} />
      )}
      {use !== undefined ? (
        <Tool
          className="kept"
          label={`Use ${inWords(setting, use)} for ${name}`}
          title={inWords(setting, use)}
          pressed={use === value}
          disabled={use === value}
          onClick={() => set(use)}
        >
          <span>
            Use <Shown {...{ setting }} value={use} short />
          </span>
        </Tool>
      ) : (
        setting.kept !== undefined && (
          <Tool
            className="kept sign"
            label={`${name} in every save`}
            title={setting.kept ? 'Let each save keep its own' : 'Set it in all your saves'}
            pressed={setting.kept}
            onClick={() => keep(!setting.kept)}
          >
            <Icon name="save" />
          </Tool>
        )
      )}
      {/* It would do the same as the button for the new value. */}
      {!fixed && (changed || (other && use !== setting.default)) && (
        <Tool
          className="back"
          label={(changed ? 'Undo ' : 'Reset ') + name}
          title={
            changed
              ? game && `Back to ${inWords(setting, first)}`
              : setting.place === 'save'
                ? 'Use what it was before'
                : 'Use the default of the mod'
          }
          onClick={() => (changed ? set(first) : set(setting.default, true))}
        >
          {game ? <Icon name="undo" /> : changed ? 'Undo' : 'Reset'}
        </Tool>
      )}
      {also && <div className="t-small warning also">{also}</div>}
      {near && <div className="t-small muted also">{near}</div>}
      {harm && <p className="t-small warning also">{harm}</p>}
      {idle && !fixed && (
        <p className="t-small muted idle" id={id + 'idle'}>
          {idle}
        </p>
      )}
      {setting.failed && <p className="t-small warning">Not set. {setting.failed}</p>}
      {error && (
        <p className="t-small blocked" role="alert">
          {error}
        </p>
      )}
    </li>
  )
}

/** React only knows the event of every step, and this one comes when the person is done. */
const settled =
  (done: (value: string) => void): RefCallback<HTMLInputElement> =>
  (el) => {
    if (!el) return
    const change = () => done(el.value)
    el.addEventListener('change', change)
    return () => el.removeEventListener('change', change)
  }

type KeysOf = [title: string, keys: [name: string, key: Value][]]
/** All keys on paper. It is only there for the printer, and then nothing else is. */
function KeySheet({ profile, groups }: { profile: string; groups: KeysOf[] }) {
  const used = groups
    .map(([title, keys]) => [title, keys.filter(([, key]) => chordOf(key).key > 0)] as const)
    .filter(([, keys]) => keys.length)
  return createPortal(
    <section className="at-paper" aria-hidden="true">
      <h1>Keys of {profile}</h1>
      {used.map(([title, keys], i) => (
        <div key={i}>
          <h2>{title}</h2>
          <ul>
            {keys.map(([name, key], i) => (
              <li key={i}>
                <kbd>{keyName(key)}</kbd> {name}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </section>,
    document.body,
  )
}

const UNKNOWN = 'Not known'
const OPEN = 'Only the game knows it yet. You can still set it.'
function Field({ id, setting, value, idle, told, set }: Control & { told: boolean }) {
  const now = value === null ? '' : String(value)
  const [draft, setDraft] = useState(now)
  const [typing, setTyping] = useState(false)
  /** Somebody wants a number that has no name. */
  const [other, setOther] = useState(false)
  useEffect(() => setDraft(now), [now])
  const name = nameOf(setting)
  const about = [told && id + 'help', idle && id + 'idle'].filter(Boolean)
  const disabled = !!idle
  const says = { id, disabled, 'aria-describedby': about.join(' ') || undefined }
  // A refused value can be anything, and nobody knows some of them.
  const number =
    setting.kind === 'slider' || setting.kind === 'number' || typeof setting.value === 'number'
  const finish = (text: string) => {
    const typed = number ? Number(text.trim().replace(',', '.')) : text
    // What is no number goes as it is, and the answer says what it has to be.
    set(number && (!text.trim() || Number.isNaN(typed)) ? text : typed)
  }
  const isNumber = number && !!draft.trim() && !Number.isNaN(Number(draft))
  const field = (more: Pick<ComponentProps<'input'>, 'id' | 'aria-label' | 'style'> = {}) => (
    <input
      {...says}
      {...more}
      className="t-path"
      inputMode={number ? 'decimal' : undefined}
      spellCheck={false}
      autoComplete="off"
      placeholder={value !== null ? undefined : setting.kind === 'slider' ? '?' : UNKNOWN}
      value={typing || !isNumber ? draft : written(setting, Number(draft))}
      onFocus={() => setTyping(true)}
      onChange={(e) => {
        setTyping(true)
        setDraft(e.currentTarget.value)
      }}
      autoFocus={other}
      onBlur={() => {
        setTyping(false)
        setOther(false)
        if (draft !== now) finish(draft)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur()
        // It would close the dialog too.
        if (e.key === 'Escape' && draft !== now) {
          e.preventDefault()
          setDraft(now)
        }
      }}
    />
  )
  const slider = (min: number, max: number, step: number | null) => {
    // Such as "9.5 drops". It has the same room for each value, so that the slider does not move.
    const width = Math.max(...[min, max, Number(value)].map((one) => written(setting, one).length))
    return (
      <div className="two">
        <input
          {...says}
          type="range"
          {...{ min, max }}
          {...hint(`From ${min} to ${max}`)}
          aria-valuetext={isNumber ? written(setting, Number(draft)) : UNKNOWN}
          step={step || 'any'}
          value={draft || min}
          onChange={(e) => setDraft(e.currentTarget.value)}
          ref={settled(finish)}
        />
        {field({
          id: undefined,
          'aria-label': name + ', as a number',
          style: { width: `calc(${width}ch + 14px)` },
        })}
      </div>
    )
  }
  const both = switchOf(setting)
  if (both) {
    const [off, on] = both
    const is = value === on
    return (
      <button
        {...says}
        className={(is ? 'at-state' : 'at-use') + ' t-small tick'}
        role="switch"
        aria-checked={is}
        aria-label={value === null ? `${name}, not known` : name}
        onClick={() => set(is ? off : on)}
      >
        {value === null ? '?' : is ? 'On' : 'Off'}
      </button>
    )
  }
  const names = namesOf(setting)
  const choice = (more?: ReactNode) => (
    <select
      {...says}
      className={names.some(([, name]) => name.length > 20) ? 'wide' : undefined}
      value={now}
      onChange={({ currentTarget: { value: text } }) => {
        const one = names.find(([value]) => String(value) === text)
        if (one) set(one[0])
        else setOther(true)
      }}
    >
      {!names.some(([value]) => String(value) === now) && (
        <option value={now}>{now || UNKNOWN}</option>
      )}
      {names.map(([value, name], i) => (
        <option key={i} value={String(value)}>
          {name}
        </option>
      ))}
      {more}
    </select>
  )
  switch (setting.kind) {
    case 'slider': {
      const { min, max, step } = setting
      if (names.length) return choice()
      if (min === null || max === null || max <= min) return field()
      return slider(min, max, step)
    }
    case 'list':
      return names.length ? choice() : field()
    case 'number': {
      const { limits } = setting
      if (limits && Number(value) >= limits.min && Number(value) <= limits.max)
        return slider(limits.min, limits.max, limits.step)
      if (other || !names.some(([number]) => number === value)) return field()
      return choice(<option value="other">Another number</option>)
    }
    case 'color': {
      // Two more digits say how much one can see through it. If all are 0, there was no colour, and
      // a new one would not be seen either.
      const through = now === '#00000000' ? 'ff' : now.slice(7)
      return (
        <div className="two color">
          <input
            {...says}
            type="color"
            value={(draft || '#000000').slice(0, 7)}
            onChange={(e) => setDraft(e.currentTarget.value + through)}
            ref={settled((color) => finish(color + through))}
          />
          {field({ id: undefined, 'aria-label': name + ', as a code' })}
        </div>
      )
    }
    case 'key':
      return <Key {...{ id, setting, value, disabled, set }} name={name} />
    case 'text':
      if (other || !names.some(([word]) => word === value)) return field()
      return choice(<option value="">Another text</option>)
    default:
      return field()
  }
}

function Key({
  id,
  setting,
  value,
  disabled,
  set,
  name,
}: Control & { name: string; disabled: boolean }) {
  const [waiting, setWaiting] = useState(false)
  const [unknown, setUnknown] = useState(false)
  /** What is held down while it waits, if the mod can have that. */
  const [held, setHeld] = useState<number[]>([])
  const down = useRef(held)
  const canHold = !!(setting.combo || setting.with)
  const button = useRef<HTMLButtonElement>(null)
  const done = useRef(set)
  done.current = set
  const now = value === null ? UNKNOWN : keyName(value)
  const none = !(chordOf(value).key > 0)
  // MCM Helper and SkyUI count -1 as no key, and most files of plugins 0.
  const nothing = setting.place === 'plugin' || setting.id.startsWith('u') ? 0 : -1
  // As in the game, the next thing that somebody presses is the key, wherever the pointer is.
  useEffect(() => {
    if (!waiting) return
    const all = { capture: true }
    const hold = (codes: number[]) => {
      down.current = codes
      setHeld(codes)
    }
    hold([])
    const take = (code: number | undefined) => {
      if (code) done.current(down.current.length ? [...down.current, code].join('+') : code)
      setWaiting(!code)
      setUnknown(!code)
    }
    const stop = (e: Event) => {
      e.preventDefault()
      e.stopPropagation()
    }
    const press = (e: KeyboardEvent) => {
      stop(e)
      if (e.repeat) return
      const code = codeOf(e.code)
      if (e.code === 'Escape') setWaiting(false)
      else if (canHold && code && isHeld(code)) hold([...down.current, code])
      else take(code)
    }
    // Shift alone is a key too.
    const release = (e: KeyboardEvent) => {
      const code = codeOf(e.code)
      if (!code || !down.current.includes(code)) return
      stop(e)
      hold(down.current.filter((one) => one !== code))
      take(code)
    }
    const click = (e: MouseEvent) => {
      if (!e.button) return button.current?.contains(e.target as Node) || setWaiting(false)
      stop(e)
      // The rest of this press would open a menu, or go back to the last page.
      addEventListener(e.button === 2 ? 'contextmenu' : 'mouseup', stop, { ...all, once: true })
      take(mouseCode(e.button))
    }
    const away = () => setWaiting(false)
    addEventListener('keydown', press, all)
    addEventListener('keyup', release, all)
    addEventListener('mousedown', click, all)
    addEventListener('blur', away)
    return () => {
      removeEventListener('keydown', press, all)
      removeEventListener('keyup', release, all)
      removeEventListener('mousedown', click, all)
      removeEventListener('blur', away)
    }
  }, [waiting, canHold])
  return (
    <div className="keys">
      <button
        ref={button}
        id={id}
        className="at-use t-small key"
        disabled={disabled}
        aria-label={waiting ? `Press a key for ${name}` : `${name}, now ${now}`}
        aria-pressed={waiting}
        {...hint(waiting ? undefined : 'Click, then press the new key')}
        onClick={() => {
          setWaiting(!waiting)
          setUnknown(false)
        }}
        onBlur={() => setWaiting(false)}
      >
        {waiting ? (
          unknown ? (
            'Skyrim lacks this key'
          ) : held.length ? (
            [...held.map(keyName), '…'].join(' + ')
          ) : (
            'Press a key, or Esc'
          )
        ) : value !== null && none ? (
          'Set a key'
        ) : (
          <kbd>{now}</kbd>
        )}
      </button>
      {!none && !waiting && (setting.place !== 'save' || setting.clears) && (
        <Tool
          label={'No key for ' + name}
          title="No key"
          disabled={disabled}
          onClick={() => set(nothing)}
        >
          <Icon name="cross" />
        </Tool>
      )}
    </div>
  )
}
