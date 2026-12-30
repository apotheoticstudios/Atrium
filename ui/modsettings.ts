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
  /** Those of the game are in the save, where only the game can change them. */
  place: 'file' | 'hotkeys' | 'plugin' | 'game'
  value: Value
  /** Null if nobody knows it. */
  default: Value
  /** Only the file of the mod has it, such as after an update, and not the one that counts. */
  missing?: true
}
export type ModMenu = {
  name: string
  title: string
  /** The first page of a menu often has no title. */
  pages: { title: string; settings: ModSetting[] }[]
  /** All profiles have the same file, because no mod brought it. */
  shared: boolean
}
export type ModSettings = {
  mods: ModMenu[]
  /** What Skyrim itself does with a key, also after the player changed it in the game. */
  game: { title: string; key: number }[]
  /** Files that cannot be read, and why. */
  problems: string[]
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
