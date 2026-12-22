export type Row = { variantId: string; enabled: boolean }
export type Profile = { id: string; name: string; revision: number; rows: Row[] }
export type Variant = {
  id: string
  modId: string
  name: string
  author: string
  version: string
  category: string
}
export type Workspace = {
  profiles: Profile[]
  selectedId: string | null
  variants: Variant[]
  compact: boolean
}
export type Target = Pick<Profile, 'id' | 'revision'>
export type Action =
  | { type: 'load' }
  | { type: 'select'; id: string }
  | { type: 'create'; name: string; source?: Target }
  | { type: 'rename'; target: Target; name: string }
  | { type: 'delete'; target: Target }
  | { type: 'save'; target: Target; rows: Row[] }
  | { type: 'compact'; value: boolean }
export type Dispatch = (action: Action) => Promise<Workspace>
