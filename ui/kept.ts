import { useCallback, useState } from 'react'

// shortcut: only remembered on this PC, move to the library once it can store settings
export function read<T>(key: string, initial: T): T {
  try {
    const saved = localStorage.getItem('atrium.' + key)
    return saved === null ? initial : (JSON.parse(saved) as T)
  } catch {
    return initial
  }
}
/** Whether there was room for it. */
export function keep(key: string, value: unknown) {
  try {
    localStorage.setItem('atrium.' + key, JSON.stringify(value))
    return true
  } catch {
    return false
  }
}
export function forget(key: string) {
  localStorage.removeItem('atrium.' + key)
}
/** State that is still there after a restart. */
export function useKept<T>(key: string, initial: T) {
  const [value, setValue] = useState(() => read(key, initial))
  const set = useCallback(
    (next: T) => {
      setValue(next)
      keep(key, next)
    },
    [key],
  )
  return [value, set] as const
}
