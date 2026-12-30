import { useEffect, useState } from 'react'
import type { Desk } from '../requests'
import type { Progress } from '../types'

/** Follows a request that takes long, of which only one can run. */
export function useTask(desk: Desk | undefined) {
  const [progress, setProgress] = useState<Progress>()
  const [stopping, setStopping] = useState(false)
  useEffect(() => {
    const sub = desk?.progress((next) => setProgress((now) => now && next))
    return () => void sub?.then((stop) => stop())
  }, [desk])
  return {
    progress,
    stopping,
    async run<T>(task: () => Promise<T>) {
      setStopping(false)
      setProgress({ stage: 'Preparing', done: 0, total: 0, cancellable: true })
      try {
        return await task()
      } finally {
        setProgress(undefined)
      }
    },
    /** The task then fails with CANCELLED. */
    stop() {
      setStopping(true)
      desk?.cancel().catch(() => setStopping(false))
    },
  }
}
export type Task = ReturnType<typeof useTask>
