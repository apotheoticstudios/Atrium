/** A saved game of a profile. */
export type Save = {
  /** Name of the file, with .ess. */
  file: string
  /** Seconds since 1970. */
  time: number
  bytes: number
  /** Whether SKSE has data of its own for it. */
  coSave: boolean
  details: Details | null
  /** Why it has no details. */
  problem: string | null
}
type Details = {
  number: number
  character: string
  level: number
  place: string
  /** The name that Skyrim has for it, such as NordRace. */
  race: string
  /** Such as 012.34.56. */
  played: string
  /** How many it was made with. */
  plugins: number
  /** Those that the profile does not load now. */
  missing: Missing[]
}
type Missing = {
  name: string
  light: boolean
  /** The profile has it, but it is off. */
  off: boolean
}
/** One of these, and the versions of mods that have it. Those of the profile come first. */
export type Needed = Missing & { mods: string[] }

export type IniFile = 'Skyrim.ini' | 'SkyrimPrefs.ini' | 'SkyrimCustom.ini'
export type IniSetting = { section: string; key: string; value: string | null }
/** No value removes the setting. */
export type IniChange = IniSetting & { file: IniFile }
