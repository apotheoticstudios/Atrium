import { useEffect, useState } from 'react'
import { Icon } from '../icons'
import type { ProblemsApi } from '../problems'
import type { Variant } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { hint } from './Hint'
import { AddMod } from './ModNeeds'

/** The mods that one does not work with. That counts for all versions and in every profile. */
export function Clashes({
  api,
  mod,
  variants,
  close,
}: {
  api: ProblemsApi
  mod: Variant
  /** The newest versions come first. */
  variants: Variant[]
  close: () => void
}) {
  /** The `modId` of each. */
  const [others, setOthers] = useState<string[]>()
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const read = async () =>
    setOthers(
      (await api.clashes())
        .filter((pair) => pair.includes(mod.modId))
        .map(([one, other]) => (one === mod.modId ? other : one)),
    )
  useEffect(() => void read().catch((err) => setError(failure(err).message)), [])
  async function set(other: string, on: boolean) {
    setBusy(true)
    setError('')
    try {
      await api.setClash(mod.modId, other, on)
      await read()
      return true
    } catch (err) {
      setError(failure(err).message)
      return false
    } finally {
      setBusy(false)
    }
  }
  const all = variants.filter(
    ({ modId }, i) => others?.includes(modId) && variants.findIndex((v) => v.modId === modId) === i,
  )
  return (
    <Dialog title={mod.name} className="at-prof at-clashes" locked={busy} close={close}>
      <AddMod
        label="Does not work with"
        {...{ mod, variants, busy, error }}
        add={(other) => set(other!, true)}
      />
      <ul className="at-facts">
        {all.map(({ modId, name }) => (
          <li key={modId}>
            <b className="t-strong" data-hint={name}>
              {name}
            </b>
            <button
              className="at-tool x"
              aria-label={'Remove ' + name}
              {...hint('Remove')}
              disabled={busy}
              onClick={() => void set(modId, false)}
            >
              <Icon name="cross" />
            </button>
          </li>
        ))}
        {!all.length && (
          <li className="t-small muted">
            {others ? 'No mods yet. Problems warns if both are active.' : !error && 'Reading'}
          </li>
        )}
      </ul>
      <footer>
        <button className="at-btn t-strong primary done" disabled={busy} onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}
