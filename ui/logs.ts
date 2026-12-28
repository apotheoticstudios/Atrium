export type Level = 'info' | 'warning' | 'error'
export const sources = ['Atrium', 'Library', 'Profiles', 'Deploy', 'Tools'] as const
export type Source = (typeof sources)[number]
export type LogEntry = {
  id: number
  /** Milliseconds since 1970 */
  time: number
  level: Level
  source: Source
  message: string
  /** Name of the profile at the time */
  profile: string | null
}
export type LogQuery = {
  level?: Level
  source?: Source
  /** Part of a message or of the name of a profile */
  text?: string
  /** `next` of the page before */
  before?: number
}
/** Newest first. `next` is null on the last page. */
export type LogPage = { entries: LogEntry[]; next: number | null }

/** The logs that are files of their own. The first three share the technical log of Atrium. */
export type FileSource = 'atrium' | 'loot' | 'tools' | 'skse' | 'papyrus' | 'crash'
export type FileQuery = {
  sources: FileSource[]
  /** Every level if there is none. */
  levels?: Level[]
  /** Part of a message or of the name of a file */
  search?: string
  /** At most 5,000. */
  limit: number
}
export type FileEntry = {
  time: number
  /** Whether the line has this time itself. If not, it is that of a line before it. */
  exact: boolean
  /** Atrium only writes `debug` while the detailed log is on. */
  level: Level | 'debug'
  source: FileSource
  file: string
  event: number | null
  message: string
}
/** How far each file was read. Only for the same query. */
export type Cursor = Record<string, [number, number]>
export type LogsApi = {
  /** The newest line comes last. With the cursor of the last answer, only what is new. */
  files: (query: FileQuery, after?: Cursor) => Promise<{ entries: FileEntry[]; cursor: Cursor }>
  page: (query: LogQuery) => Promise<LogPage>
  /** Calls back with the ID of every new line. */
  added: (cb: (id: number) => void) => Promise<() => void>
}
