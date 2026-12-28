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
export type LogsApi = {
  page: (query: LogQuery) => Promise<LogPage>
  /** Calls back with the ID of every new line. */
  added: (cb: (id: number) => void) => Promise<() => void>
}
