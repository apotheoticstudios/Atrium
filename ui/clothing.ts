import type { People, Person, TagNames } from './people'

/** A type of clothes: its category, then `skimpy` if it is that, then the subtype, as in `robes`,
 * `robes/mage` or `light/skimpy/elven`. `skimpy` alone is all skimpy ones. */
export type Kind = string
/** All types that there are. */
export type ClothingTypes = {
  /** The categories. Those with `top` go on top of the clothes, such as hats. */
  mains: { id: string; name: string; top?: boolean }[]
  /** The subtypes, with the categories that have them, the older one that each is a part of, and
   * who gets it by itself, such as "Only for cooks". */
  styles: { id: string; name: string; of: string[]; in?: string; for?: string }[]
  /** What people can be. */
  tags?: TagNames
}
/** The first rule that is about somebody counts. */
export type ClothingRule = {
  name: string
  /** Rules that only name people come before all others. */
  who: { groups?: string[]; npcs?: string[]; tags?: string[] }
  except?: { groups?: string[] }
  /** `*` is all mods with clothes that nobody wears yet. */
  mods: string[]
  /** The first of these that the mods have. Without any, the type that a person wears now. */
  kinds: Kind[]
  /** Exactly these, by their IDs. Each person always gets the same one. Then the other two are empty. */
  outfits?: string[]
  /** All guards of one hold wear the same, or all soldiers of one army. */
  uniform?: boolean
}
/** What the user chose for a profile. */
export type ClothingRules = {
  rules: ClothingRule[]
  /** What a mod, or one thing by its ID, is if the user knows better. Null is for nobody. */
  clothes: Record<string, Kind | null>
  /** Mods that count like those that nobody wears yet, although somebody does. */
  also?: string[]
  /** Only clothes that cover more of the body than they leave bare. */
  covered?: boolean
  /** Merchants sell what people wear. */
  sold?: boolean
  /** For everybody whom no rule is about. */
  general?: General
  /** How often the user wanted something else for one person, by the ID. */
  turns?: Record<string, number>
}
/** What the sliders say: how many of 100, by type. The types for the body are 100 at most. */
export type General = {
  women: Record<Kind, number>
  men: Record<Kind, number>
  /** All others get new clothes of the type that they wear now. */
  others: boolean
  /** The groups and towns that keep their clothes. */
  keeps?: string[]
}
/** How many people a slider is about, and how many have each type because of it. */
export type Share = {
  people: number
  all: number
  types: Record<Kind, number>
  others: number
  /** What all of `people` have on in the end. */
  wear: Record<Kind, number>
  /** How many people of a race can wear nothing that the mods have for the body. */
  nothing?: Record<string, number>
  /** How many keep a type of clothes because the mods have none of it for them. */
  lacks?: Record<Kind, number>
  /** The types that fewer people get than the user wants: for whom the mods have none, like
   * "farmers", and what those wear. */
  short?: Record<Kind, { who: Record<string, number>; now: Record<Kind, number> }>
}
export type ClothingMod = {
  /** Its plugin. */
  name: string
  /** What it is called in Atrium. Nothing if it came from somewhere else. */
  title?: string
  /** It is one of the files of Skyrim. */
  game: boolean
  /** How many people wear something of it without these rules. */
  worn: number
  /** Somebody who may be a child, or is very small, wears something of it, so nobody else gets it. */
  not_for_adults?: boolean
  /** What it has of each type, also gloves and hats. */
  clothes: Record<Kind, Garment[]>
  /** Why others have no type. Nobody gets these by themselves. */
  unsorted: Record<string, Garment[]>
  /** Of the game itself: how many of each type the sliders in General can give. */
  common?: Record<Kind, number>
  /** What is made for creatures. Nobody gets it by itself. */
  creatures?: Garment[]
  /** How many things are no clothes, such as bodies, hair and what mods need for their work. */
  left_out: number
  /** Nobody can get its clothes, because of special letters in its file name. */
  unreadable?: boolean
}
/** An outfit or a piece. `clothingPictures` draws it. */
export type Garment = {
  id: string
  name: string
  /** Where a piece is worn. An outfit has none. */
  place?: string
  /** Whom it is made for. Nobody else gets it by itself. */
  for?: string
}
export type Worn = Garment & { pieces?: string[] }
/** Clothes from the front in their colours on a clear background, without anybody in them. */
export type ClothingPicture = {
  id: string
  /** For `src` of an image. Both are the same if men and women wear the same. */
  men: string | null
  women: string | null
  /** Why there is none, or only one of them. What is no clothing at all never has any. */
  why: string | null
}
/** The same in 3D. The numbers are packed as base64, with the lowest byte first. */
export type ClothingModel =
  | {
      shapes: {
        /** Three for each point, as 32 bits with a fraction. */
        points: string
        /** Where the surface looks at each point, or empty. */
        normals: string
        /** Two for each point: its place on the texture, or empty. */
        places: string
        /** Three points each, as 16 bits. */
        triangles: string
        /** Which one of `textures`. */
        texture: number | null
        /** What is not more solid than this, of 255, is a hole. */
        hole: number | null
      }[]
      /** Each for `src` of an image. */
      textures: string[]
    }
  | { why: string }
