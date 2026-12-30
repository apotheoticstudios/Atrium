import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefCallback,
} from 'react'
import type { DeploymentState } from '../deployment'
import { keep, read } from '../kept'
import {
  TOOLS,
  type ModMenu,
  type ModSetting,
  type ModSettings as Found,
  type Value,
} from '../modsettings'
import type { Desk } from '../requests'
import type { Profile, Target } from '../types'
import { Bench, Find, Part } from './Bench'
import { failure } from './failure'
import { hint } from './Hint'
import { codeOf, keyName } from './keys'
import type { Note } from './Notice'
import { RailLine, type Worst } from './Rail'
import { Tool } from './Toolbar'
import { count, list, moment } from './words'

/** What is chosen at the left for the keys of all mods, and for all that changed. No mod has these names. */
const KEYS = ''
const CHANGED = '\n'
const EARLIER = '\t'
/** What a setting was until a change here, kept for the next time that the window opens. */
type Before = { at: number; profile: string; id: string; value: Value }
const LOG = 'changed-settings'
const LATEST = 500
const TWICE: Worst = { icon: 'warning', name: 'A key does two things', color: 'warning' }
const idOf = (menu: ModMenu, setting: ModSetting) => menu.name + '\n' + setting.id
const order = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
type Line = { menu: ModMenu; setting: ModSetting }
const inWords = (setting: ModSetting, value: Value) => {
  if (setting.kind === 'toggle') return value ? 'On' : 'Off'
  if (setting.kind === 'key') return keyName(Number(value))
  if (setting.kind !== 'list') return String(value)
  const at = typeof value === 'number' ? value : setting.options.indexOf(String(value))
  return plain(setting.labels[at] ?? String(value))
}
/** Menus can have the tags for colours and sizes in a text that the game knows. */
const plain = (text: string) => text.replace(/<\/?(font|b|i|u|p|br|img)\b[^>]*>/gi, '').trim()

type Props = {
  /** What the search has from the start, such as the name of one setting. */
  at?: string
  desk: Desk
  profile: Profile
  installed: DeploymentState | undefined
  /** Why nothing can change now. */
  off?: string
  /** Saves what is open and says what the revision of this profile is. */
  save: () => Promise<Target>
  /** For a new mod in the library. */
  refresh: () => Promise<unknown>
  tell: (note: Note) => void
  close: () => void
  deploy: { off?: string; go: () => void }
}
/** Files have names such as `bShowNumbers` or `max_size`, with a letter for the kind before them. */
export const nameOf = ({ title, id }: Pick<ModSetting, 'title' | 'id'>) => {
  const name = plain(title) || id
  if (!/^[a-z]+([A-Z_]|\d+[A-Z_])\w*$|^[A-Z][a-z\d]+[A-Z_]\w*$/.test(name)) return name
  const words = name
    .replace(/^([bfisu]|str)(?=[A-Z])/, '')
    .replace(/_+/g, ' ')
    .replace(/([a-z\d])(?=[A-Z])/g, '$1 ')
    .replace(/([A-Z])(?=[A-Z][a-z])/g, '$1 ')
    .replace(/ [A-Z](?=[a-z])/g, (start) => start.toLowerCase())
    .trim()
  return words.charAt(0).toUpperCase() + words.slice(1)
}

