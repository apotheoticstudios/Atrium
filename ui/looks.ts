import type { Person } from './people'

export type Sex = 'female' | 'male'
/** In these three lists `*` is all that fit. In `presets`, `*women` and `*men` are all for them. */
export type LooksRule = {
  name: string
  /** Groups by their names, or single people by all their IDs. */
  who: { groups?: string[]; npcs?: string[] }
  /** Who is not meant, although `who` fits. */
  except?: { groups?: string[] }
  /** Shapes of the body, by the names of their presets for BodySlide. */
  presets: string[]
  skins: string[]
  paints: string[]
  /** How many of 100 people get a paint. */
  chance: number
  /** They stay as they are, and nothing else is in the rule. */
  stay?: boolean
}
/** What the user chose for a profile. The first rule that is about somebody counts. */
export type LooksRules = {
  /** Whoever gets nothing by a rule gets a shape and a skin that fit. */
  everybody: boolean
  rules: LooksRule[]
  /** The shape of the own character. */
  player: string | null
  /** Adults are up to 4 percent smaller or taller, always the same for each of them. */
  heights?: boolean
  /** By their names, what nobody gets by chance: not with `everybody`, and not by `*`. A rule that
   * names one still gives it. */
  without?: { presets?: string[]; skins?: string[]; paints?: string[] }
}
/** A tattoo on a plain ground, never on a body. */
export type TattooPicture = {
  texture: string
  /** For `src` of an image. */
  file: string | null
  /** Why there is none. */
  why: string | null
}
/** What the looks did when Skyrim ran last. */
export type LooksPlayed = {
  /** When that was. */
  at: number
  /** How many different people came near and had a look. */
  people: number
  /** Up to three of them. */
  such_as: string[]
  /** What the user can repair, in words for the window. */
  problems: string[]
  /** What is so on purpose. */
  notes: string[]
}

/** What the program for looks says about the deployed profile. */
export type Looks = {
  /** What is deployed is not what the rules give now. */
  needed: boolean
  /** In the order in which their rules have to stand. */
  groups: { name: string; npcs: number; women?: number; men?: number }[]
  /** Those that do not fit are for another body, going by their names. `size` is how much more room
   * the body takes with this shape than as it is built now, in percent, or less if below zero.
   * `plain` is the body without any shape, such as "Zeroed Sliders". Nobody gets it by chance. */
  presets: {
    name: string
    sex: Sex
    fits: boolean
    mod?: string
    size?: number
    plain?: boolean
  }[]
  /** `now` is the one that everybody has without a list. */
  skins: {
    name: string
    sexes: Sex[]
    fits: boolean
    mod?: string
    now?: boolean
    /** Of the face, such as `#c49a80`. */
    colour?: string
  }[]
  /** `sexes` and `fits` go by the names. Without them a tattoo is for all. `texture` is for its
   * picture. */
  paints: {
    name: string
    places: string[]
    mod?: string
    sexes?: Sex[]
    fits?: boolean
    texture?: string
  }[]
  /** Why nobody gets a tattoo in this game, whatever the rules say. */
  no_paints?: string
  /** Null without rules. */
  plan: {
    /** How many people get something of each rule. */
    rules: { name: string; shapes: number; skins: number; paints: number }[]
    /** Mods without which the rules do nothing. */
    needs: string[]
    problems: {
      title: string
      lines: string[]
      /** The tool that can repair it, and the place in it. */
      open?: { kind: 'outfits' | 'settings' | 'clothing'; at?: string }
    }[]
    notes: string[]
    /** All who are surely adults. */
    npcs: (Person & {
      shape: string | null
      skin: string | null
      paints: string[]
      /** From where it is, or why there is none. */
      shape_by: string
      skin_by: string
      /** The first group that they are in. */
      group?: string | null
    })[]
  } | null
  /** The rules that the looks in the profile were made with. */
  saved: LooksRules | null
  /** Which NPCs stay as they are, by their IDs, and whether the rules are also about followers. */
  people: { never: string[]; followers: boolean }
}