/** Somebody a rule is about. */
export type ClothingPerson = Person & {
  rule: string
  /** The first group that they are in. */
  group?: string | null
  /** Where they live, if a rule for that is about them. */
  town?: string | null
}
export type ClothingAdult = Person & {
  group?: string | null
  town?: string | null
  /** The outfit that they wear without these rules. */
  wears?: string | null
  /** The game makes others from this one, and nobody meets it. */
  placeholder?: boolean
}
/** The mod in the library that has a plugin that is missing. It is null if none has it, and `on` is
 * null if the mod is not in this profile. */
export type FoundMod = { name: string; on: boolean | null } | null
/** What the program for clothing says about the deployed profile. */
export type Clothing = {
  /** What is deployed is not what the rules give now. */
  needed: boolean
  /** The mod is there that dresses people in the game. */
  distributor: boolean
  /** Whether SkyPatcher is there, which fills the shops. */
  patcher?: boolean
  /** Rules that dress everybody. */
  everyone: ClothingRule[]
  /** Those who live in a town and its hold, without its guards and so on, and the rule for them. */
  towns?: { npcs: number; rule: ClothingRule }[]
  types: ClothingTypes
  /** In the same order. Whoever is in several is in the first one. */
  groups: {
    name: string
    npcs: number
    /** What `for` of a garment calls them. */
    own?: string[]
    /** What most of them wear now. */
    wears?: Kind
  }[]
  mods: ClothingMod[]
  /** Files of mods that dress nobody, because the clothes in them are not there. `needs` are the
   * plugins with these, if the file says it. `title` is the mod that the file is from. */
  idle?: {
    name: string
    title?: string
    needs: string[]
    found?: FoundMod[]
  }[]
  /** All adults, also those whom no rule is about. */
  npcs: ClothingAdult[]
  /** Null without rules. */
  plan: {
    problems: string[]
    /** Plugins that the rules name and that are not active, with the names of those rules. */
    gone?: { needs: string[]; rules: string[]; found?: FoundMod[] }[]
    /** `pieces` is there if the program made the outfit. A picture of it is one of them all, with
     * a `|` in between, and else one of its `id`. The game makes several people of one bandit, and
     * some of them wear one of `or` instead. `keeps` are shields and weapons of the old clothes. */
    /** Somebody with an outfit and a hat is there twice. The hat is a "piece". */
    npcs: (ClothingPerson & {
      what?: string
      gets: Worn
      or?: Worn[]
      keeps?: Garment[]
      /** The lines of other mods that may win. */
      unless?: string[]
      /** The rule has something else for this one too. */
      more?: boolean
    })[]
    not: (ClothingPerson & { why: string })[]
    /** How many of a group are in neither list although they change, because the game makes them
     * from others who are there. */
    as_picked?: Record<string, number>
    /** Clothes that stay away because of `covered`, and on whom they cover too little. If `clothes`
     * says what one of them is, by its ID, it comes back. */
    bare?: (Garment & { men: boolean; women: boolean })[]
    general?: { women: Share; men: Share }
    /** How many shops sell some of it because of `sold`. */
    shops?: number
    /** Each piece of what somebody gets, by its ID. The game picks some of a list. */
    looks?: Record<string, Garment[]>
    /** Who gets something else than from the files in the game, by the ID, and the outfit that they
     * had from those. Nothing if there are no such files. */
    changes?: Record<string, string | null> | null
  } | null
  /** The rules that the clothing in the profile was made with. */
  saved: ClothingRules | null
  people: People
  /** Where "Undo changes" takes these back to, if they changed since then. */
  people_before?: People | null
  /** The lists that were saved before, the newest first, and when that was. */
  earlier?: { at: number; rules: ClothingRules }[]
}
