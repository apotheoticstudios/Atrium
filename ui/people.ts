/** Somebody in a list of who gets what. */
export type Person = {
  id: string
  /** Of the same person, for a battle and so on. */
  other_records: string[]
  name: string
  /** Nothing if the game decides it, as for many bandits, or if it does not matter. */
  woman?: boolean | null
  /** What they are, such as `cook`, the work first. */
  tags?: string[]
}

/** One thing that is known about somebody, and why, to go on after their name. */
export type Tag = { id: string; why: string }
/** The main work comes first. There is none if nothing says it. `being` is for those who are not like
 * other people, such as ghosts. */
export type Tags = {
  work: Tag[]
  being?: Tag
  role?: Tag[]
  standing: Tag
  place?: Tag[]
  origin?: Tag
  fights?: Tag
  old?: Tag
}
/** All tags that there are, with what people who have them are called, such as "Cooks". */
export type TagNames = Partial<
  Record<
    'work' | 'being' | 'role' | 'standing' | 'place' | 'origin' | 'fights' | 'age',
    [id: string, name: string][]
  >
>
/** What the user knows better about somebody. Without a word it is as the program finds. */
export type Said = { work?: string; standing?: string }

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
    tags?: Tags
    /** To choose others. */
    all_tags?: TagNames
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

/** Which NPCs stay as they are, by their IDs, whether the rules are also about followers, and what
 * the user says that somebody is, by the IDs as well. */
export type People = { never: string[]; followers: boolean; tags?: Record<string, Said> }
