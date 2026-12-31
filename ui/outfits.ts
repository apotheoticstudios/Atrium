/** What is taken as long as the user chooses nothing, and what told it, in a short sentence. */
export type Automatic = { name: string; why: string | null }
/** What the program that builds outfits says about the deployed profile. */
export type Outfits = {
  /** Null as long as there is a question. */
  needed: boolean | null
  /** The bodies to choose from, for women and for men. */
  installed: string[][]
  /** The body for women and the one for men, where several are installed. */
  automatic?: (Automatic | null)[]
  builds: {
    body: string
    preset: string
    /** All presets that fit this body. */
    presets: string[]
    automatic?: Automatic
    /** The mods of these presets, as far as they are known. */
    from?: Record<string, string>
    /** How much more room each gives the body than it has without a preset, in percent. */
    sizes?: Record<string, number>
    sets: number
    /** How many of them are new, or not as they were at the last build. */
    changed: number | null
  }[]
  /** Where several outfits make the same mesh. `why` is null if nothing told which one is right. */
  choices?: {
    mesh: string
    chosen: string
    automatic: Automatic
    sets: string[]
    /** What is different in the name of each, such as "" and "(HDT)". */
    versions?: string[]
    from: Record<string, string>
  }[]
  questions: { answer: '--body' | '--preset'; body: string | null; choices: string[] }[]
  /** BodySlide could not build these. Its reason is not always known. */
  failed: { set: string; why: string | null }[]
  /** Each reason for that once, in plain words, and what to do. The most frequent one is first. */
  causes?: { why: string; fix: string; mod: string | null; sets: string[] }[]
  /** Built, although it is not certain that they are the right ones. */
  guessed: { set: string; why: string; mesh?: string | null }[]
  /** Meshes that only have files for other bodies. */
  without: { mesh: string; sets: string[] }[]
  /** Bodies for which the clothes of Skyrim itself have no version. Nearly everybody wears these. */
  withoutGame?: string[]
  /** Meshes that the user left out, see `Choice`. */
  left?: { mesh: string; sets: string[] }[]
  /** Everything that is built, sorted by name. */
  pieces?: { set: string; mesh: string; mod: string | null }[]
  /** Meshes that have none for BodySlide at all. Null before the first build. */
  noFiles: string[] | null
  /** The mods that these kinds of meshes are from, as far as Atrium knows. */
  mods: Record<string, string>
  /** The answers that the profile was built with, such as after somebody copied it. */
  saved: OutfitAnswers | null
  unknownBodies: string[]
  /** Outfits with the name of another one, which BodySlide does not see. */
  twice: string[]
  unreadable: string[]
}
/**
 * What the user chose for a profile: one body for each sex, one preset for each body, and one of
 * the outfits that make the same mesh. The meshes in `leave` stay as their mod made them. Nothing
 * of it is needed.
 */
export type Choice = {
  bodies: string[]
  presets: Record<string, string>
  sets?: string[]
  leave?: string[]
}
/** A preset is sent as `3BA=Mine`. */
export type OutfitAnswers = Omit<Choice, 'presets'> & { presets: string[] }
