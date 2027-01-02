import type { People, Person, TagNames } from './people'

export type Sex = 'female' | 'male'
/** The three lists of looks, as the rules call them. */
export type Bag = 'presets' | 'skins' | 'paints'
/** How many of 100 get each type, by the ID of the type. What has no number shares the rest. */
export type LooksShares = Partial<Record<Bag, Record<string, number>>>
/** What the user knows better. `for` is a race, a group or a person, or nothing for everyone. */
export type LookTags = { kind?: string; for?: string; sex?: Sex | 'both' }
/** In these three lists `*` is all that fit, and a type can stand behind it: `*` and then `/athletic`. In
 * `presets`, `*women` and `*men` are all for them, and `*women/athletic` too. */
export type LooksRule = {
  name: string
  /** Groups by their names, people who are something, or single people by all their IDs. */
  who: { groups?: string[]; npcs?: string[]; tags?: string[] }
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
  /** By how many percent adults are smaller or taller at most, always the same for each of them. Older
   * lists have `true`, which is 4. */
  heights?: number | boolean
  /** By their names, what nobody gets by chance: not with `everybody`, and not by `*`. A rule that
   * names one still gives it. */
  without?: Partial<Record<Bag, string[]>>
  /** For those who get a look by `everybody`. Tattoos without a number are for nobody. */
  shares?: {
    /** Ready numbers for shapes, in place of those in `presets`. They go by the shapes that there are, so
     * they still fit when the mods change. */
    start?: 'natural' | 'bold'
    women?: LooksShares
    men?: LooksShares
  }
  /** Old people get a shape by chance too. */
  old?: boolean
  /** If not `false`, looks by chance go by what people are, such as more athletic guards. */
  work?: boolean
  /** By the ID, who shall have another look than the one by chance, and how often that was pressed. */
  again?: Record<string, number>
  /** By the name of a look, or by the file that a mod has them in. */
  types?: Partial<Record<Bag | 'files', Record<string, LookTags>>>
}
/** What the program knows about each shape, skin and tattoo. */
export type Tagged = {
  /** Its type, such as `tattoos/back/dragons`. */
  kind: string
  /** What decided it, such as "its name". */
  by?: string[]
  /** What says for whom a tattoo is, such as "its mod". Nothing if nothing does. */
  sexes_by?: string
  /** What else it is, such as `small`. */
  tags?: string[]
  /** The race, the group or the person who gets it, and nobody else by chance. */
  made_for?: string
  /** Why nobody should have it, such as "is only for tests". */
  out?: string
  /** Where it is in Data. */
  file?: string
  mod?: string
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
  /** The last of them with different names, with what they had. The last one comes first. */
  met?: { name: string; look: string }[]
  /** For clothes: whoever came near, the last one first. It can name children. */
  near?: string[]
  /** What the user can repair, in words for the window. */
  problems: string[]
  /** What is so on purpose. */
  notes: string[]
  /** Who had nothing on, by the file for SPID that gave them an empty outfit. It can name children. */
  naked?: { file?: string; names: string[] }[]
  /** Who kept their clothes, because an outfit is not made for their race. The same goes for these. */
  refused?: string[]
}

/** Around a part of a body at one height, in thousandths of how tall it is: how high it is, its middle from left to
 * right and from back to front, and how far it goes from there to each side. */
export type Ring = [up: number, x: number, y: number, ...sides: number[]]
/** Each from the top. The other leg and arm are the same. */
export type Form = [trunk: Ring[], leg: Ring[], arm: Ring[]]

/** What a shape looks like on the installed body, in plain underwear. Nothing of it if the shape is for another one.
 * The program for looks describes both, and `form` is there instead if it cannot cover that body. */
export type Shown = { picture?: string; model?: [string, string, string]; form?: Form }

/** What the program for looks says about the deployed profile. */
export type Looks = {
  /** What is deployed is not what the rules give now. */
  needed: boolean
  /** In the order in which their rules have to stand. */
  /** Those with `is_race` stand last. Their people can be in one of the others too, which comes first. */
  groups: { name: string; npcs: number; women?: number; men?: number; is_race?: boolean }[]
  /** Those that do not fit are for another body, going by their names. `size` is how much more room
   * the body takes with this shape than as it is built now, in percent, or less if below zero. Only
   * those with one can have a figure. */
  presets: (Tagged & { name: string; sex: Sex; fits: boolean; size?: number })[]
  /** `now` is the one that everybody has without a list. */
  skins: (Tagged & {
    name: string
    sexes: Sex[]
    fits: boolean
    now?: boolean
    /** Of the face, such as `#c49a80`. */
    colour?: string
    /** Of all its files. The graphics card needs about as much. */
    megabytes?: number
  })[]
  /** `fits` goes by the names. Without `sexes` a tattoo is for all. `texture` is for its picture. `label` is the name without the marks of its pack. */
  paints: (Tagged & {
    name: string
    label?: string
    places: string[]
    sexes?: Sex[]
    fits?: boolean
    texture?: string
  })[]
  /** All types that there are, in the order of a page. */
  kinds: Record<Bag, string[]> & {
    /** What the user reads for each part of a type. */
    names: Record<string, string>
    /** For whom something can be made, apart from single people. */
    made_for: string[]
    /** What people can be. */
    tags?: TagNames
    /** Who has tattoos of some types most often, which counts if nothing else says for whom one is. */
    usual?: Record<string, Sex>
  }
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
      /** The looks work without it too. */
      is_hint?: boolean
    }[]
    notes: string[]
    /** All who are surely adults. */
    npcs: (Person & {
      shape: string | null
      /** The group that goes by their race. */
      race?: string
      /** They can follow the player. */
      follows?: boolean
      /** From 0 for somebody slim to 100 for somebody heavy. */
      weight?: number
      /** If the game chooses one of several shapes: one of them, as often as in the game. */
      example?: string
      /** Chance decided something of it for this one person, so there is another look for them. */
      is_rolled?: boolean
      skin: string | null
      paints: string[]
      /** From where it is, or why there is none. */
      shape_by: string
      skin_by: string
      /** The first group that they are in. */
      group?: string | null
    })[]
  } | null
  /** The same people without rules, as long as there is no plan. */
  adults?: NonNullable<Looks['plan']>['npcs']
  /** The rules that the looks in the profile were made with. */
  saved: LooksRules | null
  people: People
  /** Where "Undo changes" takes these back to, if they changed since then. */
  people_before?: People | null
  /** What was saved before, the newest first. */
  earlier?: { at: number; rules: LooksRules }[]
}
