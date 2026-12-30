import { compare } from './List'
import { allKinds, kindOf } from './pairs'

/** A kind of file or a folder, with everything below it. */
export type Branch<T> = {
  /** The path in lower case, as two spellings are one folder. */
  key: string
  name: string
  path: string
  /** Stands for its kind. */
  kind: boolean
  /** Only a line above the folders of its kind. It starts open, and folders start closed. */
  head: boolean
  /** How many folders it is in, below its kind. */
  deep: number
  folders: Branch<T>[]
  /** The files right in it. */
  files: T[]
  /** The files at every level below it. */
  all: T[]
}
/** Which of them are open: all folders or none, apart from the ones that were turned. */
export type Ways = { all: boolean; turned: Set<string> }
export type Line<T> = {
  key: string
  level: number
  /** The line of the folder that it is in, or -1. */
  parent: number
  /** The folder that this line is, or that its file is in. */
  branch: Branch<T>
  file?: T
}

type Growing<T> = Pick<Branch<T>, 'key' | 'name' | 'path' | 'files' | 'all'> & {
  folders: Map<string, Growing<T>>
}

/** The files by kind, and in there by folder. Files keep their order inside a folder. */
export function treeOf<T>(
  items: T[],
  pathOf: (item: T) => string,
  /** Kinds and folders with one of these come before the others. */
  first: (item: T) => boolean,
): Branch<T>[] {
  const kinds = new Map<string, Growing<T>>()
  function into(
    folders: typeof kinds,
    id: string,
    more: Pick<Growing<T>, 'key' | 'name' | 'path'>,
  ) {
    let found = folders.get(id)
    if (!found) folders.set(id, (found = { ...more, folders: new Map(), files: [], all: [] }))
    return found
  }
  for (const item of items) {
    const kind = kindOf(pathOf(item))
    const parts = pathOf(item).split('/').slice(0, -1)
    // The kind already says what the first folder would.
    let path = kind === 'Other' ? '' : (parts.shift() ?? '')
    let at = into(kinds, kind, { key: kind, name: kind, path })
    at.all.push(item)
    for (const name of parts) {
      path += (path && '/') + name
      at = into(at.folders, name.toLowerCase(), { key: path.toLowerCase(), name, path })
      at.all.push(item)
    }
    at.files.push(item)
  }

  const early = new Set<Branch<T>>()
  const order = (a: Branch<T>, b: Branch<T>) =>
    Number(early.has(b)) - Number(early.has(a)) || compare(a.key, b.key)
  function branch(from: Growing<T>, more: Partial<Branch<T>>) {
    const plain = { kind: false, head: false, deep: 0 }
    const own: Branch<T> = { ...plain, ...from, folders: [], ...more }
    own.folders.sort(order)
    if (own.all.some(first)) early.add(own)
    return own
  }
  function folder(from: Growing<T>, deep: number, name = from.name): Branch<T> {
    const inside = [...from.folders.values()]
    // Nobody has to open a folder that only has another one in it.
    if (!from.files.length && inside.length === 1)
      return folder(inside[0], deep, name + '/' + inside[0].name)
    return branch(from, { name, deep, folders: inside.map((next) => folder(next, deep + 1)) })
  }
  const all = allKinds.flatMap((name) => {
    const from = kinds.get(name)
    if (!from) return []
    const folders = [...from.folders.values()].map((next) => folder(next, 0))
    // Its own files. No path is like this key, which is there once for each kind.
    const rest = { key: './' + name, all: from.files }
    if (!folders.length) return branch(from, { ...rest, kind: true })
    if (from.files.length) folders.push(branch(from, { ...rest, name: 'Not in a folder' }))
    return branch(from, { kind: true, head: true, folders, files: [] })
  })
  return all.sort((a, b) => Number(early.has(b)) - Number(early.has(a)))
}

export const isOpen = <T>({ head, key }: Branch<T>, { all, turned }: Ways) =>
  (head || all) !== turned.has(key)
export const allOpen = <T>(tree: Branch<T>[], ways: Ways): boolean =>
  tree.every((branch) => isOpen(branch, ways) && allOpen(branch.folders, ways))

/** The lines to show, from top to bottom. */
export function linesOf<T>(tree: Branch<T>[], ways: Ways, keyOf: (file: T) => string): Line<T>[] {
  const lines: Line<T>[] = []
  function add(branch: Branch<T>, level: number, parent: number) {
    const at = lines.push({ key: branch.key, level, parent, branch }) - 1
    if (!isOpen(branch, ways)) return
    for (const folder of branch.folders) add(folder, level + 1, at)
    for (const file of branch.files)
      lines.push({ key: 'file ' + keyOf(file), level: level + 1, parent: at, branch, file })
  }
  for (const branch of tree) add(branch, 1, -1)
  return lines
}
