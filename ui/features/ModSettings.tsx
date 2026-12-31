import {
  Fragment,
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefCallback,
  type ComponentProps,
} from 'react'
import type { DeploymentState } from '../deployment'
import { keep, read } from '../kept'
import {
  TOOLS,
  type InSaves,
  type ModMenu,
  type ModSetting,
  type ModSettings as Found,
  type Saves,
  type Value,
  wanting,
} from '../modsettings'
import type { Desk } from '../requests'
import type { Profile, Target } from '../types'
import { Icon, type IconName } from '../icons'
import { Bench, Find, Part, Switch } from './Bench'
import { failure } from './failure'
import { hint } from './Hint'
import { codeOf, GOOD, keyName } from './keys'
import type { Note } from './Notice'
import { RailLine, type Worst } from './Rail'
import { Tool } from './Toolbar'
import { count, list, moment } from './words'

/** What is chosen at the left for the keys of all mods, and for all that changed. No mod has these names. */
const KEYS = ''
const CHANGED = '\n'
const EARLIER = '\t'
const FRESH = '\f'
const THEIRS = '\v'
/** The page for what is set in every save. The window can open there too. */
const SAVES = '\r'
/** What a setting was until a change here, kept for the next time that the window opens. */
type Before = { at: number; profile: string; id: string; value: Value }
const LOG = 'changed-settings'
const LATEST = 500
const TWICE: Worst = { icon: 'warning', name: 'A key does two things', color: 'warning' }
const TWICE_NOW = 'Keys that do more than one thing'
const NOT_SET: Worst = { icon: 'warning', name: 'Something is not set', color: 'warning' }
const idOf = (menu: ModMenu, setting: ModSetting) => menu.name + '\n' + setting.id
/** Two versions of a mod can write its name in different ways. */
const theirId = (name: string, id: string) => (name + '\n' + id).toLowerCase()
const order = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })
type Line = { menu: ModMenu; setting: ModSetting }
type Use = { menu: ModMenu; setting: ModSetting; value: Value }
/** Two keys of one mod that are the same from the start are meant so, such as for two menus. */
const isMeant = (...both: [Use, Use]) =>
  both[0].menu.name === both[1].menu.name &&
  both.every(({ setting, value }) => value === setting.default)