/** The settings of all mods, which count from the next start of Skyrim. Each change saves itself. */
export function ModSettings({
  at: place = '',
  profile,
  installed,
  desk,
  off,
  save,
  refresh,
  tell,
  close,
  deploy,
}: Props) {
  const there = installed?.deployed?.id === profile.id
  const [all, setAll] = useState<Found>()
  const [error, setError] = useState('')
  const [turn, setTurn] = useState(0)
  const [chosen, setChosen] = useState<string>()
  const [at, setAt] = useState(0)
  const [query, setQuery] = useState(place)
  /** What changed since the list came. */
  const [values, setValues] = useState(new Map<string, Value>())
  /** What each setting was before its first change here. */
  const [first, setFirst] = useState(new Map<string, Value>())
  /** Changes from before this window opened. The new ones do not get in between. */
  const [log] = useState(() => read<Before[]>(LOG, []))
  const logged = useRef(new Set<string>())
  const [refused, setRefused] = useState(new Map<string, string>())
  const [state, setState] = useState('')
  const writes = useRef(0)
  const here = useRef(true)
  useEffect(() => {
    here.current = true
    return () => void (here.current = false)
  }, [])
  /** The newest value for each setting that is on its way. */
  const next = useRef(new Map<string, { value: Value; reset: boolean }>())
  // Skyrim changes settings too, so they are read again when somebody comes back from it.
  useEffect(() => {
    const again = () => setTurn((n) => n + 1)
    addEventListener('focus', again)
    return () => removeEventListener('focus', again)
  }, [])
  useEffect(() => {
    if (!there) return
    let wanted = true
    const before = writes.current
    save()
      .then((target) => desk.ask('modSettings', { target }))
      .then(
        (all) => {
          if (!wanted) return
          setAll(all)
          setError('')
          // A list from before or during a change does not have it.
          if (writes.current === before && !next.current.size) setValues(new Map())
        },
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [desk, off, turn, there])

  async function change(menu: ModMenu, setting: ModSetting, value: Value, reset = false) {
    const key = idOf(menu, setting)
    const show = (value: Value) => setValues((all) => new Map(all).set(key, value))
    let saved = values.get(key) ?? setting.value
    const busy = next.current.has(key)
    if (!busy && value === saved) return
    next.current.set(key, { value, reset })
    writes.current++
    show(value)
    if (busy) return
    setFirst((all) => (all.has(key) ? all : new Map(all).set(key, saved)))
    setRefused((all) => {
      const rest = new Map(all)
      rest.delete(key)
      return rest
    })
    setState('Saving')
    try {
      for (let sent; sent !== next.current.get(key);) {
        sent = next.current.get(key)!
        // Nobody but Atrium knows the default in the file of a plugin.
        const own = sent.reset && setting.place !== 'plugin'
        await desk.ask('setModSetting', {
          target: await save(),
          name: menu.name,
          id: setting.id,
          value: own ? null : String(sent.value),
          missing: setting.missing,
        })
        if (!logged.current.has(key)) {
          logged.current.add(key)
          const before = { at: Date.now(), profile: profile.id, id: key, value: saved }
          keep(LOG, [...read<Before[]>(LOG, []), before].slice(-LATEST))
        }
        saved = sent.value
      }
      setState('Saved')
    } catch (err) {
      show(saved)
      const name = nameOf(setting)
      const message = failure(err).message.replace(setting.id, name)
      setRefused((all) => new Map(all).set(key, message))
      setState('')
      // Leaving a field changes it too, and that can be the click that closes all this.
      if (!here.current) tell({ kind: 'cross', title: 'Can’t change ' + name, text: message })
    }
    next.current.delete(key)
    writes.current++
    // The other new ones of this mod are in its file now as well.
    if (setting.missing) setTurn((n) => n + 1)
  }

  async function makeMod() {
    setState('Saving')
    try {
      const made = await desk.ask('saveModSettings', { target: await save() })
      await refresh()
      const tools = list(made.lists.map((kind) => TOOLS[kind]))
      const what = [
        made.files && `${count(made.files, 'file')} with changed settings`,
        tools && `your choices in ${tools}`,
      ]
      const all = what.filter(Boolean).join(' and ')
      const text = [`${all[0].toUpperCase()}${all.slice(1)}, for a collection.`]
      if (made.private.length)
        text.push(
          `Not in it: ${list(made.private)}, because of a key, a password or a folder with your name.`,
        )
      const files = made.private.length > 3 ? made.private : undefined
      const note = { title: 'Saved ' + made.name, text: text.join(' '), files }
      tell({ kind: made.private.length ? 'warning' : 'check', ...note })
      close()
    } catch (err) {
      setError(failure(err).message)
    }
    setState('')
  }

  const valueOf = useCallback(
    (menu: ModMenu, setting: ModSetting) => values.get(idOf(menu, setting)) ?? setting.value,
    [values],
  )
  /** What each key does, by its number. */
  const keys = useMemo(() => {
    const keys = new Map<Value, { id: string; name: string }[]>()
    for (const menu of all?.mods ?? [])
      for (const { settings } of menu.pages)
        for (const setting of settings) {
          const code = setting.kind === 'key' ? valueOf(menu, setting) : null
          if (typeof code !== 'number' || code < 1) continue
          const name = `${nameOf(setting)} (${plain(menu.title)})`
          keys.set(code, [...(keys.get(code) ?? []), { id: idOf(menu, setting), name }])
        }
    return keys
  }, [all, valueOf])
  /**
   * The keys of all mods by their names, first those that do more than one thing. They stay in this
   * order until the list comes again, so that none jumps away while somebody changes it.
   */
  const allKeys = useMemo(() => {
    const byKey = new Map<number, Line[]>()
    for (const menu of all?.mods ?? [])
      for (const setting of menu.pages.flatMap(({ settings }) => settings))
        if (setting.kind === 'key' && setting.place !== 'game' && setting.value !== null) {
          const code = Math.max(Number(setting.value), 0)
          byKey.set(code, [...(byKey.get(code) ?? []), { menu, setting }])
        }
    const sorted = [...byKey].sort(([a], [b]) => order.compare(keyName(a), keyName(b)))
    const lines = (some: typeof sorted) => some.flatMap(([, lines]) => lines)
    const used = sorted.filter(([code]) => code)
    const twice = used.filter(
      ([code, lines]) => lines.length > 1 || all?.game.some(({ key }) => key === code),
    )
    return {
      count: lines(sorted).length,
      parts: [
        { title: 'Keys that do more than one thing', lines: lines(twice) },
        { title: 'Other keys', lines: lines(used.filter((one) => !twice.includes(one))) },
        { title: 'Without a key', lines: byKey.get(0) ?? [] },
      ].filter(({ lines }) => lines.length),
      twice: twice.length > 0,
    }
  }, [all])
  const wanted = query.trim().toLowerCase()
  /** The mods with what the search finds in each, and all of them without one. */
  const found = useMemo(() => {
    const mods = (all?.mods ?? []).map((menu) => {
      const own = menu.title.toLowerCase().includes(wanted)
      const has = (setting: ModSetting) => {
        const { title, help, group, id } = setting
        const all = [nameOf(setting), title, help, group, id].join('\n')
        return own || all.toLowerCase().includes(wanted)
      }
      const pages = menu.pages.map((page) => ({ ...page, settings: page.settings.filter(has) }))
      const total = pages.reduce((sum, { settings }) => sum + settings.length, 0)
      return { menu, pages, total }
    })
    return mods
      .filter(({ total }) => total)
      .sort((a, b) => order.compare(plain(a.menu.title), plain(b.menu.title)))
  }, [all, wanted])

  /** Not as the mod brought it. If nobody knows that, not as it was when the window opened. */
  const differs = useCallback(
    (menu: ModMenu, setting: ModSetting) => {
      const now = valueOf(menu, setting)
      return now !== (setting.default ?? first.get(idOf(menu, setting)) ?? now)
    },
    [first, valueOf],
  )
  const changedOf = (menus: ModMenu[]) =>
    menus.reduce((sum, menu) => {
      const settings = menu.pages.flatMap(({ settings }) => settings)
      return sum + settings.filter((setting) => differs(menu, setting)).length
    }, 0)
  /** One that was undone here stays, so that no line jumps. */
  const changed = useMemo(() => {
    const mods = found.flatMap(({ menu, pages }) => {
      const settings = pages
        .flatMap(({ settings }) => settings)
        .filter((setting) => differs(menu, setting) || first.has(idOf(menu, setting)))
      return settings.length ? [{ menu, settings }] : []
    })
    const total = mods.reduce(
      (sum, { menu, settings }) => sum + settings.filter((one) => differs(menu, one)).length,
      0,
    )
    return { total, mods }
  }, [found, first, differs])
  /** The newest first, as long as there is something to undo. */
  const earlier = useMemo(() => {
    const lines = (all?.mods ?? []).flatMap((menu) =>
      menu.pages.flatMap(({ settings }) => settings.map((setting) => ({ menu, setting }))),
    )
    const byId = new Map(lines.map((line) => [idOf(line.menu, line.setting), line]))
    return log
      .filter((before) => before.profile === profile.id)
      .reverse()
      .flatMap((before) => {
        const line = byId.get(before.id)
        if (!line || line.setting.place === 'game') return []
        const differs = valueOf(line.menu, line.setting) !== before.value
        return differs || first.has(before.id) ? [{ ...line, before, differs }] : []
      })
  }, [all, log, profile.id, first, valueOf])

  if (!there || !all || !all.mods.length) {
    const go = there ? () => setTurn((n) => n + 1) : deploy.go
    return (
      <Bench
        title="Mod settings"
        close={close}
        state={
          !there
            ? `Deploy ${profile.name} to see the settings of its mods here.`
            : all
              ? 'No mod of this profile has settings to change here.'
              : error || 'Reading the settings of all mods'
        }
        buttons={
          (!there || (error && !all)) && (
            <button
              className="at-btn t-strong primary"
              disabled={!there && !!deploy.off}
              {...hint(there ? undefined : deploy.off)}
              onClick={go}
            >
              {there ? 'Try again' : 'Deploy'}
            </button>
          )
        }
      />
    )
  }

  const onKeys = chosen === KEYS && !wanted
  const onChanged = chosen === CHANGED && !wanted && changed.mods.length > 0
  const onEarlier = chosen === EARLIER && !wanted && earlier.length > 0
  const open =
    onKeys || onChanged || onEarlier
      ? undefined
      : (found.find(({ menu }) => menu.name === chosen) ?? found[0])
  const pages = open?.pages.filter(({ settings }) => settings.length) ?? []
  const page = pages[at] ?? pages[0]
  /** What changed since the window opened and can go back at once. */
  const undo = all.mods.flatMap((menu) =>
    menu.pages
      .flatMap(({ settings }) => settings)
      .flatMap((setting) => {
        const was = first.get(idOf(menu, setting))
        return was === undefined || was === valueOf(menu, setting) ? [] : [{ menu, setting, was }]
      }),
  )
  const rowOf = (menu: ModMenu, setting: ModSetting, before?: Before) => {
    const id = idOf(menu, setting)
    const value = valueOf(menu, setting)
    const others: string[] = []
    if (setting.kind === 'key') {
      const same = (keys.get(value) ?? []).filter((other) => other.id !== id)
      // Only the first ones have room.
      for (const { title, key } of all.game) if (key === value) others.push(title + ' (Skyrim)')
      others.push(...same.map(({ name }) => name))
    }
    return (
      <Row
        key={before ? id + before.at : id}
        {...{ setting, value }}
        first={before ? before.value : first.get(id)}
        error={refused.get(id)}
        also={others.length ? `Also ${list(others)}` : undefined}
        disabled={!!off}
        set={(value, reset) => void change(menu, setting, value, reset)}
      />
    )
  }
  const sum = changedOf(all.mods)
  const title = onKeys
    ? 'All keys'
    : onChanged
      ? 'Changed'
      : onEarlier
        ? 'Earlier changes'
        : open && plain(open.menu.title)
  return (
    <Bench
      title="Mod settings"
      close={close}
      state={
        error ? (
          <span className="warning" role="alert">
            {error}
          </span>
        ) : (
          off ||
          (state === 'Saving'
            ? 'Saving'
            : sum
              ? `${count(sum, 'setting')} changed, all saved.`
              : 'Nothing is changed. A change here saves itself.')
        )
      }
      buttons={
        <>
          {undo.length > 0 && (
            <button
              className="at-btn t-strong"
              disabled={!!off || state === 'Saving'}
              {...hint('Everything that you changed since this window opened')}
              onClick={() =>
                undo.forEach(({ menu, setting, was }) => void change(menu, setting, was))
              }
            >
              Undo changes
            </button>
          )}
          <button
            className="at-btn t-strong"
            disabled={!!off || state === 'Saving'}
            {...hint(
              'One mod with all changed settings, and your choices in the tools for outfits and NPCs. A collection can bring it along. This profile then has its own.',
            )}
            onClick={() => void makeMod()}
          >
            Save as a mod
          </button>
        </>
      }
      rail={
        <>
          <Find
            text="Search all settings"
            value={query}
            set={(text) => {
              setQuery(text)
              setAt(0)
            }}
          />
          <div className="scroll">
            {allKeys.count > 0 && !wanted && (
              <RailLine
                name="All keys"
                about="The keys of all mods, first those that do more than one thing"
                here={onKeys}
                worst={allKeys.twice ? TWICE : undefined}
                end={allKeys.count.toLocaleString('en-US')}
                go={() => setChosen(KEYS)}
              />
            )}
            {changed.mods.length > 0 && !wanted && (
              <RailLine
                name="Changed"
                about="All settings that are not as their mods brought them"
                here={onChanged}
                end={changed.total.toLocaleString('en-US')}
                go={() => setChosen(CHANGED)}
              />
            )}
            {earlier.length > 0 && !wanted && (
              <RailLine
                name="Earlier changes"
                about="What you changed here before, the newest first"
                here={onEarlier}
                end={earlier.filter(({ differs }) => differs).length.toLocaleString('en-US')}
                go={() => setChosen(EARLIER)}
              />
            )}
            {found.map(({ menu, total }) => (
              <div key={menu.name}>
                <RailLine
                  name={plain(menu.title)}
                  here={menu === open?.menu}
                  own={changedOf([menu]) > 0}
                  end={total.toLocaleString('en-US')}
                  go={() => {
                    setChosen(menu.name)
                    setAt(0)
                  }}
                />
                {menu === open?.menu && !wanted && pages.length > 1 && (
                  <div className="pages" role="group" aria-label={'Pages of ' + plain(menu.title)}>
                    {pages.map(({ title }, i) => (
                      <Tool
                        key={i}
                        pressed={pages[i] === page}
                        onClick={() => {
                          setChosen(menu.name)
                          setAt(i)
                        }}
                      >
                        {plain(title) || 'Start'}
                      </Tool>
                    ))}
                  </div>
                )}
              </div>
            ))}
          </div>
          {all.problems.length > 0 && (
            <p className="t-small muted" tabIndex={0} {...hint(all.problems.join('\n'))}>
              {count(all.problems.length, 'file')} cannot be read
            </p>
          )}
        </>
      }
      head={<h2 className="t-strong">{title ?? 'Settings'}</h2>}
    >
      {/* A new one for each page, so that it starts at its top. */}
      <section
        className="at-pane at-mcm"
        aria-label={title}
        key={
          onKeys || onChanged || onEarlier ? chosen : open?.menu.name + '\n' + pages.indexOf(page!)
        }
      >
        {onChanged ? (
          changed.mods.map(({ menu, settings }) => (
            <Settings key={menu.name} settings={settings} above={plain(menu.title)}>
              {(setting) => rowOf(menu, setting)}
            </Settings>
          ))
        ) : onEarlier ? (
          <Group title="">
            {earlier.map(({ menu, setting, before }) => {
              const was = `Was ${inWords(setting, before.value)} until ${moment(before.at)}`
              const help = plain(menu.title) + '\n' + was
              return rowOf(menu, { ...setting, help }, before)
            })}
          </Group>
        ) : onKeys ? (
          allKeys.parts.map(({ title, lines }) => (
            <Group key={title} title={title}>
              {lines.map(({ menu, setting }) => {
                const help = [plain(menu.title), plain(setting.help)].filter(Boolean).join('\n')
                return rowOf(menu, { ...setting, help })
              })}
            </Group>
          ))
        ) : open ? (
          <>
            {(wanted ? pages : [page!]).map((page, i) => (
              <Settings key={i} settings={page.settings} above={wanted ? plain(page.title) : ''}>
                {(setting) => rowOf(open.menu, setting)}
              </Settings>
            ))}
            {open.menu.shared && (
              <p className="t-small muted">These settings are the same in all profiles.</p>
            )}
          </>
        ) : (
          <p className="t-body">No settings match.</p>
        )}
      </section>
    </Bench>
  )
}

/** Settings below the headlines that their mod gives them. */
function Settings({
  settings,
  above,
  children,
}: {
  settings: ModSetting[]
  /** The page that they are from. */
  above: string
  children: (setting: ModSetting) => ReactNode
}) {
  const groups: { title: string; settings: ModSetting[] }[] = []
  for (const setting of settings) {
    const title = [above, plain(setting.group)].filter(Boolean).join(' · ')
    if (groups.at(-1)?.title !== title) groups.push({ title, settings: [] })
    groups.at(-1)!.settings.push(setting)
  }
  return groups.map(({ title, settings }, i) => (
    <Group key={i} title={title}>
      {settings.map(children)}
    </Group>
  ))
}
function Group({ title, children }: { title: string; children: ReactNode }) {
  const lines = <ul className="at-facts">{children}</ul>
  return title ? <Part title={title}>{lines}</Part> : <div>{lines}</div>
}

type Control = {
  id: string
  setting: ModSetting
  value: Value
  disabled: boolean
  set: (value: Value) => void
}
function Row({
  first,
  error,
  also,
  set,
  ...control
}: Omit<Control, 'id' | 'set'> & {
  /** What it was before it changed here. */
  first: Value | undefined
  error?: string
  /** What else the same key does. */
  also?: string
  set: (value: Value, reset?: boolean) => void
}) {
  const { setting, value, disabled } = control
  const id = useId()
  const name = nameOf(setting)
  const help = plain(setting.help)
  const changed = first !== undefined && first !== value
  const fixed = setting.place === 'game' || value === null
  const other = !changed && setting.default !== null && setting.default !== value
  return (
    <li data-changed={changed || undefined}>
      <div>
        <label
          className="t-body"
          htmlFor={fixed ? undefined : id}
          {...hint(name === plain(setting.title) ? undefined : `In its file: ${setting.id}`)}
        >
          {name}
        </label>
        {help && (
          <span className="t-small muted" id={id + 'help'}>
            {help}
          </span>
        )}
        {setting.missing && (
          <span className="t-small muted">New from the mod, not in your file yet</span>
        )}
      </div>
      {fixed ? (
        <span className="t-small muted">Only in the game</span>
      ) : (
        <Field {...control} {...{ id, set }} />
      )}
      {!fixed && (changed || other) && (
        <Tool
          label={(changed ? 'Undo ' : 'Reset ') + name}
          title={changed ? undefined : 'Back to the default of the mod'}
          disabled={disabled}
          onClick={() => (changed ? set(first) : set(setting.default, true))}
        >
          {changed ? 'Undo' : 'Reset'}
        </Tool>
      )}
      {also && <p className="t-small warning">{also}</p>}
      {error && (
        <p className="t-small blocked" role="alert">
          {error}
        </p>
      )}
    </li>
  )
}

/** React only knows the event of every step, and this one comes when the person is done. */
const settled =
  (done: (value: string) => void): RefCallback<HTMLInputElement> =>
  (el) => {
    if (!el) return
    const change = () => done(el.value)
    el.addEventListener('change', change)
    return () => el.removeEventListener('change', change)
  }

function Field({ id, setting, value, disabled, set }: Control) {
  const [draft, setDraft] = useState(String(value))
  useEffect(() => setDraft(String(value)), [value])
  const name = nameOf(setting)
  const says = { id, disabled, 'aria-describedby': setting.help ? id + 'help' : undefined }
  const number = typeof value === 'number'
  const finish = (text: string) => {
    const typed = number ? Number(text.trim().replace(',', '.')) : text
    // What is no number goes as it is, and the answer says what it has to be.
    set(number && (!text.trim() || Number.isNaN(typed)) ? text : typed)
  }
  const field = (more: { id?: string; 'aria-label'?: string } = {}) => (
    <input
      {...says}
      {...more}
      className="t-path"
      inputMode={number ? 'decimal' : undefined}
      spellCheck={false}
      autoComplete="off"
      value={draft}
      onChange={(e) => setDraft(e.currentTarget.value)}
      onBlur={() => draft !== String(value) && finish(draft)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur()
        // It would close the dialog too.
        if (e.key === 'Escape' && draft !== String(value)) {
          e.preventDefault()
          setDraft(String(value))
        }
      }}
    />
  )
  switch (setting.kind) {
    case 'toggle':
      return (
        <button
          {...says}
          className={(value ? 'at-state' : 'at-use') + ' t-small'}
          role="switch"
          aria-checked={!!value}
          aria-label={name}
          onClick={() => set(!value)}
        >
          {value ? 'On' : 'Off'}
        </button>
      )
    case 'slider': {
      const { min, max, step } = setting
      if (min === null || max === null || max <= min) return field()
      return (
        <div className="two">
          <input
            {...says}
            type="range"
            {...{ min, max }}
            step={step || 'any'}
            value={draft}
            onChange={(e) => setDraft(e.currentTarget.value)}
            ref={settled(finish)}
          />
          {field({ id: undefined, 'aria-label': name + ', as a number' })}
        </div>
      )
    }
    case 'list': {
      if (!setting.options.length) return field()
      const values = setting.options.map((option, i) => (number ? String(i) : option))
      return (
        <select
          {...says}
          value={draft}
          onChange={({ currentTarget: { value } }) => set(number ? Number(value) : value)}
        >
          {!values.includes(draft) && <option value={draft}>{draft}</option>}
          {values.map((option, i) => (
            <option key={i} value={option}>
              {plain(setting.labels[i] ?? setting.options[i])}
            </option>
          ))}
        </select>
      )
    }
    case 'color':
      return (
        <div className="two color">
          <input
            {...says}
            type="color"
            value={draft}
            onChange={(e) => setDraft(e.currentTarget.value)}
            ref={settled(finish)}
          />
          {field({ id: undefined, 'aria-label': name + ', as a code' })}
        </div>
      )
    case 'key':
      return <Key {...{ id, setting, value, disabled, set }} name={name} />
    default:
      return field()
  }
}

function Key({ id, value, disabled, set, name }: Control & { name: string }) {
  const [waiting, setWaiting] = useState(false)
  const [unknown, setUnknown] = useState(false)
  const now = keyName(Number(value))
  return (
    <button
      id={id}
      className="at-use t-small key"
      disabled={disabled}
      aria-label={waiting ? `Press a key for ${name}` : `${name}, now ${now}`}
      aria-pressed={waiting}
      onClick={() => {
        setWaiting(true)
        setUnknown(false)
      }}
      onBlur={() => setWaiting(false)}
      onKeyDown={(e) => {
        if (!waiting) return
        // Enter and Space would press the button again.
        e.preventDefault()
        e.stopPropagation()
        const code = codeOf(e.code)
        if (e.code !== 'Escape' && !code) return setUnknown(true)
        setWaiting(false)
        if (e.code !== 'Escape') set(code!)
      }}
    >
      {waiting ? (
        unknown ? (
          'Skyrim has no such key'
        ) : (
          'Press a key'
        )
      ) : (
        <>
          <kbd>{now}</kbd> Change
        </>
      )}
    </button>
  )
}
