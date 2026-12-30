import { useId, useState, type FormEvent } from 'react'
import type { ModEdit } from '../requests'
import type { Variant } from '../types'
import { categories } from './categories'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { marks, type Notes } from './notes'
import { count } from './words'

type Fields = Pick<ModEdit, 'name' | 'author' | 'category' | 'mark' | 'note'>
type Field = keyof Fields

/** Changes what the library says about one or several mods. */
export function EditMods({
  mods,
  notes,
  edit,
  close,
}: {
  /** One version of each. */
  mods: Variant[]
  notes: Notes
  edit: (edit: ModEdit) => Promise<void>
  close: () => void
}) {
  const id = useId()
  const [fields, setFields] = useState<Fields>({})
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const only = mods.length === 1
  /** What all of them say, or undefined. */
  const same = (read: (mod: Variant) => string) => {
    const all = new Set(mods.map(read))
    return all.size === 1 ? [...all][0] : undefined
  }
  const old: Record<Field, string | undefined> = {
    name: same((mod) => mod.name),
    author: same((mod) => mod.author),
    category: same((mod) => mod.category),
    mark: same((mod) => notes[mod.modId]?.mark ?? ''),
    note: same((mod) => notes[mod.modId]?.note ?? ''),
  }
  const now = { ...old, ...fields }
  const text = (field: Field) => ({
    id: id + field,
    disabled: busy,
    spellCheck: false,
    value: now[field] ?? '',
    placeholder: now[field] === undefined ? 'Different' : undefined,
    onChange: (e: { currentTarget: { value: string } }) =>
      setFields({ ...fields, [field]: e.currentTarget.value }),
  })
  const label = (field: Field, words: string) => (
    <label className="t-small" htmlFor={id + field}>
      {words}
    </label>
  )
  const choice = (field: Field, none: string, known: string[]) => (
    <select className="t-body" {...text(field)} value={now[field] ?? '?'}>
      {old[field] === undefined && (
        <option value="?" disabled>
          Different
        </option>
      )}
      <option value="">{none}</option>
      {[...(old[field] && !known.includes(old[field]) ? [old[field]] : []), ...known].map((v) => (
        <option key={v} value={v}>
          {v}
        </option>
      ))}
    </select>
  )
  const changed = (Object.keys(fields) as Field[]).filter(
    (field) => fields[field]!.trim() !== old[field],
  )
  async function submit(e: FormEvent) {
    e.preventDefault()
    if (busy || (only && !now.name?.trim())) return
    if (!changed.length) return close()
    setBusy(true)
    setError('')
    try {
      await edit({
        modIds: mods.map((mod) => mod.modId),
        ...Object.fromEntries(changed.map((field) => [field, fields[field]!])),
      })
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog
      title={'Edit ' + (only ? mods[0].name : count(mods.length, 'mod'))}
      className="at-prof"
      locked={busy}
      close={close}
    >
      <form noValidate onSubmit={(e) => void submit(e)}>
        <div className="at-form">
          {only && (
            <>
              {label('name', 'Name')}
              <input className="t-body" maxLength={64} autoComplete="off" {...text('name')} />
            </>
          )}
          {label('author', 'Author')}
          <input className="t-body" maxLength={80} autoComplete="off" {...text('author')} />
          {label('category', 'Category')}
          {choice('category', 'No category', categories)}
          {label('mark', 'Mark')}
          {choice('mark', 'None', marks)}
          {label('note', 'Note')}
          <textarea className="t-body" rows={4} maxLength={10_000} {...text('note')} />
        </div>
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={close}
          >
            Cancel
          </button>
          <button
            className="at-btn t-strong primary"
            disabled={busy || (only && !now.name?.trim())}
          >
            Save
          </button>
        </footer>
      </form>
    </Dialog>
  )
}
