import { useEffect, useRef, useState } from 'react'
import type { LibraryApi, Offer } from '../types'

/** As many archives as Vortex installs at once. Atrium takes fewer on a small PC. */
export const AT_ONCE = 5
const UNPACKS = ['Reading installer', 'Extracting files']

/** Has the next archives unpacked while the user looks at the first one. Says how far each one is. */
export function useAhead(api: LibraryApi, offers: Offer[]) {
  const [states, setStates] = useState<ReadonlyMap<number, string>>(new Map())
  const asked = useRef(new Set<number>())
  useEffect(() => {
    const own = asked.current
    const sub = api.progress(({ token, progress: { stage, done, total } }) => {
      if (!own.has(token)) return
      const part = Math.floor((done / total) * 100)
      const state = total && UNPACKS.includes(stage) ? `Unpacking ${part}%` : 'Reading'
      setStates((old) => (old.get(token) === state ? old : new Map(old).set(token, state)))
    })
    return () => {
      void sub.then((stop) => stop())
      own.forEach((token) => void api.cancel(token))
      own.clear()
    }
  }, [api])
  useEffect(() => {
    const own = asked.current
    // Nobody imports these any more, so what is unpacked can go.
    for (const token of own)
      if (!offers.some((offer) => offer.token === token)) {
        own.delete(token)
        void api.cancel(token)
      }
    for (const { token } of offers.slice(0, AT_ONCE)) {
      if (own.has(token)) continue
      own.add(token)
      const say = (state: string) => setStates((old) => new Map(old).set(token, state))
      // Why it failed is said once the user gets there.
      api.prepare(token).then(
        () => say('Ready'),
        () => say('Can’t open'),
      )
    }
  }, [api, offers])
  return states
}
