export type Kind = 'strong' | 'heavy' | 'light' | 'robes' | 'fine' | 'simple'
/** The first rule that is about somebody counts. */
export type ClothingRule = {
  name: string
  who: { groups: string[] }
  /** `*` is all mods with clothes that nobody wears yet. */
  mods: string[]
  /** The first of these that the mods have. Without any, the kind that a person wears now. */
  kinds: Kind[]
}
/** What the user chose for a profile. */
export type ClothingRules = {
  rules: ClothingRule[]
  /** What the clothes of a mod are if the user knows better. Null is for nobody. */
  clothes: Record<string, Kind | null>
}
export type ClothingMod = {
  name: string
  /** It is one of the files of Skyrim. */
  game: boolean
  /** How many people wear something of it without these rules. */
  worn: number
  /** How many clothes it has of each kind. */
  kinds: Partial<Record<Kind, number>>
  /** Why other clothes are of no kind, and how many. Nobody gets these. */
  unsure: Record<string, number>
}
/** What the program for clothing says about the deployed profile. */
export type Clothing = {
  /** What is deployed is not what the rules give now. */
  needed: boolean
  /** The mod is there that dresses people in the game. */
  distributor: boolean
  /** Rules that dress everybody. */
  everyone: ClothingRule[]
  groups: { name: string; npcs: number }[]
  mods: ClothingMod[]
  /** Null without rules. */
  plan: {
    problems: string[]
    npcs: { name: string; rule: string; gets: { name: string } }[]
    not: { name: string; rule: string; why: string }[]
  } | null
  /** The rules that the clothing in the profile was made with. */
  saved: ClothingRules | null
}
