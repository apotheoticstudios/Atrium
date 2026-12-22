import { useEffect, useRef, useState } from 'react'
import type { Profile } from '../types'

export type Prompt =
  | { kind: 'create' }
  | { kind: 'rename' | 'clone' | 'delete'; profile: Profile }
  | { kind: 'discard'; proceed: () => void }
const titles = {
  create: 'New profile',
  rename: 'Rename profile',
  clone: 'Clone profile',
  delete: 'Delete profile?',
  discard: 'Discard unsaved changes?',
}
const labels = {
  create: 'Create profile',
  rename: 'Rename',
  clone: 'Clone profile',
  delete: 'Delete profile',
  discard: 'Discard changes',
}

export function ProfileDialog({
  prompt,
  cancel,
  submit,
  error,
  busy,
}: {
  prompt: Prompt
  cancel: () => void
  submit: (name: string) => void
  error?: string
  busy: boolean
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const [name, setName] = useState(
    prompt.kind === 'rename'
      ? prompt.profile.name
      : prompt.kind === 'clone'
        ? prompt.profile.name.slice(0, 57) + ' copy'
        : '',
  )
  useEffect(() => {
    const node = dialog.current!
    node.showModal()
    node.querySelector('input')?.select()
    return () => node.close()
  }, [])
  const destructive = prompt.kind === 'delete' || prompt.kind === 'discard'
  return (
    <dialog
      ref={dialog}
      aria-labelledby="dialog-title"
      onCancel={(e) => {
        e.preventDefault()
        if (!busy) cancel()
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!busy) submit(name.trim())
        }}
      >
        <h2 id="dialog-title">{titles[prompt.kind]}</h2>
        {prompt.kind === 'delete' && (
          <p>
            This removes “{prompt.profile.name}” and its mod order. The library and other profiles
            will stay intact.
          </p>
        )}
        {prompt.kind === 'discard' && (
          <p>Your changes to this profile, including its rules and file choices, will be lost.</p>
        )}
        {prompt.kind === 'clone' && (
          <p>Copy the mod order, versions, rules and file choices into a separate profile.</p>
        )}
        {!destructive && (
          <label>
            Profile name
            <input
              required
              value={name}
              maxLength={64}
              disabled={busy}
              onChange={(e) => setName(e.target.value)}
              placeholder="Enter a name"
            />
          </label>
        )}
        {error && <p role="alert">{error}</p>}
        <div className="actions">
          <button type="button" disabled={busy} onClick={cancel}>
            Cancel
          </button>
          <button
            className={destructive ? 'danger' : 'primary'}
            disabled={busy || (!destructive && !name.trim())}
          >
            {labels[prompt.kind]}
          </button>
        </div>
      </form>
    </dialog>
  )
}
