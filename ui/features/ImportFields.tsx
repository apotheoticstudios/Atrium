import { useId } from 'react'
import type { ChangeEvent } from 'react'

export type Metadata = {
  name: string
  version: string
  author: string
  category: string
}

type ImportFieldsProps = {
  value: Metadata
  onChange: (value: Metadata) => void
  existing: Metadata[]
  disabled: boolean
}

const familyKey = (name: string) => name.trim().normalize('NFKC').toLowerCase()

export function ImportFields({ value, onChange, existing, disabled }: ImportFieldsProps) {
  const id = useId()
  const namesId = `${id}-names`
  const hintId = `${id}-hint`

  const names = new Map<string, string>()
  for (const mod of existing) {
    const key = familyKey(mod.name)
    if (key && !names.has(key)) names.set(key, mod.name.trim())
  }

  const currentKey = familyKey(value.name)
  const versions = currentKey
    ? [
        ...new Set(
          existing.filter((mod) => familyKey(mod.name) === currentKey).map((mod) => mod.version),
        ),
      ]
    : []

  const update = (field: keyof Metadata) => (event: ChangeEvent<HTMLInputElement>) =>
    onChange({ ...value, [field]: event.target.value })

  return (
    <fieldset className="import-fields" disabled={disabled}>
      <legend>Mod details</legend>
      <label>
        Mod name
        <input
          type="text"
          value={value.name}
          onChange={update('name')}
          list={namesId}
          aria-describedby={hintId}
          maxLength={64}
          required
        />
      </label>
      <datalist id={namesId}>
        {[...names].map(([key, name]) => (
          <option key={key} value={name} />
        ))}
      </datalist>
      <p id={hintId} aria-live="polite">
        {versions.length > 0
          ? `Existing versions: ${versions.join(', ')}. A new version will join the same mod family.`
          : 'Versions that share a mod name are kept together in one family.'}
      </p>
      <label>
        Version
        <input
          type="text"
          value={value.version}
          onChange={update('version')}
          maxLength={40}
          required
        />
      </label>
      <label>
        Author
        <input
          type="text"
          value={value.author}
          onChange={update('author')}
          maxLength={80}
          placeholder="Optional"
        />
      </label>
      <label>
        Category
        <input
          type="text"
          value={value.category}
          onChange={update('category')}
          maxLength={40}
          placeholder="Optional"
        />
      </label>
    </fieldset>
  )
}
