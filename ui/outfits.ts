/** What is taken as long as the user chooses nothing, and what told it, in a short sentence. */
export type Automatic = { name: string; why: string | null }
/** What a mesh is worn as, for a symbol. It is not there if nothing tells it for certain. */
export type Part = 'body' | 'boots' | 'gloves' | 'helmet' | 'cloak'
/** Why an outfit has to be built. A build that was `stopped` did not get to it. */
export type Why = 'new' | 'changed' | 'shape' | 'stopped' | 'gone'
/** What the program for clothing knows of a mesh. */
export type Worn = {
  /** What the game calls it. */
  name: string
  /** Like "Heavy armor" and "Bandit". */
  kind?: string[]
  /** Who gets it by itself, like "Only for cooks". Nothing if everybody does. */
  for?: string
  /** How many have it on, or may by chance. */
  people: number
}
/** What the program that builds outfits says about the deployed profile. */
export type Outfits = {
  /** A build would change something. */
  needed: boolean
  /** How many a build left, since only BodySlide can build them and nobody said yes to that. */
  bodySlide: number
  /** The bodies to choose from, for women and for men. */
  installed: string[][]
  /** The body for women and the one for men, where several are installed. */
  automatic: (Automatic | null)[]
  builds: {
    body: string
    preset: string
    /** All presets that fit this body. */
    presets: string[]
    automatic: Automatic
    /** The mods of these presets, as far as they are known. */
    from: Record<string, string>
    /** Those that come with another one for clothes, and its name. */
    pairs?: Record<string, string>
    /** How much more room each gives the body than it has without a preset, in percent. */
    sizes: Record<string, number>
    /** The type of each, like "Athletic · Toned", as NPC looks says it. */
    kinds?: Record<string, string>
    sets: number
    /** How many of them are new, or not as they were at the last build. */
    changed: number
  }[]
  /** Where several outfits make the same mesh. `why` is null if nothing told which one is right. */
  choices: {
    mesh: string
    part?: Part
    chosen: string
    automatic: Automatic
    sets: string[]
    /** What is different in the name of each, such as "" and "(HDT)". */
    versions: string[]
    from: Record<string, string>
    /** The mesh that each starts from, for a picture before it is built. */
    shapes?: Record<string, string>
  }[]
  /** How many of `choices` come both with and without each of these. */
  types: { physics: number; skimpy: number; heels: number }
  /** Faster HDT-SMP is installed, which clothes with physics need. */
  fsmp: boolean
  /** These could not be built. `why` is what BodySlide says itself, if anything. */
  failed: { set: string; why: string | null }[]
  /** Each reason for that once, in plain words, and what to do. The most frequent one is first. */
  causes: { why: string; fix: string; mod: string | null; sets: string[] }[]
  /** Built, although it is not certain that they are the right ones. */
  guessed: { set: string; why: string; mesh?: string | null; part?: Part }[]
  /**
   * Where the last build let the body come through an outfit that was fine before. `size` is how
   * many square centimetres are left, and 0 if it could be repaired. The worst is first.
   */
  through?: {
    set: string
    mesh: string
    size: number
    where: 'neck' | 'chest' | 'back' | 'arms' | 'waist' | 'hips' | 'legs' | 'feet'
    part?: Part
  }[]
  /** Meshes that only have files for other bodies. */
  without: { mesh: string; sets: string[]; part?: Part }[]
  /** Bodies for which the clothes of Skyrim itself have no version. Nearly everybody wears these. */
  withoutGame: string[]
  /**
   * Meshes that the user left out, see `Choice`, in the same spelling. The set that would be built
   * is the first one, and `mod` is its mod. If one is `bare`, its mod has no finished mesh, so
   * nobody sees it in the game.
   */
  left: { mesh: string; sets: string[]; mod: string | null; bare: boolean; part?: Part }[]
  /** Everything that is built, sorted by name, and for which body. */
  pieces: {
    set: string
    mesh: string
    mod: string | null
    body: string
    part?: Part
    /** Only if it has to be built. */
    why?: Why
    /** It has no files for BodySlide, but it was made for the body, so Atrium fits it itself. */
    fitted?: boolean
    /** It only has files for this other body, so Atrium brings it from there to the own one. */
    via?: string
    /** The mesh that it starts from, for a picture, if there is none that is finished. */
    shape?: string
    /** What can be taken off, if there is anything: the name in BodySlide, and one to read. */
    parts?: Record<string, string>
  }[]
  /** Built meshes that are not in the game, since this mod wins. The meshes are in small letters. */
  hidden?: Record<string, string>
  /** Meshes that have none for BodySlide and were not made for the body. Null if that is not known. */
  noFiles: string[] | null
  /** The mods that these kinds of meshes are from, as far as Atrium knows. */
  mods: Record<string, string>
  /** The answers that the profile was built with, such as after somebody copied it. */
  saved: OutfitAnswers | null
  /** When the build before the last one was made, if it can come back. */
  earlier: number | null
  /** What the outfits of all builds take up. */
  bytes: number
  unknownBodies: string[]
  /** Outfits with the name of another one, which BodySlide does not see. */
  twice: string[]
  unreadable: string[]
}
/**
 * What the user chose for a profile: one body for each sex, one preset for each body, and one of
 * the outfits that make the same mesh. `prefer` has rules for all others that come in several
 * versions, such as `physics` or `no-physics`. The meshes in `leave` stay as their mod made them.
 * `off` has outfits and one of their parts that they do not get. Nothing of it is needed.
 */
export type Choice = {
  bodies: string[]
  presets: Record<string, string>
  sets?: string[]
  prefer?: string[]
  leave?: string[]
  off?: [set: string, part: string][]
}
/** A preset is sent as `3BA=Mine`. */
export type OutfitAnswers = Omit<Choice, 'presets'> & { presets: string[] }
