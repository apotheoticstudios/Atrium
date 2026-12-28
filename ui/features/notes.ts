import { useCallback, useEffect, useState } from 'react'
import type { Desk, ModDetails, ModEdit } from '../requests'

/** What a mod can be marked as. The library keeps the word. */
export const marks = ['Keep', 'Testing', 'To do', 'Problem']
export type Notes = Record<string, ModDetails>
const nothing: Notes = {}

/** Notes and marks by mod, for all profiles. */
export function useNotes(desk: Desk | undefined, mods: number) {
  const [notes, setNotes] = useState(nothing)
  const load = useCallback(async () => setNotes(await desk!.ask('modDetails')), [desk])
  useEffect(() => {
    // The lists work without them.
    if (desk && mods) load().catch(() => {})
  }, [desk, mods, load])
  const edit = useCallback(
    async (edit: ModEdit) => {
      await desk!.ask('editMods', { edit })
      await load()
    },
    [desk, load],
  )
  return { notes, edit }
}