const inWords = (setting: ModSetting, value: Value) => {
  if (setting.kind === 'toggle') return value ? 'On' : 'Off'
  if (setting.kind === 'key') return keyName(Number(value))
  if (setting.kind === 'number')
    return setting.names?.find(([number]) => number === value)?.[1] ?? String(value)
  if (setting.kind !== 'list') return String(value)
  const at = typeof value === 'number' ? value : setting.options.indexOf(String(value))
  return plain(setting.labels[at] ?? String(value))
}
const ICONS: Record<ModSetting['kind'], IconName> = {
  ...{ toggle: 'switch', slider: 'number', number: 'number', list: 'choice' },
  ...{ text: 'text', color: 'colour', key: 'key' },
}
/** A value as it looks in its control: a key as a key, and a colour with the colour itself. */
const Shown = ({
  setting,
  value,
  short = false,
}: {
  setting: ModSetting
  value: Value
  /** There is no room for the code of a colour. */
  short?: boolean
}) => {
  const words = inWords(setting, value) || 'nothing'
  if (setting.kind === 'key' && Number(value) > 0) return <kbd>{words}</kbd>
  if (setting.kind !== 'color' || !value) return words
  return (
    <>
      <i className="patch" style={{ backgroundColor: String(value) }} />
      {!short && words}
    </>
  )
}
/** Menus can have the tags for colours and sizes in a text that the game knows. */
const plain = (text: string) => text.replace(/<\/?(font|b|i|u|p|br|img)\b[^>]*>/gi, '').trim()
/** Many files have their lines cut at one width, in the middle of a sentence. */
const joined = (text: string) => text.replace(/(\S.{40,}[\w,"')])\n(?=[a-z("'])/g, '$1 ')
/** Longer explanations open on demand, so that the list can be looked through. */
const LONG = 240

type Props = {
  /** What the search has from the start, such as the name of one setting. */
  at?: string
  desk: Desk
  profile: Profile
  /** The other profiles, whose settings can be taken over. */
  others: Profile[]
  installed: DeploymentState | undefined
  /** Why nothing can change now. */
  off?: string
  /** Saves what is open and says what the revision of this profile is. */
  save: () => Promise<Target>
  /** For a new mod in the library. */
  refresh: () => Promise<unknown>
  tell: (note: Note) => void
  /** The way to a mod that is missing. */
  supply: (page: number, name: string) => ReactNode
  close: () => void
  /** Opens this window again afterwards, at another place if there is one. */
  deploy: { off?: string; go: (at?: string) => void }
  /** What Atrium says meanwhile. */
  children?: ReactNode
}
/** Files have names such as `bShowNumbers` or `max_size`, with a letter for the kind before them. */
export const nameOf = ({ title, id }: Pick<ModSetting, 'title' | 'id'>) => {
  const name = plain(title).replace(/\s*:$/, '') || id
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
  others,
  installed,
  desk,
  off,
  save,
  refresh,
  tell,
  supply,
  close,
  deploy,
  children,
}: Props) {
  const there = installed?.deployed?.id === profile.id
  const [all, setAll] = useState<Found>()
  const [error, setError] = useState('')
  const [turn, setTurn] = useState(0)
  const [chosen, setChosen] = useState(place === SAVES ? SAVES : undefined)
  const [at, setAt] = useState(0)
  const [query, setQuery] = useState(place === SAVES ? '' : place)
  /** What changed since the list came. */
  const [values, setValues] = useState(new Map<string, Value>())
  /** What each setting was before its first change here. */
  const [first, setFirst] = useState(new Map<string, Value>())
  /** Changes from before this window opened. The new ones do not get in between. */
  const [log] = useState(() => read<Before[]>(LOG, []))
  const logged = useRef(new Set<string>())
  const [refused, setRefused] = useState(new Map<string, string>())
  const [state, setState] = useState('')
  /** The profile whose settings stand beside the own ones. Of two, it can only be the other one. */
  const [source, setSource] = useState(others.length === 1 ? others[0].id : undefined)
  const [theirs, setTheirs] = useState<Map<string, Value>>()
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

  const compares = there && chosen === THEIRS
  useEffect(() => {
    if (!compares || !source) return
    let wanted = true
    setTheirs(undefined)
    desk.ask('otherSettings', { profileId: source }).then(
      (all) => {
        if (!wanted) return
        setTheirs(new Map(all.map(({ name, id, value }) => [theirId(name, id), value])))
        setError('')
      },
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [desk, compares, source])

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
    } catch (err) {
      show(saved)
      const name = nameOf(setting)
      const message = failure(err).message.replace(setting.id, name)
      setRefused((all) => new Map(all).set(key, message))
      // Leaving a field changes it too, and that can be the click that closes all this.
      if (!here.current) tell({ kind: 'cross', title: 'Can’t change ' + name, text: message })
    }
    next.current.delete(key)
    rest()
    writes.current++
    // The other new ones of this mod are in its file now as well, and one in a save is in all now.
    if (setting.missing || (setting.place === 'save' && !setting.kept)) setTurn((n) => n + 1)
  }

  /** Others can still be on their way. */
  const rest = () => setState(next.current.size ? 'Saving' : '')

  async function inSaves(change: InSaves) {
    setState('Saving')
    try {
      await desk.ask('setInSaves', { target: await save(), change })
      if (change.kind === 'add') {
        await refresh()
        deploy.go(SAVES)
      }
      setTurn((n) => n + 1)
    } catch (err) {
      setError(failure(err).message)
    }
    rest()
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
      const text = [
        `It is in your list of mods now, with ${what.filter(Boolean).join(' and ')}.`,
        'Add it to a collection to share it. After later changes, press the button again.',
      ]
      if (made.private.length)
        text.push(
          `Not in it: ${list(made.private)}, because of a key, a password or a folder with your name.`,
        )
      const files = made.private.length > 3 ? made.private : undefined
      const note = { title: `Made the mod “${made.name}”`, text: text.join(' '), files }
      tell({ kind: made.private.length ? 'warning' : 'check', ...note })
    } catch (err) {
      setError(failure(err).message)
    }
    rest()
  }

  const valueOf = useCallback(
    (menu: ModMenu, setting: ModSetting) => values.get(idOf(menu, setting)) ?? setting.value,
    [values],
  )
  /** The switches that others need, by the name of the mod and their ID. */
  const switches = useMemo(() => {
    const mods = (all?.mods ?? []).map((menu) => {
      const settings = menu.pages.flatMap(({ settings }) => settings)
      const own = settings.filter(({ kind }) => kind === 'toggle')
      return [menu.name, new Map(own.map((one) => [one.id, one]))] as const
    })
    return new Map(mods)
  }, [all])
  /** Why a setting does nothing now. */
  const idle = useCallback(
    (menu: ModMenu, { needs }: ModSetting, of = valueOf) =>
      wanting(needs, (id) => {
        const one = switches.get(menu.name)?.get(id)
        return one && { title: nameOf(one), value: of(menu, one) }
      }),
    [switches, valueOf],
  )
  /** What each key does, by its number, and those that nothing uses, also nothing that is off. */
  const [keys, free] = useMemo(() => {
    const keys = new Map<Value, Use[]>()
    const taken = new Set<Value>(all?.game.map(({ key }) => key))
    // Without the keys of Skyrim, nobody knows.
    const known = taken.size > 0
    for (const menu of all?.mods ?? [])
      for (const { settings } of menu.pages)
        for (const setting of settings) {
          const code = setting.kind === 'key' ? valueOf(menu, setting) : null
          if (typeof code !== 'number' || code < 1) continue
          taken.add(code)
          if (idle(menu, setting)) continue
          keys.set(code, [...(keys.get(code) ?? []), { menu, setting, value: code }])
        }
    return [keys, known ? GOOD.filter((key) => !taken.has(key)).slice(0, 3) : []]
  }, [all, valueOf, idle])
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
    const twice = used.filter(([code, lines]) => {
      const uses = lines
        .filter(({ menu, setting }) => !idle(menu, setting, (_, { value }) => value))
        .map((line) => ({ ...line, value: code }))
      return (
        (uses.length > 0 && all?.game.some(({ key }) => key === code)) ||
        uses.some((one, i) => uses.slice(i + 1).some((other) => !isMeant(one, other)))
      )
    })
    return {
      count: lines(sorted).length,
      parts: [
        { title: TWICE_NOW, lines: lines(twice) },
        { title: 'Other keys', lines: lines(used.filter((one) => !twice.includes(one))) },
        { title: 'Without a key', lines: byKey.get(0) ?? [] },
      ].filter(({ lines }) => lines.length),
    }
  }, [all, idle])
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

  /** What is set differently in the other profile. One that was taken over here stays, as above. */
  const different = useMemo(() => {
    if (!theirs) return []
    return (all?.mods ?? []).flatMap((menu) => {
      const lines = menu.pages
        .flatMap(({ settings }) => settings)
        .flatMap((setting) => {
          const value = theirs.get(theirId(menu.name, setting.id))
          if (value === undefined || setting.place === 'game' || setting.value === null) return []
          const same = value === valueOf(menu, setting)
          return same && !first.has(idOf(menu, setting)) ? [] : [{ setting, value, same }]
        })
      return lines.length ? [{ menu, lines }] : []
    })
  }, [all, theirs, first, valueOf])

  /** What an update of its mod changed, and the file of the user does not have. Whoever went back to
   * the old value here wants that one. */
  const fresh = useMemo(() => {
    const own = log.filter((before) => before.profile === profile.id)
    const isBack = (id: string, value: Value) =>
      own.some((before) => before.id === id && before.value === value)
    return (all?.mods ?? []).flatMap((menu) => {
      const lines = menu.pages
        .flatMap(({ settings }) => settings)
        .filter(({ stale, place }) => stale && place !== 'game')
        .filter((setting) => !isBack(idOf(menu, setting), setting.value))
        .map((setting) => {
          const value = setting.default
          return { setting, value, same: value === valueOf(menu, setting) }
        })
      return lines.length ? [{ menu, lines }] : []
    })
  }, [all, log, profile.id, valueOf])

  if (!there || !all || !(all.mods.length || all.saves)) {
    const go = there ? () => setTurn((n) => n + 1) : () => deploy.go()
    return (
      <Bench
        title="Mod settings"
        close={close}
        note={children}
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

  // Where the search finds nothing, the pages for all mods are still there.
  const pinned = !wanted || !found.length
  const goTo = (page: string) => {
    setQuery('')
    setChosen(page)
  }
  const onKeys = chosen === KEYS && !wanted
  const onChanged = chosen === CHANGED && !wanted && changed.mods.length > 0
  const onEarlier = chosen === EARLIER && !wanted && earlier.length > 0
  const onFresh = chosen === FRESH && !wanted && fresh.length > 0
  const onTheirs = compares && !wanted && others.length > 0
  const { saves } = all
  const onSaves = !!saves && !wanted && (chosen === SAVES || !all.mods.length)
  const open =
    onKeys || onChanged || onEarlier || onSaves || onFresh || onTheirs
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
  /** What else the key of a setting does now. */
  const alsoOf = ({ menu, setting }: Line) => {
    if (setting.kind !== 'key' || idle(menu, setting)) return []
    const value = valueOf(menu, setting)
    const same = (keys.get(value) ?? []).filter(
      (other) =>
        idOf(other.menu, other.setting) !== idOf(menu, setting) &&
        !isMeant(other, { menu, setting, value }),
    )
    // Only the first ones have room.
    const game = all.game.filter(({ key }) => key === value)
    return [
      ...game.map(({ title }) => `Skyrim (“${title}”)`),
      ...same.map((other) => `${plain(other.menu.title)} (“${nameOf(other.setting)}”)`),
    ]
  }
  const isTwice = (line: Line) => alsoOf(line).length > 0
  const rowOf = (
    menu: ModMenu,
    setting: ModSetting,
    { before, use, note }: { before?: Before; use?: Value; note?: ReactNode } = {},
  ) => {
    const id = idOf(menu, setting)
    const value = valueOf(menu, setting)
    const others = alsoOf({ menu, setting })
    return (
      <Row
        key={before ? id + before.at : id}
        {...{ setting, value }}
        first={before ? before.value : first.get(id)}
        use={use}
        note={note}
        error={refused.get(id)}
        also={
          others.length > 0 && (
            <>
              Also used by {list(others)}
              {free.length > 0 && '. Free:'}
              {free.map((key) => (
                <Fragment key={key}>
                  {' '}
                  <kbd>{keyName(key)}</kbd>
                </Fragment>
              ))}
            </>
          )
        }
        idle={idle(menu, setting)}
        disabled={!!off}
        set={(value, reset) => void change(menu, setting, value, reset)}
        keep={(on) => void inSaves({ kind: 'keep', name: menu.name, id: setting.id, on })}
      />
    )
  }
  // shortcut: one start of the program for each setting, all at once if it takes too long.
  const takeAll = (from: Offers) =>
    from.forEach(({ menu, lines }) =>
      lines.forEach(({ setting, value }) => void change(menu, setting, value)),
    )
  const busy = off ?? (state === 'Saving' ? 'Saving' : undefined)
  const sum = changedOf(all.mods)
  const kept = all.mods.flatMap(({ pages }) =>
    pages.flatMap(({ settings }) => settings.filter(({ kept }) => kept)),
  )
  const isIn = !!saves && saves.engine !== 'ready'
  const running = isIn && saves.on
  const troubled =
    running &&
    (saves.others.length > 0 ||
      saves.lacks.length > 0 ||
      saves.engine === 'old' ||
      kept.some(({ failed }) => failed))
  /** The switch in the head: for everything, or for the open mod. */
  const every = onSaves
    ? isIn
      ? { name: '', on: saves.on }
      : undefined
    : running && open && (open.menu.leftOut || inASave(open.menu))
      ? { name: open.menu.name, on: !open.menu.leftOut }
      : undefined
  /** Settings in files are the same for all saves. For those in a save, there is a switch. */
  const counts =
    open && open.menu.pages.some(({ settings }) => settings.some(isInAFile))
      ? 'Counts in every save'
      : undefined
  const title = onKeys
    ? 'All keys'
    : onChanged
      ? 'Changed'
      : onEarlier
        ? 'Earlier changes'
        : onSaves
          ? 'In every save'
          : onFresh
            ? 'New from updates'
            : onTheirs
              ? 'From another profile'
              : open && plain(open.menu.title)
  return (
    <Bench
      title="Mod settings"
      close={close}
      note={children}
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
              {...hint(
                'Put everything back as it was when this window opened, also what you reset',
              )}
              onClick={() =>
                undo.forEach(({ menu, setting, was }) => void change(menu, setting, was))
              }
            >
              Undo {count(undo.length, 'change')}
            </button>
          )}
          <button
            className="at-btn t-strong"
            disabled={!!off || state === 'Saving'}
            {...hint(
              'Your settings are already saved. This puts them, and your choices in the tools for outfits and NPCs, into one mod that a collection can bring to others.',
            )}
            onClick={() => void makeMod()}
          >
            Make a mod to share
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
            {allKeys.count > 0 && pinned && (
              <RailLine
                name="All keys"
                icon="key"
                about="The keys of all mods, first those that do more than one thing"
                here={onKeys}
                worst={allKeys.parts.some(({ lines }) => lines.some(isTwice)) ? TWICE : undefined}
                end={allKeys.count.toLocaleString('en-US')}
                go={() => goTo(KEYS)}
              />
            )}
            {saves && pinned && (
              <RailLine
                name="In every save"
                icon="save"
                about="For mods that keep their settings in the save: set them once for all saves"
                here={onSaves}
                worst={troubled ? NOT_SET : undefined}
                end={running ? kept.length.toLocaleString('en-US') : 'Off'}
                go={() => goTo(SAVES)}
              />
            )}
            {fresh.length > 0 && pinned && (
              <RailLine
                name="New from updates"
                icon="downloads"
                about="What an update of a mod changed, and you never did"
                here={onFresh}
                end={leftOf(fresh).toLocaleString('en-US')}
                go={() => goTo(FRESH)}
              />
            )}
            {changed.mods.length > 0 && pinned && (
              <RailLine
                name="Changed"
                icon="changed"
                about="All settings that are not as their mods brought them"
                here={onChanged}
                end={changed.total.toLocaleString('en-US')}
                go={() => goTo(CHANGED)}
              />
            )}
            {earlier.length > 0 && pinned && (
              <RailLine
                name="Earlier changes"
                icon="earlier"
                about="What you changed here before, the newest first"
                here={onEarlier}
                end={earlier.filter(({ differs }) => differs).length.toLocaleString('en-US')}
                go={() => goTo(EARLIER)}
              />
            )}
            {others.length > 0 && pinned && (
              <RailLine
                name="From another profile"
                icon="profiles"
                about="What is set differently in your other profiles"
                here={onTheirs}
                go={() => goTo(THEIRS)}
              />
            )}
            {found.length > 0 && (
              <div className="cats">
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
                      <div
                        className="pages"
                        role="group"
                        aria-label={'Pages of ' + plain(menu.title)}
                      >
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
            )}
          </div>
          {all.problems.length > 0 && (
            <p className="t-small muted" tabIndex={0} {...hint(all.problems.join('\n'))}>
              {count(all.problems.length, 'file')} cannot be read
            </p>
          )}
        </>
      }
      head={
        <>
          <h2 className="t-strong">{title ?? 'Settings'}</h2>
          {counts && (
            <div className="every">
              <span className="t-small muted">{counts}</span>
            </div>
          )}
          {every && (
            <div className="every">
              {!onSaves && <span className="t-small muted">In every save</span>}
              <Switch
                label={onSaves ? 'In every save' : title + ' in every save'}
                on={every.on}
                disabled={!!off || state === 'Saving'}
                set={(on) => void inSaves({ kind: 'keep', name: every.name, id: '', on })}
              />
            </div>
          )}
        </>
      }
    >
      {/* A new one for each page, so that it starts at its top. */}
      <section
        className="at-pane at-mcm"
        aria-label={title}
        key={
          onKeys || onChanged || onEarlier || onSaves || onFresh || onTheirs
            ? chosen
            : open?.menu.name + '\n' + pages.indexOf(page!)
        }
      >
        {onChanged ? (
          changed.mods.map(({ menu, settings }) => (
            <Settings key={menu.name} settings={settings} above={plain(menu.title)}>
              {(setting) => {
                const was = first.get(idOf(menu, setting))
                const now = was === undefined || was === valueOf(menu, setting)
                const { default: brought } = setting
                const note = (!now || brought !== null) && (
                  <>
                    {!now && (
                      <>
                        Was <Shown {...{ setting }} value={was} />
                        {brought !== null && '. '}
                      </>
                    )}
                    {brought !== null && (
                      <>
                        From the mod: <Shown {...{ setting }} value={brought} />
                      </>
                    )}
                  </>
                )
                return rowOf(menu, setting, { note })
              }}
            </Settings>
          ))
        ) : onEarlier ? (
          <Group title="">
            {earlier.map(({ menu, setting, before }) => {
              const note = (
                <>
                  {plain(menu.title) + '\n'}
                  Was <Shown {...{ setting }} value={before.value} /> until {moment(before.at)}
                </>
              )
              return rowOf(menu, { ...setting, help: '' }, { before, note })
            })}
          </Group>
        ) : onKeys ? (
          allKeys.parts.map(({ title, lines }, i) => (
            <Group
              key={i}
              title={
                title === TWICE_NOW && !lines.some(isTwice)
                  ? 'Keys that did more than one thing'
                  : title
              }
            >
              {lines.map(({ menu, setting }) => {
                const help = [plain(menu.title), plain(setting.help)].filter(Boolean).join('\n')
                return rowOf(menu, { ...setting, help })
              })}
            </Group>
          ))
        ) : onSaves ? (
          <EverySave
            {...{ saves, mods: all.mods, rowOf, supply }}
            page={() =>
              desk
                .ask('runtimePage', { dotnet: false })
                .catch((err) => setError(failure(err).message))
            }
            off={busy}
            held={deploy.off}
            change={(change) => void inSaves(change)}
          />
        ) : onFresh ? (
          <Take
            {...{ rowOf, from: fresh }}
            off={busy}
            title={
              leftOf(fresh)
                ? `${count(leftOf(fresh), 'setting')} with a new value`
                : 'All new values are in use'
            }
            about="An update of the mod brought it. You never changed these, so they still have the old one."
            all={() => takeAll(fresh)}
          />
        ) : onTheirs ? (
          <Compare
            {...{ others, source, different, rowOf }}
            off={busy}
            read={!!theirs || !!error}
            choose={setSource}
            all={() => takeAll(different)}
          />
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
            {running && !open.menu.leftOut && inASave(open.menu) && (
              <p className="t-small muted">
                What stands here is from the save that you played last. What you change is set in
                every save.
              </p>
            )}
            {open.menu.leftOut && (
              <p className="t-small muted">These settings stay as each save has them.</p>
            )}
          </>
        ) : (
          <p className="t-body">No settings match.</p>
        )}
      </section>
    </Bench>
  )
}

