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
  } | null
}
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
export type Offer = { token: number; filename: string; bytes: number }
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
export type LibraryApi = {
  choose: () => Promise<Offer[]>
  drop: (cb: (payload: DropResult) => void) => Promise<() => void>
  progress: (cb: (update: { token: number; progress: Progress }) => void) => Promise<() => void>
  importZip: (
    token: number,
    details: import('./features/ImportFields').Metadata,
  ) => Promise<{ variantId: string; alreadyImported: boolean; repaired: boolean }>
  cancel: (token: number) => Promise<void>
  files: (id: string) => Promise<LibraryFile[]>
  remove: (id: string) => Promise<void>
  open: (id: string) => Promise<void>
}
