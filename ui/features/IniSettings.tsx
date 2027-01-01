import { useEffect, useMemo, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { IniChange, IniFile, IniSetting } from '../saves'
import { screen } from '../screen'
import type { Profile, Target } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { hint } from './Hint'
import type { Note } from './Notice'
import { Tool } from './Toolbar'
import { count } from './words'

const about: Record<IniFile, string> = {
  'Skyrim.ini': 'The settings of Skyrim',
  'SkyrimPrefs.ini': 'Graphics, sound and controls',
  'SkyrimCustom.ini': 'Your own settings, which win over Skyrim.ini',
}
const names = Object.keys(about) as IniFile[]
const idOf = (file: IniFile, { section, key }: IniSetting) =>
  [file, section, key].join('\n').toLowerCase()

const SIZE = idOf('SkyrimPrefs.ini', { section: 'Display', key: 'iSize W', value: null })

/** The settings in the INI files of a profile. */
export function IniSettings({
  desk,
  profile,
  reaches,
  save,
  importFiles,
  tell,
  close,
}: {
  desk: Desk
  profile: Profile
  /** Whether a deploy goes to Skyrim itself. */
  reaches: boolean
  /** Saves what is open and says what the revision of this profile is. */
  save: () => Promise<Target>
  importFiles: () => Promise<unknown>
  tell: (note: Note) => void
  close: () => void
}) {
  const [files, setFiles] = useState<Map<IniFile, IniSetting[]>>()
  const [file, setFile] = useState<IniFile>('Skyrim.ini')
  const [query, setQuery] = useState('')
  const [drafts, setDrafts] = useState<Map<string, IniChange>>(new Map())
  const [adding, setAdding] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [turn, setTurn] = useState(0)
  useEffect(() => {
    let wanted = true
    setError('')
    save()
      .then((target) => desk.ask('iniSettings', { target }))
      .then(
        (files) => wanted && setFiles(new Map(files)),
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [desk, turn])
  const own = files?.get(file)
  const known = useMemo(() => new Map(own?.map((setting) => [idOf(file, setting), setting])), [own])
  const sections = useMemo(() => {
    const added = [...drafts].filter(([id, draft]) => draft.file === file && !known.has(id))
    const wanted = query.trim().toLowerCase()
    const all = [...known.values(), ...added.map(([, draft]) => draft)].filter((setting) => {
      const draft = drafts.get(idOf(file, setting))
      return [setting.section, setting.key, setting.value, draft?.value]
        .join('\n')
        .toLowerCase()
        .includes(wanted)
    })
    const found = new Map<string, IniSetting[]>()
    for (const setting of all) {
      const name = [...found.keys()].find((n) => n.toLowerCase() === setting.section.toLowerCase())
      if (name === undefined) found.set(setting.section, [setting])
      else found.get(name)!.push(setting)
    }
    return [...found]
  }, [file, known, drafts, query])
  function set({ section, key }: IniSetting, value: string | null) {
    const id = idOf(file, { section, key, value })
    const old = known.get(id)
    setDrafts((drafts) => {
      const next = new Map(drafts)
      // What it was before is no change.
      if (old ? value === (old.value ?? '') : value === null) next.delete(id)
      else next.set(id, { file, section, key, value })
      return next
    })
  }
  async function run(work: () => Promise<void>) {
    setBusy(true)
    setError('')
    try {
      await work()
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (busy || !drafts.size) return
    void run(async () => {
      await desk.ask('setIni', { target: await save(), changes: [...drafts.values()] })
      const title = `Saved ${count(drafts.size, 'setting')}`
      tell({ kind: 'check', title, text: profile.name })
      close()
    })
  }
  return (
    <Dialog
      title={'INI settings of ' + profile.name}
      className="at-ini"
      locked={busy}
      close={close}
    >
      <div className="bar" role="group" aria-label="File">
        {names.map((name) => (
          <Tool
            key={name}
            title={about[name]}
            pressed={name === file}
            onClick={() => {
              setFile(name)
              setAdding(false)
            }}
          >
            {name}
          </Tool>
        ))}
        <label className="at-find">
          <Icon name="search" />
          <input
            className="t-small"
            type="search"
            placeholder="Search"
            aria-label="Search settings"
            spellCheck={false}
            value={query}
            onChange={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <Tool
          // Another new file would hide the settings that Skyrim uses without it.
          off={own || file === 'SkyrimCustom.ini' ? undefined : `Import ${file} first`}
          disabled={!files || busy}
          pressed={adding}
          onClick={() => setAdding(!adding)}
        >
          Add setting
        </Tool>
      </div>
      {adding && (
        <Add
          sections={sections.map(([name]) => name)}
          add={(setting) => {
            setQuery('')
            set(setting, setting.value)
          }}
        />
      )}
      <form id="at-ini" noValidate onSubmit={submit}>
        {sections.map(([name, settings]) => (
          <section key={name} aria-label={name}>
            <h3 className="t-small">{name || 'Without a section'}</h3>
            <ul className="at-facts">
              {settings.map((setting) => {
                const id = idOf(file, setting)
                const draft = drafts.get(id)
                const gone = draft?.value === null
                return (
                  <li key={id} data-changed={!!draft || undefined}>
                    <label className="t-path" htmlFor={id} data-hint={setting.key}>
                      {setting.key}
                    </label>
                    {gone ? (
                      <span className="t-small muted">Will be removed</span>
                    ) : (
                      <input
                        id={id}
                        className="t-path"
                        spellCheck={false}
                        autoComplete="off"
                        disabled={busy}
                        value={draft?.value ?? setting.value ?? ''}
                        onChange={(e) => set(setting, e.currentTarget.value)}
                      />
                    )}
                    <Tool
                      label={(draft ? 'Undo ' : 'Remove ') + setting.key}
                      disabled={busy}
                      onClick={() =>
                        set(
                          setting,
                          draft ? (known.has(id) ? (known.get(id)!.value ?? '') : null) : null,
                        )
                      }
                    >
                      {draft ? 'Undo' : 'Remove'}
                    </Tool>
                  </li>
                )
              })}
            </ul>
          </section>
        ))}
        {!sections.length && (
          <div className="none t-body" aria-busy={!files && !error}>
            {!files ? (
              !error && 'Reading the settings'
            ) : query ? (
              'No settings match.'
            ) : own ? (
              'This file has no settings.'
            ) : (
              <>
                This profile has no {file} of its own, so Skyrim uses the shared one.
                <button
                  type="button"
                  className="at-btn t-strong"
                  disabled={busy}
                  {...hint('Copies of all INI files in a folder')}
                  onClick={() =>
                    void run(async () => {
                      await importFiles()
                      setTurn((n) => n + 1)
                    })
                  }
                >
                  Import
                </button>
              </>
            )}
          </div>
        )}
      </form>
      {!reaches ? (
        <p className="t-small warning">Atrium does not give these files to Skyrim yet.</p>
      ) : (
        known.has(SIZE) &&
        screen() && (
          <p className="t-small warning">
            iSize W and iSize H do not count, because Resolution in Settings sets the size.
          </p>
        )
      )}
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        <button className="at-btn t-strong quiet cancel" disabled={busy} onClick={close}>
          Cancel
        </button>
        {error && !files ? (
          <button className="at-btn t-strong primary" onClick={() => setTurn((n) => n + 1)}>
            Try again
          </button>
        ) : (
          <button form="at-ini" className="at-btn t-strong primary" disabled={busy || !drafts.size}>
            Save{drafts.size > 0 && ' ' + count(drafts.size, 'change')}
          </button>
        )}
      </footer>
    </Dialog>
  )
}

function Add({
  sections,
  add,
}: {
  sections: string[]
  add: (setting: { section: string; key: string; value: string }) => void
}) {
  const [section, setSection] = useState('')
  const [key, setKey] = useState('')
  const [value, setValue] = useState('')
  const field = (label: string, value: string, set: (value: string) => void, list?: string) => (
    <input
      className="t-path"
      placeholder={label}
      aria-label={label}
      list={list}
      spellCheck={false}
      autoComplete="off"
      autoFocus={!!list}
      value={value}
      onChange={(e) => set(e.currentTarget.value)}
    />
  )
  return (
    <form
      className="add"
      aria-label="New setting"
      onSubmit={(e) => {
        e.preventDefault()
        if (!section.trim() || !key.trim()) return
        add({ section: section.trim(), key: key.trim(), value: value.trim() })
        setKey('')
        setValue('')
      }}
    >
      {field('Section', section, setSection, 'at-ini-sections')}
      <datalist id="at-ini-sections">
        {sections.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
      {field('Name', key, setKey)}
      {field('Value', value, setValue)}
      <button className="at-use t-small" disabled={!section.trim() || !key.trim()}>
        Add
      </button>
    </form>
  )
}