const isInAFile = ({ place, value }: ModSetting) =>
  place !== 'game' && place !== 'save' && value !== null
const inASave = ({ pages }: ModMenu) =>
  pages.some(({ settings }) => settings.some(({ place, kept }) => place === 'save' || kept))

const LACKS: Record<Saves['lacks'][number], string> = {
  skyrim: 'It needs Skyrim 1.6.1170 or newer, and yours is older.',
  skyui: 'It needs SkyUI, which has the menus of these mods.',
  library: 'It needs Address Library with the file for your version of Skyrim.',
  runtime:
    'It needs the newest Visual C++ Redistributable for x64. Without it, Skyrim can crash at the start.',
}
/** What is set in every save, and what could not be. */
function EverySave({
  saves,
  mods,
  rowOf,
  supply,
  page,
  off,
  held,
  change,
}: {
  saves: Saves
  mods: ModMenu[]
  rowOf: (menu: ModMenu, setting: ModSetting) => ReactNode
  supply: Props['supply']
  /** Opens the one of Microsoft with its runtime. */
  page: () => void
  off?: string
  /** Why nothing can be deployed now. */
  held?: string
  change: (change: InSaves) => void
}) {
  const why = off ?? held ?? (saves.lacks.length ? 'Something is missing for it' : undefined)
  const add = (label: string) => (
    <button
      className={'at-btn t-strong' + (saves.lacks.length ? '' : ' primary')}
      disabled={!!why}
      {...hint(why ?? 'Add a small mod to this profile and deploy it')}
      onClick={() => change({ kind: 'add' })}
    >
      {label}
    </button>
  )
  const lacks = saves.lacks.map((what) => (
    <div className="lack" key={what}>
      <p className="t-body warning">{LACKS[what]}</p>
      {what === 'skyui' && supply(12604, 'SkyUI')}
      {what === 'library' && supply(32444, 'Address Library')}
      {what === 'runtime' && (
        <button className="at-btn t-strong primary" onClick={page}>
          Open Microsoft’s page
        </button>
      )}
    </div>
  ))
  if (saves.engine === 'ready')
    return (
      <div className="first">
        <p className="t-body">
          Many mods keep their settings in the save. A new character starts without them, and you
          set everything again.
        </p>
        <p className="t-body">
          Turn this on, and Atrium remembers what you change in the menus in the game. It sets that
          in all your saves, also for a new character.
        </p>
        {lacks}
        {add('Turn on')}
      </div>
    )
  if (!saves.on)
    return (
      <p className="t-body">
        Off. All settings stay as each save has them. Atrium still knows what you chose.
      </p>
    )
  const rows = mods.flatMap((menu) => {
    const settings = menu.pages.flatMap(({ settings }) => settings)
    const kept = settings.filter(({ kept }) => kept !== undefined)
    return kept.length ? [{ menu, kept }] : []
  })
  const failed = rows.flatMap(({ menu, kept }) =>
    kept.filter(({ failed }) => failed).map((setting) => ({ menu, setting })),
  )
  const names = (some: ModMenu[]) => list(some.map(({ title }) => plain(title)))
  const silent = mods.filter(({ silent, leftOut }) => silent && !leftOut)
  const leftOut = mods.filter(({ leftOut }) => leftOut)
  return (
    <>
      {lacks.length > 0 && <div className="first">{lacks}</div>}
      {saves.engine === 'old' && (
        <div className="first">
          <p className="t-body">Atrium has a newer version of the small mod that does this.</p>
          {add('Update')}
        </div>
      )}
      {saves.others.length > 0 && (
        <p className="t-body warning">
          {list(saves.others)} also sets settings when you load a save, so Atrium sets none. Turn
          off one of them.
        </p>
      )}
      {!saves.seen && (
        <p className="t-body">
          Start Skyrim and load a save. Atrium then knows the menus and shows their settings here.
        </p>
      )}
      {failed.length > 0 && (
        <Group title="Not set the last time">
          {failed.map(({ menu, setting }) =>
            rowOf(menu, { ...setting, help: [plain(menu.title), setting.help].join('\n').trim() }),
          )}
        </Group>
      )}
      <Part
        title="From one save to all others"
        about={
          saves.take
            ? 'Start Skyrim and load that save. All its settings then count in the others too.'
            : 'Does one save have everything as you like it? Its settings can count in all others.'
        }
        aside={
          <Tool
            pressed={saves.take}
            disabled={!!off}
            onClick={() => change({ kind: 'take', on: !saves.take })}
          >
            Use the next save I load
          </Tool>
        }
      />
      {rows.map(({ menu, kept }) => {
        const fine = kept.filter(({ failed }) => !failed)
        return (
          fine.length > 0 && (
            <Settings key={menu.name} settings={fine} above={plain(menu.title)}>
              {(setting) => rowOf(menu, setting)}
            </Settings>
          )
        )
      })}
      {saves.seen && !rows.length && (
        <p className="t-body">
          Nothing yet. Change a setting in the game or here, and it is set in all your saves.
        </p>
      )}
      {silent.length > 0 && (
        <p className="t-small muted">
          Did not answer in the game, so nothing was set there: {names(silent)}
        </p>
      )}
      {leftOut.length > 0 && (
        <p className="t-small muted">Stay as each save has them: {names(leftOut)}</p>
      )}
    </>
  )
}

