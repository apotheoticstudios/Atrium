import { useEffect, useRef, useState } from 'react'
import type { Desk } from '../requests'
import type { Progress } from '../types'
import { lasted } from './words'

/** With how long the stage still takes, once it is known how fast it goes. */
function timed(next: Progress, began: { stage: string; at: number; done: number }) {
  if (began.stage !== next.stage)
    Object.assign(began, { stage: next.stage, at: Date.now(), done: next.done })
  const [took, did] = [Date.now() - began.at, next.done - began.done]
  if (took < 3000 || did <= 0 || next.done >= next.total) return next
  const left = (took / did) * (next.total - next.done)
  return { ...next, left: lasted(Math.max(1000, left)) + ' left' }
}

/** Follows a request that takes long, of which only one can run. */
export function useTask(desk: Desk | undefined) {
  const [progress, setProgress] = useState<Progress & { left?: string }>()
  const began = useRef({ stage: '', at: 0, done: 0 })
  const [stopping, setStopping] = useState(false)
  useEffect(() => {
    const sub = desk?.progress((next) => {
      const told = timed(next, began.current)
      setProgress((now) => now && told)
    })
    return () => void sub?.then((stop) => stop())
  }, [desk])
  return {
    progress,
    stopping,
    async run<T>(task: () => Promise<T>) {
      setStopping(false)
      began.current.stage = ''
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
