import { useEffect, useMemo, useRef, useState } from 'react'
import { Icon } from '../icons'
import type { Desk } from '../requests'
import type { Needed, Save } from '../saves'
import type { Profile, Target } from '../types'
import { turnedOn } from './changes'
import { Confirm, Dialog, Menu, type MenuAt } from './Dialog'
import { failure } from './failure'
import { bytes } from './format'
import { hint } from './Hint'
import { useList, type Column } from './List'
import { Sign, type Shown } from './Mods'
import { useSelect } from './select'
import { Tool } from './Toolbar'
import { count, moment } from './words'

const columns: Column<Save>[] = [
  { label: 'Save', find: 'Search saves', value: (save) => save.details?.character ?? save.file },
  { label: 'Place', value: (save) => save.details?.place },
  { label: 'Played', value: (save) => save.details?.played },
  { label: 'Saved', home: true },
  { label: 'Plugins', tip: 'Plugins that are missing now', value: missing },
]
/** Those with the most come first. */
function missing({ details }: Save) {
  return details?.missing.length ? -details.missing.length : undefined
}
const text = ({ file, details }: Save) =>
  details ? [file, details.character, details.place].join('\n') : file
/** 012.34.56 as "12:34" */
const played = (time: string) => time.replace(/^0+(?=\d)/, '').replace(/\.(\d+).*$/, ':$1')

