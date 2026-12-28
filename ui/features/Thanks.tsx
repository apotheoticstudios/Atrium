import { useEffect, useState } from 'react'
import { failure } from './failure'
import { SIGN_IN, type Nexus } from './nexus'
import { Tool } from './Toolbar'

/** Endorses and tracks a mod on Nexus Mods in the name of the user. */
export function Thanks({ nexus, id, version }: { nexus: Nexus; id: number; version: string }) {
  const { account, endorsed, tracked, follow } = nexus
  const [busy, setBusy] = useState(false)
  /** Another mod can be open once the answer comes. */
  const [failed, setFailed] = useState<{ id: number; text: string }>()
  // Only once somebody is signed in, and then not again.
  useEffect(() => void follow(), [account])
  async function go(task: Promise<void>) {
    setBusy(true)
    setFailed(undefined)
    await task.catch((err) => setFailed({ id, text: failure(err).message }))
    setBusy(false)
  }
  const off = account ? undefined : SIGN_IN
  const [liked, followed] = [endorsed.includes(id), !!tracked?.has(id)]
  return (
    <div className="at-thanks">
      <Tool
        off={off}
        disabled={busy}
        pressed={liked}
        title={liked ? 'Take the endorsement back' : 'Thank the author on Nexus Mods'}
        onClick={() => void go(nexus.endorse(id, version, !liked))}
      >
        {liked ? 'Endorsed' : 'Endorse'}
      </Tool>
      <Tool
        off={off}
        disabled={busy}
        pressed={followed}
        title={followed ? 'Stop tracking' : 'Nexus Mods tells you about updates'}
        onClick={() => void go(nexus.track(id, !followed))}
      >
        {followed ? 'Tracked' : 'Track'}
      </Tool>
      {failed?.id === id && (
        <p className="at-fail2 t-small" role="alert">
          {failed.text}
        </p>
      )}
    </div>
  )
}
