export type Value = boolean | number | string | null

/** What a setting can be. The program for them has the last word on every value. */
type Kind =
  | { kind: 'toggle' | 'color' | 'key' | 'text' }
  | {
      kind: 'slider'
      min: number | null
      max: number | null
      step: number | null
      /** What each number means, if the menu says it. */
      names?: [number, string][]
      /** How the game writes it, such as `{1} seconds` with one decimal. */
      format?: string
    }
  /** Some files say what a number means or its limits, but others can be possible too. */
  | {
      kind: 'number'
      whole: boolean
      names?: [number, string][]
      limits?: { min: number; max: number; step: number }
    }
  /** The value is a place in the list, or the text itself. */
  | { kind: 'list'; options: string[]; labels: string[] }
  /** The game only shows it, or it is a button there. */
  | { kind: 'shown' }
/** When a setting counts: as long as the switch with this ID is on. Null is what only the game
 * knows. */
export type Needs = string | boolean | null | { not: Needs } | { any: Needs[] }
export type ModSetting = Kind & {
  id: string
  /** The headline above it. */
  group: string
  title: string
  help: string
  /** Those in a save are as in the last one, and a change is set in every save. Only the game can
   * change the others there. */
  place: 'file' | 'hotkeys' | 'plugin' | 'save' | 'game'
  value: Value
  /** Null if nobody knows it. */
  default: Value
  /** Only the file of the mod has it, such as after an update, and not the one that counts. */
  missing?: true
  /** The value is still the one that an earlier version of the mod brought, and not the new one, so
   * nobody chose it. */
  stale?: true
  /** Whether it is set in every save, of what somebody changed there. */
  kept?: boolean
  /** Why it could not be set the last time. */
  failed?: string
  /** Why only the game can change it, or what else to know about it. */
  why?: string
  /** The game greys it out or hides it without this. */
  needs?: Needs
  /** Its place in the two columns of the game. 0 and 1 are the first row. */
  at?: number
  /** The place of its headline, for the first one below it. */
  head?: number
  /** The game can take this key away. */
  clears?: true
  /** The value can have keys that are held with it, as in `42+47`. */
  combo?: true
  /** Other settings say which keys are held with it: their IDs, and the key for each value. */
  with?: [id: string, keys: [value: number, key: number][]][]
  /** What a text can be, if its explanation says it. Others can be possible too. */
  words?: string[]
  /** What its file says of all settings below this headline, for the first one. */
  about?: string
}
export type ModMenu = {
  name: string
  title: string
  /** The name of its mod in Atrium, if that is another one. */
  from?: string
  /** The category that its mod has in Library. */
  category?: string
  /** The first page of a menu often has no title. */
  pages: { title: string; settings: ModSetting[] }[]
  /** All profiles have the same file, because no mod brought it. */
  shared: boolean
  /** What the mod brings as a choice for many settings at once: the IDs, each with its value. */
  presets?: { title: string; values: [string, Value][] }[]
  /** Its file only has what somebody changed in the game. */
  partly?: true
  /** Somebody wants it to stay as each save has it. */
  leftOut?: true
  /** It did not answer in the game, so nothing was set there. */
  silent?: true
  /** The game ended twice while it was read or set, so our part in the game left it out. */
  crashed?: true
  /** Why the file with its settings cannot be read, although the one of its mod can. */
  damaged?: string
  /** No save had it yet, so the values are those of a new game. */
  unseen?: true
}
/** How it stands with settings that are set in every save. */
export type Saves = {
  /** The part that does it is not in the profile yet, or an older one is. */
  engine: 'ready' | 'old' | 'on'
  /** What it needs and is not there, such as a newer Skyrim, or Microsoft's runtime. */
  lacks: ('skyrim' | 'skyui' | 'library' | 'runtime')[]
  on: boolean
  /** The next save that is loaded gives all its settings to the others. */
  take: boolean
  /** It has seen the menus of a save. */
  seen: boolean
  /** Other mods that do the same. With one of them, it sets nothing. */
  others: string[]
  /** What waits for a mod that is not there any more. An older program does not know it. */
  gone?: { name: string; title: string; settings: number }[]
}
/** Without an ID it is a whole mod, and without a name it is everything. */
export type InSaves =
  | { kind: 'add' }
  | { kind: 'take'; on: boolean }
  | { kind: 'keep'; name: string; id: string; on: boolean }
  | { kind: 'forget'; name: string }
/** What another profile has there, by the name of the mod. */
export type Theirs = { name: string; id: string; value: Value }
export type ModSettings = {
  mods: ModMenu[]
  /** What Skyrim itself does with a key, also after the player changed it in the game, or what ENB or
   * ReShade does with it. */
  game: { title: string; key: number | string; by?: string }[]
  /** Files that cannot be read, and why. */
  problems: string[]
  /** Absent if there is no such part. */
  saves?: Saves
}
export const TOOLS = { outfits: 'Outfit builder', clothing: 'NPC clothing', looks: 'NPC looks' }
/** What has to be on or off before a setting counts, in words. Nothing if it counts, or if only the
 * game knows. */
export function wanting(
  needs: Needs | undefined,
  of: (id: string) => { title: string; value: Value } | undefined,
): string | undefined {
  if (needs === undefined) return
  const holds = (needs: Needs): boolean | null => {
    if (needs === null || typeof needs === 'boolean') return needs
    if (typeof needs === 'string') {
      const value = of(needs)?.value
      return typeof value === 'boolean' ? value : null
    }
    if ('not' in needs) {
      const is = holds(needs.not)
      return is === null ? null : !is
    }
    const all = needs.any.map(holds)
    return all.includes(true) || (all.includes(null) ? null : false)
  }
  const say = (needs: Needs, on: boolean): string => {
    if (needs === null || typeof needs === 'boolean') return ''
    if (typeof needs === 'string') return `“${of(needs)!.title}” ${on ? 'on' : 'off'}`
    if ('not' in needs) return say(needs.not, !on)
    const those = on ? needs.any : needs.any.filter(holds)
    const words = those.map((one) => say(one, on)).filter(Boolean)
    return [...new Set(words)].join(on ? ' or ' : ' and ')
  }
  if (holds(needs) !== false) return
  const what = say(needs, true)
  return what ? `Only with ${what}` : 'Its mod has switched it off'
}
/** A mod that Atrium made of all changed settings. */
export type SettingsMod = {
  name: string
  files: number
  /** The tools whose choices are in it too. */
  lists: (keyof typeof TOOLS)[]
  /** Files that are not in it, because others must not get what is in them. */
  private: string[]
}