/** The saved games of the open profile. */
export function Saves({
  desk,
  reaches,
  save,
  importSaves,
  close,
  ...shown
}: Shown & {
  desk: Desk
  /** Whether a deploy goes to Skyrim itself. */
  reaches: boolean
  save: () => Promise<Target>
  importSaves: () => Promise<unknown>
  close: () => void
}) {
  const { data, profile, report } = shown
  const [saves, setSaves] = useState<Save[]>()
  const [own, setOwn] = useState<boolean>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [told, setTold] = useState('')
  const [turn, setTurn] = useState(0)
  const [menu, setMenu] = useState<MenuAt>()
  const [removing, setRemoving] = useState(false)
  const analysis = report?.analysis?.id
  // The new ones of the last run come back once Atrium has recorded it.
  useEffect(() => {
    const sub = desk.runs((ended) => ended && setTurn((n) => n + 1))
    return () => void sub.then((stop) => stop())
  }, [desk])
  useEffect(() => {
    let wanted = true
    let later: ReturnType<typeof setTimeout>
    const stop = () => {
      wanted = false
      clearTimeout(later)
    }
    if (!report) return stop
    setError('')
    if (analysis === undefined) {
      setError('The winners you picked go round in a circle. Change them in Conflicts first.')
      return stop
    }
    const target = { id: profile.id, revision: report.revision }
    Promise.all([
      desk.ask('ownSaves', { profileId: profile.id }),
      desk.saves(analysis, target),
    ]).then(
      ([own, saves]) => {
        if (!wanted) return
        setOwn(own)
        setSaves(saves)
      },
      (err) => {
        if (!wanted) return
        const { code, message } = failure(err)
        // Atrium itself is busy for a moment, most often with the saves of the last run.
        if (code === 'LIBRARY_BUSY') later = setTimeout(() => setTurn((n) => n + 1), 1000)
        else setError(message)
      },
    )
    return stop
  }, [desk, report, analysis, turn])
  const list = useList('saves', columns, saves ?? none, text)
  const table = useRef<HTMLDivElement>(null)
  const ids = useMemo(() => list.shown.map(({ file }) => file), [list.shown])
  const select = useSelect(table, ids)
  const files = [...select.chosen]
  const one = files.length === 1 ? list.shown.find(({ file }) => file === files[0]) : undefined
  async function run(work: () => Promise<string | void>) {
    setBusy(true)
    setError('')
    setTold('')
    try {
      setTold((await work()) ?? '')
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }
  const others = data.profiles.filter(({ id }) => id !== profile.id)
  const copy = ({ id, name, revision }: Profile) =>
    void run(async () => {
      await desk.ask('copySaves', { from: await save(), files, to: { id, revision } })
      return `Copied ${count(files.length, 'save')} to ${name}`
    })
  const remove = () =>
    void run(async () => {
      await desk.ask('removeSaves', { target: await save(), files })
      setTurn((n) => n + 1)
      return `Removed ${count(files.length, 'save')}`
    }).then(() => setRemoving(false))
  return (
    <Dialog
      title={'Saves of ' + profile.name}
      className="at-saves at-clean"
      locked={busy}
      close={close}
    >
      <button
        className="pickrow"
        role="checkbox"
        aria-checked={!!own}
        disabled={own === undefined || busy}
        onClick={() =>
          void run(async () => {
            await desk.ask('setOwnSaves', { target: await save(), own: !own })
            setOwn(!own)
          })
        }
      >
        <span className="tick">{own && <Icon name="check" />}</span>
        <span className="t-body">Only this profile sees its saves</span>
      </button>
      {own !== undefined && (!own || !reaches) && (
        <p className={'t-small ' + (reaches ? 'muted' : 'warning')}>
          {reaches
            ? 'Skyrim shows the saves that all other profiles share, and not the ones below.'
            : 'Atrium does not give saves to Skyrim yet.'}
        </p>
      )}
      <div className="bar">
        <span className="t-small muted" role="status">
          {told ||
            (saves && (files.length ? `${files.length} selected` : count(ids.length, 'save')))}
        </span>
        <Tool
          off={others.length ? undefined : 'There is no other profile'}
          disabled={!files.length || busy}
          onClick={(e) => setMenu({ anchor: e.currentTarget })}
        >
          Copy to
        </Tool>
        <Tool disabled={!files.length || busy} onClick={() => setRemoving(true)}>
          Remove
        </Tool>
      </div>
      {saves?.length ? (
        <div
          ref={table}
          role="grid"
          aria-label="Saves"
          aria-multiselectable
          className="at-sheet table at-mods"
          style={list.style}
          onKeyDown={(e) => {
            // Without a selection, Escape closes the window.
            if (e.key !== 'Escape' || files.length) select.onKeyDown(e)
          }}
        >
          {list.head}
          {list.shown.map((save) => (
            <Line
              key={save.file}
              save={save}
              picked={select.chosen.has(save.file)}
              start={save.file === select.start}
              pick={select.pick}
            />
          ))}
          {!list.shown.length && <p className="at-none t-small">No saves match.</p>}
        </div>
      ) : (
        <div className="none t-body" aria-busy={!saves && !error}>
          {saves ? (
            <>
              This profile has no saves.
              <button
                className="at-btn t-strong"
                disabled={busy}
                onClick={() =>
                  void run(async () => {
                    await importSaves()
                    setTurn((n) => n + 1)
                  })
                }
              >
                Import
              </button>
            </>
          ) : (
            !error && 'Reading the saves'
          )}
        </div>
      )}
      {one && (one.details?.missing.length || one.problem) ? (
        <Missing key={one.file} {...{ ...shown, desk, save, close }} of={one} />
      ) : null}
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      <footer>
        {error && !saves && (
          <button className="at-btn t-strong" onClick={() => setTurn((n) => n + 1)}>
            Try again
          </button>
        )}
        <button className="at-btn t-strong primary" disabled={busy} onClick={close}>
          Done
        </button>
      </footer>
      {menu && (
        <Menu
          at={menu}
          label="Copy to"
          close={() => setMenu(undefined)}
          items={others.map((other) => ({ label: other.name, go: () => copy(other) }))}
        />
      )}
      {removing && (
        <Confirm
          title={`Remove ${count(files.length, 'save')}?`}
          action="Remove"
          busy={busy}
          error=""
          go={remove}
          close={() => setRemoving(false)}
        >
          {files.length === 1 ? 'It moves' : 'They move'} to the folder “removed” of this profile,
          which only keeps the last ones.
        </Confirm>
      )}
    </Dialog>
  )
}
const none: Save[] = []

function Line({
  save: { file, time, bytes: size, details, problem },
  picked,
  start,
  pick,
}: {
  save: Save
  picked: boolean
  start: boolean
  pick: ReturnType<typeof useSelect>['pick']
}) {
  const gone = details?.missing.length ?? 0
  return (
    <div
      role="row"
      className="at-mod"
      data-id={file}
      tabIndex={start ? 0 : -1}
      aria-selected={picked}
      onClick={(e) => pick(file, e)}
    >
      <span role="gridcell" data-hint={`${file}, ${bytes(size)}`}>
        <b className="t-strong">{details ? details.character : file}</b>
        {details && <span className="t-small muted"> Level {details.level}</span>}
      </span>
      <span role="gridcell" className="t-small" data-hint={details?.place}>
        {details?.place}
      </span>
      <span role="gridcell" className="t-num">
        {details && played(details.played)}
      </span>
      <span role="gridcell" className="t-small">
        {time > 0 && moment(time * 1000)}
      </span>
      <span role="gridcell" className="t-small">
        {problem ? (
          <Sign name="warning" className="warning" text={problem} />
        ) : gone ? (
          <span className="warning">{gone.toLocaleString('en-US')} missing</span>
        ) : (
          details?.plugins.toLocaleString('en-US')
        )}
      </span>
    </div>
  )
}

/** What a save needs that Skyrim would not load now, and what has it. */
function Missing({
  desk,
  save,
  of,
  profile,
  variants,
  plugins,
  change,
  go,
  close,
}: Shown & { desk: Desk; save: () => Promise<Target>; of: Save; close: () => void }) {
  const [needed, setNeeded] = useState<Needed[]>()
  const [error, setError] = useState('')
  useEffect(() => {
    if (!of.details) return
    let wanted = true
    save()
      .then((target) => desk.ask('neededBySave', { target, file: of.file }))
      .then(
        (needed) => wanted && setNeeded(needed),
        (err) => wanted && setError(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [of])
  if (of.problem) return <p className="t-small warning">{of.problem}</p>
  /** The mod is on, and only the plugin is off. */
  const alone = ({ name }: Needed) =>
    plugins?.find((p) => p.name.toLowerCase() === name.toLowerCase() && !p.modOff)
  const off = needed?.filter((plugin) => !alone(plugin) && plugin.mods.length) ?? []
  const single = needed?.map(alone).find((plugin) => plugin)
  const mods = new Set(off.map(({ mods }) => variants.get(mods[0])?.modId))
  function turnOn() {
    let { rows } = profile
    for (const { mods } of off) rows = turnedOn(rows, mods, variants)
    change({ rows })
  }
  return (
    <section className="needs" aria-label="Missing plugins" aria-busy={!needed && !error}>
      <div>
        <b className="t-strong">Skyrim would not load these</b>
        {single && (
          <Tool
            onClick={() => {
              close()
              go('plugins', single.variantId ?? undefined)
            }}
          >
            Show in Plugins
          </Tool>
        )}
        {off.length > 0 && (
          <button className="at-use t-small" onClick={turnOn}>
            Enable {count(mods.size, 'mod')}
          </button>
        )}
      </div>
      <ul className="at-facts">
        {(needed ?? of.details!.missing.map((plugin) => ({ ...plugin, mods: [] }))).map(
          (plugin) => {
            const mod = variants.get(plugin.mods[0])
            const about = !needed
              ? ''
              : alone(plugin)
                ? 'Off in Plugins'
                : mod
                  ? `In ${mod.name} ${mod.version}`
                  : 'Not in your library'
            return (
              <li key={plugin.name}>
                <span className="t-path" data-hint={plugin.name}>
                  {plugin.name}
                </span>
                <span className="t-small muted" {...hint(about)}>
                  {about}
                </span>
              </li>
            )
          },
        )}
      </ul>
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
    </section>
  )
}
