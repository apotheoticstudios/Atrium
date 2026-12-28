import { useState } from 'react'
import { Dialog } from './Dialog'

/** Asks how a section is called. */
export function NameSection({
  old,
  go,
  close,
}: {
  /** The name of one that is there already. */
  old: string | undefined
  go: (name: string) => void
  close: () => void
}) {
  const [name, setName] = useState(old ?? '')
  return (
    <Dialog title={old ? 'Rename section' : 'New section'} className="at-prof gone" close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!name.trim()) return
          close()
          if (name.trim() !== old) go(name.trim())
        }}
      >
        <div className="at-form at-name">
          <label className="t-small" htmlFor="at-section">
            Name
          </label>
          <input
            id="at-section"
            className="t-body"
            maxLength={64}
            autoComplete="off"
            spellCheck={false}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
          />
        </div>
        <footer>
          <button type="button" className="at-btn t-strong quiet cancel" onClick={close}>
            Cancel
          </button>
          <button className="at-btn t-strong primary" disabled={!name.trim()}>
            {old ? 'Rename' : 'Add'}
          </button>
        </footer>
      </form>
    </Dialog>
  )
}
