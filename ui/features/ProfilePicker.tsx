import { ChevronDown } from 'lucide-react'
import type { Profile } from '../types'

export function ProfilePicker({
  profiles,
  selectedId,
  onSelect,
  disabled,
}: {
  profiles: Profile[]
  selectedId: string | null
  onSelect: (id: string) => void
  disabled: boolean
}) {
  const empty = profiles.length === 0
  // An unmatched value would make React show the first profile as selected.
  const value = profiles.find((profile) => profile.id === selectedId)?.id ?? ''

  return (
    <div className="profile-picker">
      <select
        className="profile-select"
        aria-label="Profile"
        value={value}
        disabled={disabled || empty}
        onChange={(event) => onSelect(event.target.value)}
      >
        {value === '' && (
          <option value="" disabled>
            {empty ? 'No profiles' : 'Select a profile'}
          </option>
        )}
        {profiles.map((profile) => (
          <option key={profile.id} value={profile.id}>
            {profile.name}
          </option>
        ))}
      </select>
      <ChevronDown size={14} aria-hidden="true" />
    </div>
  )
}
