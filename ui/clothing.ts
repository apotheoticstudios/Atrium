import type { Person } from './people'

export type Kind = 'strong' | 'heavy' | 'light' | 'robes' | 'fine' | 'simple'
/** The first rule that is about somebody counts. */
export type ClothingRule = {
  name: string
  /** Rules that only name people come before all others. */
  who: { groups?: string[]; npcs?: string[] }
  /** `*` is all mods with clothes that nobody wears yet. */
  mods: string[]
  /** The first of these that the mods have. Without any, the kind that a person wears now. */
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
  /** Only clothes that cover more of the body than they leave bare. */
  covered?: boolean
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
  /** How many clothes it has of each kind. */
  kinds: Partial<Record<Kind, number>>
  /** Why other clothes are of no kind, and how many. Nobody gets these. */
  unsure: Record<string, number>
  /** The same as `kinds` and `unsure`, one by one. An older program does not say them. */
  clothes?: Partial<Record<Kind, Garment[]>>
  unsorted?: Record<string, Garment[]>
  /** Cloaks, capes and scarves. In `outfits` of a rule they go over the others there, and alone
   * over what people have on now. Nobody gets one by itself. */
  cloaks?: Garment[]
}
/** An outfit or a piece. `clothingPictures` draws it. */
export type Garment = { id: string; name: string }
export type Worn = Garment & { pieces?: string[] }
/** Clothes from the front in their colours on a clear background, without anybody in them. */
export type ClothingPicture = {
  id: string
  /** For `src` of an image. Both are the same if men and women wear the same. */
  men: string | null
  women: string | null
  /** Why there is none, or only one of them. Underwear and swimwear never have any. */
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
}
/** What the program for clothing says about the deployed profile. */
export type Clothing = {
  /** What is deployed is not what the rules give now. */
  needed: boolean
  /** The mod is there that dresses people in the game. */
  distributor: boolean
  /** Rules that dress everybody. */
  everyone: ClothingRule[]
  /** In the same order. Whoever is in several is in the first one. */
  groups: { name: string; npcs: number }[]
  mods: ClothingMod[]
  /** Null without rules. */
  plan: {
    problems: string[]
    /** `pieces` is there if the program made the outfit. A picture of it is one of them all, with
     * a `|` in between, and else one of its `id`. The game makes several people of one bandit, and
     * some of them wear one of `or` instead. `keeps` are shields and weapons of the old clothes. */
    npcs: (ClothingPerson & { gets: Worn; or?: Worn[]; keeps?: Garment[] })[]
    not: (ClothingPerson & { why: string })[]
    /** How many of a group are in neither list although they change, because the game makes them
     * from others who are there. */
    as_picked?: Record<string, number>
    /** Clothes that stay away because of `covered`, and on whom they cover too little. If `clothes`
     * says what one of them is, by its ID, it comes back. */
    bare?: (Garment & { men: boolean; women: boolean })[]
  } | null
  /** The rules that the clothing in the profile was made with. */
  saved: ClothingRules | null
  /** Which NPCs stay as they are, by their IDs, and whether the rules are also about followers. */
  people: { never: string[]; followers: boolean }
}
