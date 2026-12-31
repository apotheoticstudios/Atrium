export type Value = boolean | number | string | null

/** What a setting can be. The program for them has the last word on every value. */
type Kind =
  | { kind: 'toggle' | 'color' | 'key' | 'text' }
  | { kind: 'slider'; min: number | null; max: number | null; step: number | null }
  | { kind: 'number'; whole: boolean }
  /** The value is a place in the list, or the text itself. */
  | { kind: 'list'; options: string[]; labels: string[] }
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
  /** Why only the game can change it. */
  why?: string
}
export type ModMenu = {
  name: string
  title: string
  /** The first page of a menu often has no title. */
  pages: { title: string; settings: ModSetting[] }[]
  /** All profiles have the same file, because no mod brought it. */
  shared: boolean
  /** Somebody wants it to stay as each save has it. */
  leftOut?: true
  /** It did not answer in the game, so nothing was set there. */
  silent?: true
}
/** How it stands with settings that are set in every save. */
export type Saves = {
  /** The part that does it is not in the profile yet, or an older one is. */
  engine: 'ready' | 'old' | 'on'
  on: boolean
  /** The next save that is loaded gives all its settings to the others. */
  take: boolean
  /** It has seen the menus of a save. */
  seen: boolean
  /** Other mods that do the same. With one of them, it sets nothing. */
  others: string[]
}
/** Without an ID it is a whole mod, and without a name it is everything. */
export type InSaves =
  | { kind: 'add' }
  | { kind: 'take'; on: boolean }
  | { kind: 'keep'; name: string; id: string; on: boolean }
/** What another profile has there, by the name of the mod. */
export type Theirs = { name: string; id: string; value: Value }
export type ModSettings = {
  mods: ModMenu[]
  /** What Skyrim itself does with a key, also after the player changed it in the game. */
  game: { title: string; key: number }[]
  /** Files that cannot be read, and why. */
  problems: string[]
  /** Absent if there is no such part. */
  saves?: Saves
}
export const TOOLS = { outfits: 'Outfit builder', clothing: 'NPC clothing', looks: 'NPC looks' }
/** A mod that Atrium made of all changed settings. */
export type SettingsMod = {
  name: string
  files: number
  /** The tools whose choices are in it too. */
  lists: (keyof typeof TOOLS)[]
  /** Files that are not in it, because others must not get what is in them. */
  private: string[]
}