/** Values from somewhere else beside the own ones. */
type Offers = { menu: ModMenu; lines: { setting: ModSetting; value: Value; same: boolean }[] }[]
const leftOf = (from: Offers) =>
  from.reduce((sum, { lines }) => sum + lines.filter(({ same }) => !same).length, 0)

/** Settings that can have another value, one after the other or all at once. */
function Take({
  title,
  about,
  from,
  off,
  rowOf,
  all,
}: {
  title: string
  about: string
  from: Offers
  off?: string
  rowOf: (menu: ModMenu, setting: ModSetting, more: { use: Value }) => ReactNode
  all: () => void
}) {
  return (
    <>
      <Part
        title={title}
        about={about}
        aside={
          <Tool disabled={!!off || !leftOf(from)} onClick={all}>
            Use all
          </Tool>
        }
      />
      {from.map(({ menu, lines }) => (
        <Settings
          key={menu.name}
          settings={lines.map(({ setting }) => setting)}
          above={plain(menu.title)}
        >
          {(setting) =>
            rowOf(menu, setting, { use: lines.find((line) => line.setting === setting)!.value })
          }
        </Settings>
      ))}
    </>
  )
}

/** What is set differently in another profile, to take it over. */
function Compare({
  others,
  source,
  different,
  read,
  rowOf,
  off,
  choose,
  all,
}: {
  others: Profile[]
  source?: string
  different: Offers
  /** Whether the settings of the other profile are here. */
  read: boolean
  choose: (id: string) => void
} & Pick<ComponentProps<typeof Take>, 'rowOf' | 'off' | 'all'>) {
  const name = others.find(({ id }) => id === source)?.name
  const left = leftOf(different)
  return (
    <>
      {others.length > 1 && (
        <div className="from" role="group" aria-label="Profile">
          {others.map(({ id, name }) => (
            <Tool key={id} pressed={id === source} onClick={() => choose(id)}>
              {name}
            </Tool>
          ))}
        </div>
      )}
      {!name ? (
        <p className="t-body">Choose a profile to see what is set differently there.</p>
      ) : !read ? (
        <p className="t-body">Reading the settings of {name}</p>
      ) : !different.length ? (
        <p className="t-body">{name} has no other settings for the mods of this profile.</p>
      ) : (
        <Take
          {...{ rowOf, off, all }}
          from={different}
          title={
            left
              ? `${count(left, 'setting')} of ${name} ${left > 1 ? 'are' : 'is'} different`
              : `As in ${name} now`
          }
          about="Here you see your own. The button beside each one says what it is there."
        />
      )}
    </>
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
  idle?: string
  set: (value: Value) => void
}
function Row({
  first,
  use,
  note,
  error,
  also,
  idle,
  set,
  keep,
  ...control
}: Omit<Control, 'id' | 'set' | 'idle'> & {
  /** What it was before it changed here. */
  first: Value | undefined
  /** What another profile has there. */
  use?: Value
  /** What it was before, or what the mod has. */
  note?: ReactNode
  error?: string
  /** What else the same key does. */
  also?: ReactNode
  /** Why it does nothing now. */
  idle?: string
  set: (value: Value, reset?: boolean) => void
  /** Whether it is set in every save. */
  keep: (on: boolean) => void
}) {
  const { setting, value, disabled } = control
  const id = useId()
  const name = nameOf(setting)
  const help = joined(plain(setting.help))
  const [open, setOpen] = useState(false)
  const changed = first !== undefined && first !== value
  const fixed = setting.place === 'game' || value === null
  const other = !changed && setting.default !== null && setting.default !== value
  return (
    <li data-changed={changed || undefined}>
      <div>
        <Icon name={ICONS[setting.kind]} className="kind" />
        <label
          className="t-body"
          htmlFor={fixed ? undefined : id}
          {...hint(
            setting.place === 'save' || name === plain(setting.title)
              ? undefined
              : `In its file: ${setting.id}`,
          )}
        >
          {name}
        </label>
        {(note || help) && (
          <span
            className="t-small muted"
            id={id + 'help'}
            data-short={(help.length > LONG && !open) || undefined}
          >
            {note}
            {note && help && '\n'}
            {help}
          </span>
        )}
        {help.length > LONG && (
          <button
            className="more t-small"
            aria-expanded={open}
            aria-label={(open ? 'Less about ' : 'More about ') + name}
            onClick={() => setOpen(!open)}
          >
            {open ? 'Less' : 'More'}
          </button>
        )}
        {setting.missing && <span className="t-small muted">New in this version of the mod</span>}
      </div>
      {fixed ? (
        <span
          className="t-small muted"
          tabIndex={setting.why ? 0 : undefined}
          {...hint(setting.why)}
        >
          Only in the game
        </span>
      ) : (
        <Field
          {...control}
          {...{ id, set, idle }}
          told={!!(note || help)}
          disabled={disabled || !!idle}
        />
      )}
      {use !== undefined ? (
        <Tool
          className="kept"
          label={`Use ${inWords(setting, use)} for ${name}`}
          title={inWords(setting, use)}
          pressed={use === value}
          disabled={disabled || use === value}
          onClick={() => set(use)}
        >
          <span>
            Use <Shown {...{ setting }} value={use} short />
          </span>
        </Tool>
      ) : (
        setting.kept !== undefined && (
          <Tool
            className="kept"
            label={`${name} in every save`}
            title={setting.kept ? 'Leave it as each save has it' : 'Set it in all your saves'}
            pressed={setting.kept}
            disabled={disabled}
            onClick={() => keep(!setting.kept)}
          >
            In every save
          </Tool>
        )
      )}
      {/* It would do the same as the button for the new value. */}
      {!fixed && (changed || (other && use !== setting.default)) && (
        <Tool
          label={(changed ? 'Undo ' : 'Reset ') + name}
          title={
            changed
              ? undefined
              : setting.place === 'save'
                ? 'Go back to what it was before'
                : 'Go back to the default of the mod'
          }
          disabled={disabled}
          onClick={() => (changed ? set(first) : set(setting.default, true))}
        >
          {changed ? 'Undo' : 'Reset'}
        </Tool>
      )}
      {also && <p className="t-small warning">{also}</p>}
      {idle && !fixed && (
        <p className="t-small muted" id={id + 'idle'}>
          {idle}
        </p>
      )}
      {setting.failed && <p className="t-small warning">Not set. {setting.failed}</p>}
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

function Field({ id, setting, value, disabled, idle, told, set }: Control & { told: boolean }) {
  const [draft, setDraft] = useState(String(value))
  /** Somebody wants a number that has no name. */
  const [other, setOther] = useState(false)
  useEffect(() => setDraft(String(value)), [value])
  const name = nameOf(setting)
  const about = [told && id + 'help', idle && id + 'idle'].filter(Boolean)
  const says = { id, disabled, 'aria-describedby': about.join(' ') || undefined }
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
      autoFocus={other}
      onBlur={() => {
        setOther(false)
        if (draft !== String(value)) finish(draft)
      }}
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
  const slider = (min: number, max: number, step: number | null) => (
    <div className="two">
      <input
        {...says}
        type="range"
        {...{ min, max }}
        {...hint(`From ${min} to ${max}`)}
        step={step || 'any'}
        value={draft}
        onChange={(e) => setDraft(e.currentTarget.value)}
        ref={settled(finish)}
      />
      {field({ id: undefined, 'aria-label': name + ', as a number' })}
    </div>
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
      return slider(min, max, step)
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
    case 'number': {
      const { names, limits } = setting
      if (limits && Number(value) >= limits.min && Number(value) <= limits.max)
        return slider(limits.min, limits.max, limits.step)
      if (other || !names?.some(([number]) => number === value)) return field()
      return (
        <select
          {...says}
          value={String(value)}
          onChange={({ currentTarget: { value } }) => (value ? set(Number(value)) : setOther(true))}
        >
          {names.map(([number, name]) => (
            <option key={number} value={number}>
              {name}
            </option>
          ))}
          <option value="">Another number</option>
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

function Key({ id, setting, value, disabled, set, name }: Control & { name: string }) {
  const [waiting, setWaiting] = useState(false)
  const [unknown, setUnknown] = useState(false)
  const now = keyName(Number(value))
  const none = !(Number(value) > 0)
  // MCM Helper and SkyUI count -1 as no key, and most files of plugins 0.
  const nothing = setting.place === 'plugin' || setting.id.startsWith('u') ? 0 : -1
  return (
    <div className="keys">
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
            'Press a key, Esc to cancel'
          )
        ) : none ? (
          'Set a key'
        ) : (
          <>
            <kbd>{now}</kbd> Change
          </>
        )}
      </button>
      {!none && setting.place !== 'save' && (
        <Tool
          label={'No key for ' + name}
          title="No key"
          disabled={disabled}
          onClick={() => set(nothing)}
        >
          <Icon name="cross" />
        </Tool>
      )}
    </div>
  )
}
