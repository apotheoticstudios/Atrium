import { useCallback, useRef, useState, type CSSProperties } from 'react'
import type { Profile, Progress } from '../types'
import type { Run } from './deploy'
import { Frame, photoOf } from './Profiles'
import { count } from './words'

/** A shorter switch shows no screen, and a screen stays long enough to be seen. */
const QUICK = 300
const LEAST = 500

type Switch = { profile: Profile; covers: boolean }
/** Which profile Atrium switches to, and whether the screen for that is there. */
export function useSwitch() {
  const [to, setTo] = useState<Switch | null>(null)
  const last = useRef(0)
  const during = useCallback(async (profile: Profile, work: () => Promise<unknown>) => {
    const own = ++last.current
    // The next one can begin while this one only stays to be seen.
    const show = (next: Switch | null) => own === last.current && setTo(next)
    let since = 0
    show({ profile, covers: false })
    const timer = setTimeout(() => {
      since = Date.now()
      show({ profile, covers: true })
    }, QUICK)
    try {
      await work()
    } finally {
      clearTimeout(timer)
      const rest = since + LEAST - Date.now()
      if (rest > 0) await new Promise((go) => setTimeout(go, rest))
      show(null)
    }
  }, [])
  return [to, during] as const
}

/** The stages of a deploy that have a number of files. All others are checks. */
const steps: Record<string, string> = {
  'Backing up files': 'Backing up',
  'Copying files': 'Preparing',
  'Moving files into place': 'Deploying',
  'Restoring files': 'Putting the folder back',
}
function wordsOf(at: Progress | undefined) {
  if (!at) return ['Reading the profile']
  if (at.stage === 'Cleaning up') return [at.stage]
  const step = steps[at.stage]
  if (!step) return ['Checking files']
  return [step, at.total && `, ${at.done.toLocaleString('en-US')} of ${count(at.total, 'file')}`]
}

/** Stands in place of the page while Atrium opens and deploys another profile. */
export function ProfileSwitch({ profile, run }: { profile: Profile; run: Run | null }) {
  // The deploy can be over a moment before the screen goes.
  const last = useRef(run)
  if (run) last.current = run
  const { percent = 0, cancelling, makes, at } = last.current ?? {}
  const [step, files] = cancelling
    ? ['Cancelling']
    : makes
      ? [makes, at && `, ${percent}%`]
      : wordsOf(at)
  return (
    <main>
      <div className="at-turn" role="status">
        <Frame photo={photoOf(profile.id)} name={profile.name} />
        <h2 className="t-title">{profile.name}</h2>
        <div
          className="at-track"
          role="progressbar"
          aria-label={'Switching to ' + profile.name}
          aria-valuenow={percent}
        >
          <i style={{ '--at': percent + '%' } as CSSProperties} />
        </div>
        <p className="t-small">
          {step}
          {/* A screen reader would say every number. */}
          {files && <span aria-hidden>{files}</span>}
        </p>
      </div>
    </main>
  )
}
