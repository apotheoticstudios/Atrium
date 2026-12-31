export type Row = { variantId: string; enabled: boolean }
export type Rule = { before: string; after: string }
export type Policy = { rules: Rule[]; overrides: Record<string, string> }
export type Profile = { id: string; name: string; revision: number; rows: Row[]; policy: Policy }
export type Variant = {
  id: string
  modId: string
  name: string
  author: string
  version: string
  category: string
  archive: {
    filename: string
    bytes: number
    expandedBytes: number
    fileCount: number
    digest: string
    /** What was chosen in its installer, if it has one. */
    choices?: Choice[] | null
    /** Older imports only say it in their file name. Without a file, only the page is known. */
    nexus: { modId: number; fileId: number | null } | null
  } | null
  /** The page of another site that it came from. */
  page?: string
}
/** A file on Nexus Mods, by the numbers that it has there. */
export type NexusSource = { modId: number; fileId: number }
export type Workspace = {
  profiles: Profile[]
  selectedId: string | null
  variants: Variant[]
  compact: boolean
  bookmarks: Bookmark[]
}
export type Target = Pick<Profile, 'id' | 'revision'>
export type Action =
  | { type: 'load' }
  | { type: 'bookmark'; title: string; url: string }
  | { type: 'unbookmark'; id: string }
  | { type: 'select'; id: string }
  | { type: 'create'; name: string; source?: Target }
  | { type: 'rename'; target: Target; name: string }
  | { type: 'delete'; target: Target }
  | { type: 'save'; target: Target; rows: Row[]; policy?: Policy }
  | { type: 'compact'; value: boolean }
export type Dispatch = (action: Action) => Promise<Workspace>

export type Bookmark = { id: string; title: string; url: string }
export type Metadata = Pick<Variant, 'name' | 'version' | 'author' | 'category'>
export type Offer = {
  token: number
  filename: string
  bytes: number
  /** What a download says about itself. */
  details?: Partial<Metadata> | null
  /** What Nexus Mods says about it, if it was downloaded from there. */
  about?: Partial<Metadata>
  nexus?: NexusSource
  /** The ID of its download, if it came through the window of a site. */
  site?: string
  /** The mod in the library that it is a version of, by its `modId`. */
  as?: string
  /** It goes into the open profile even if that does not have the mod yet. */
  add?: boolean
  /** The library's own copy, to install it again with other choices. */
  stored?: boolean
  /** What was chosen in its installer the last time. */
  choices?: Choice[] | null
}
export type Progress = {
  stage: string
  done: number
  /** 0 if unknown. */
  total: number
  /** Whether cancelling still works. */
  cancellable: boolean
}
export type LibraryFile = { path: string; bytes: number; digest: string }
export type DropResult = { Ok: Offer[] } | { Err: { message: string } }
/** An option that is on, by its page and group. */
export type Choice = { step: number; group: number; options: number[] }
export type InstallerOption = {
  name: string
  description: string
  /** The key to ask for its picture with. */
  image: string | null
  kind: 'required' | 'recommended' | 'optional' | 'couldBeUsable' | 'notUsable'
  on: boolean
  /** The installer decides about it. */
  locked: boolean
  /** Mods of the profile that it goes with, and files that it needs and the profile lacks. */
  fits: string[]
  lacks: string[]
}
export type InstallerGroup = {
  name: string
  kind: 'atLeastOne' | 'atMostOne' | 'exactlyOne' | 'all' | 'any'
  complete: boolean
  options: InstallerOption[]
}
export type Wizard = {
  name: string
  image: string | null
  /** What the mod asks for and the profile does not have. */
  unmet: string | null
  pages: { step: number; name: string; groups: InstallerGroup[] }[]
  /** Whether an import would accept the choices. */
  ready: boolean
  files: number
  bytes: number
  /** Files that the installer names but the ZIP does not have. */
  missing: string[]
}
export type LibraryApi = {
  choose: () => Promise<Offer[]>
  drop: (cb: (payload: DropResult) => void) => Promise<() => void>
  progress: (cb: (update: { token: number; progress: Progress }) => void) => Promise<() => void>
  /** Unpacks an archive before its import. Several can do this at once. */
  prepare: (token: number) => Promise<void>
  importZip: (
    token: number,
    details: Metadata,
    /** What to take from an open installer. Without it, everything is imported. */
    choices: Choice[] | null,
    nexus?: NexusSource,
  ) => Promise<{
    variantId: string
    alreadyImported: boolean
    repaired: boolean
    /** What to know about it before it is used. The pages of an installer say the same. */
    notes: string[]
  }>
  /** The pages of the installer of a ZIP, or null if it has none. It can ask about the profile. */
  installer: (token: number, target: Target | null) => Promise<Wizard | null>
  pages: (token: number, choices: Choice[]) => Promise<Wizard>
  image: (token: number, image: string) => Promise<ArrayBuffer>
  /** Ends the reading of pictures once the pages are gone. */
  closeInstaller: (token: number) => Promise<void>
  cancel: (token: number) => Promise<void>
  files: (id: string) => Promise<LibraryFile[]>
  remove: (id: string) => Promise<void>
  /** Opens a saved link in the browser. */
  open: (id: string) => Promise<void>
  /** Offers the ZIP that the library kept of a version. */
  reinstall: (id: string) => Promise<Offer>
}
