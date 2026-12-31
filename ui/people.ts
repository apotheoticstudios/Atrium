/** Somebody in a list of who gets what. */
export type Person = {
  id: string
  /** Of the same person, for a battle and so on. */
  other_records: string[]
  name: string
  /** Nothing if the game decides it, as for many bandits, or if it does not matter. */
  woman?: boolean | null
}

/** Something that gives clothes to somebody. */
export type Reason = {
  gives: { id?: string; name: string }
  /** The file and the line, or the NPC itself. */
  place: string
  sure: boolean
  /** Of 100. Nothing if it is not only up to chance. */
  chance?: number
}

/** What is saved about one adult. */
export type Card = {
  clothes: {
    /** The first one that is sure counts. Those before it win in some games or places. */
    day: Reason[]
    /** The same for the night. Empty if no mod gives something for it. */
    night: Reason[]
    /** All of these add up. */
    pieces: Reason[]
  } | null
  /** Null without a list. */
  look: {
    shape: string | null
    shape_by: string
    skin: string | null
    skin_by: string
    paints: string[]
  } | null
}

/** Which NPCs stay as they are, by their IDs, and whether the rules are also about followers. */
export type People = { never: string[]; followers: boolean }
