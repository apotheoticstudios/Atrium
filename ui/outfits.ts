/** What the program that builds outfits says about the deployed profile. */
export type Outfits = {
  /** Null as long as there is a question. */
  needed: boolean | null
  /** The bodies to choose from, for women and for men. */
  installed: string[][]
  builds: {
    body: string
    preset: string
    /** All presets that fit this body. */
    presets: string[]
    sets: number
    /** How many of them are new, or not as they were at the last build. */
    changed: number | null
  }[]
  questions: { answer: '--body' | '--preset'; body: string | null; choices: string[] }[]
  /** BodySlide could not build these. Its reason is not always known. */
  failed: { set: string; why: string | null }[]
  /** Built, although it is not certain that they are the right ones. */
  guessed: { set: string; why: string }[]
  /** Meshes that only have files for other bodies. */
  without: { mesh: string; sets: string[] }[]
  /** Meshes that have none for BodySlide at all. Null before the first build. */
  noFiles: string[] | null
  /** The mods that these two kinds of meshes are from, as far as Atrium knows. */
  mods: Record<string, string>
  /** The answers that the profile was built with, such as after somebody copied it. */
  saved: OutfitAnswers | null
  unknownBodies: string[]
  /** Outfits with the name of another one, which BodySlide does not see. */
  twice: string[]
  unreadable: string[]
}
/** What the user chose for a profile: one body for each sex, and one preset for each body. */
export type Choice = { bodies: string[]; presets: Record<string, string> }
/** A preset is sent as `3BA=Mine`. */
export type OutfitAnswers = { bodies: string[]; presets: string[] }
