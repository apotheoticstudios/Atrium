import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { LaunchAction, LaunchState, Tool } from '../launcher'
import type { Desk, Lack, Program, Programs } from '../requests'
import type { Row, Target, Variant } from '../types'
import { Bar } from './Dialog'
import { failure } from './failure'
import { byVersion } from './format'
import { hint } from './Hint'
import type { Note } from './Notice'
import { useTask, type Task } from './task'
import { Icon } from '../icons'
import { count, fileName, list } from './words'

/** Whether a version in the library is a tool such as SSEEdit, which no profile can have. */
export const isProgram = ({ id }: { id: string }) => id.startsWith('tool-')

const KINDS = ['xedit', 'dyndolod', 'texgen']
const isOurs = ({ kind }: Tool) => KINDS.includes(kind ?? '')

type Words = { status: string; title: string; text: string; page?: number; runtime?: string }
/** What a tool lacks before it should run. */
export const LACKS: Record<Lack, Words> = {
  visual: {
    status: 'Needs Visual C++',
    title: 'needs Visual C++',
    text: 'The Visual C++ Redistributable for x64 is not on this PC.',
    runtime: 'visual',
  },
  dotnet: {
    status: 'Needs .NET 10',
    title: 'needs .NET 10',
    text: 'The .NET Desktop Runtime 10 for x64 is not on this PC.',
    runtime: 'dotnet',
  },
  resources: {
    status: 'Needs Resources SE',
    title: 'needs DynDOLOD Resources SE',
    text: 'DynDOLOD Resources SE is not on in this profile.',
    page: 52897,
  },
  dll: {
    status: 'Needs DLL NG',
    title: 'needs DynDOLOD DLL NG',
    text: 'DynDOLOD DLL NG is not on in this profile.',
    page: 97720,
  },
  texgen: {
    status: 'Run TexGen first',
    title: 'Run TexGen first',
    text: 'DynDOLOD works with the output of TexGen, which this profile does not have or has off.',
  },
  deploy: {
    status: 'Deploy first',
    title: 'Deploy first',
    text: 'The output of TexGen is not in the game folder yet.',
  },
}
/** What each kind of offer is called, and its folder. */
const plural = (kind: string) => kind === 'dyndolod'

/** Tools that come in an archive but get a folder of their own: SSEEdit, and DynDOLOD with TexGen. */
export function usePrograms({
  desk,
  launch,
  profile,
  variants,
  free,
  note,
  asked,
  answer,
  show,
  act,
  start,
  rows,
  turnOff,
  deploy,
  browse,
}: {
  desk: Desk | undefined
  /** Only once it is about the open profile. */
  launch: LaunchState | undefined
  profile: Target | undefined
  variants: Variant[]
  /** Nothing else is done, and neither Skyrim nor a tool runs. */
  free: boolean
  note: Note | null
  /** The versions that somebody answered about. */
  asked: string[]
  answer: (id: string) => void
  show: (note: Note | null | ((note: Note | null) => Note | null)) => void
  act: (action: LaunchAction) => Promise<LaunchState | null>
  /** Runs a tool right away. */
  start: (id: string) => unknown
  rows: () => Row[]
  turnOff: (variantId: string) => void
  deploy: (after: () => unknown) => unknown
  browse: (page: number) => void
}) {
  const [all, setAll] = useState<Programs>()
  const task = useTask(desk)
  const question = useRef<Note | null>(null)
  const tools = launch?.tools
  const any = variants.some(isProgram) || !!tools?.some(isOurs)
  const { id, revision } = profile ?? {}
  const look = useCallback(
    () => desk!.ask('programs', { target: { id, revision } }),
    [desk, id, revision],
  )
  useEffect(() => {
    if (!desk || !id || !any || !tools) return setAll(undefined)
    let wanted = true
    look().then(
      (next) => wanted && setAll(next),
      () => {
        // The next change asks again.
      },
    )
    return () => {
      wanted = false
    }
  }, [desk, id, any, tools, variants, look])

  /** The newest version of each, without those that are older than what is set up. */
  const offers = useMemo(() => {
    const best = new Map<string, Program>()
    for (const offer of all?.offers ?? []) {
      const than = best.get(offer.kind)?.version ?? offer.from
      if (than == null || byVersion(offer.version, than) > 0) best.set(offer.kind, offer)
    }
    return [...best.values()]
  }, [all])

  const fail = (title: string, err: unknown, actions?: Note['actions']) =>
    show({ kind: 'cross', title, text: failure(err).message, actions })
  /** With `choose`, the user picks the folder. */
  async function setUp(offer: Program, choose = !offer.folder) {
    answer(offer.id)
    show(null)
    const { name, version, from } = offer
    try {
      const ask = { id: offer.id, choose }
      const done = await task.run(() => desk!.ask('setUpProgram', ask))
      if (!done) return
      await act({ type: 'status' })
      const { folder, left } = done
      show({
        kind: 'check',
        title: from ? `Updated ${name} to ${version}` : `Set up ${name}`,
        text: left.length
          ? `${count(left.length, 'file')} with your settings did not come along, because this version has other settings: ${list(left.map(fileName), 3)}. The old folder still has ${left.length > 1 ? 'them' : 'it'}.`
          : `${plural(offer.kind) ? 'They are' : 'It is'} in ${folder}.`,
        files: left.length > 3 ? left : undefined,
      })
    } catch (err) {
      const { code } = failure(err)
      if (code === 'CANCELLED') return
      const place = code === 'TOOL_PLACE'
      fail(`Can’t ${from ? 'update' : 'set up'} ${name}`, err, [
        {
          label: place ? 'Choose folder' : 'Try again',
          go: () => void setUp(offer, place || choose),
        },
      ])
    }
  }

  // Asks once for each version. Only an answer counts.
  const latest = useRef(setUp)
  latest.current = setUp
  useEffect(() => {
    const offer = offers.find(({ id }) => !asked.includes(id))
    if (!offer || !free) return show((note) => (note === question.current ? null : note))
    if (note) return
    const { kind, name, version, from, folder } = offer
    const both = plural(kind)
    const later = () => {
      answer(offer.id)
      show(null)
    }
    const what = both ? 'They are programs and not mods' : 'It is a program and not a mod'
    const place = both ? 'they go into their own folder' : 'it goes into its own folder'
    question.current = {
      kind: 'check',
      icon: both ? 'tools' : 'xedit',
      title: from ? `Update ${name}?` : `Set up ${name}?`,
      text: from
        ? `Version ${version} gets a folder of its own. The one of version ${from} stays.`
        : `${what}, so ${place}${folder ? `: ${folder}` : ', which you choose'}.`,
      actions: [
        { label: from ? 'Update' : 'Set up', go: () => void latest.current(offer) },
        { label: 'Not now', go: later },
      ],
      close: later,
    }
    show(question.current)
  }, [offers, asked, free, note, show, answer])

  const named = (kind: string) => tools?.find((tool) => tool.kind === kind)
  /** Runs a tool, or says what it lacks first. */
  async function run(id: string) {
    const tool = tools?.find((tool) => tool.id === id)
    if (!all || !tool || !isOurs(tool)) return start(id)
    let now = all
    try {
      now = await look()
      setAll(now)
    } catch {
      // What was known before has to do.
    }
    const anyway = { label: 'Run anyway', go: () => void start(id) }
    const [lack] = now.lacks[id] ?? []
    const old = now.old[id]
    if (!lack && old && rows().some((row) => row.variantId === old && row.enabled))
      return show({
        kind: 'warning',
        title: `Turn off the old output of ${tool.name}?`,
        text: `${tool.name} must not find it in the game folder. Atrium turns it off, deploys, and then runs ${tool.name}.`,
        actions: [
          {
            label: 'Turn off and run',
            go: () => {
              show(null)
              turnOff(old)
              void deploy(() => start(id))
            },
          },
          anyway,
        ],
      })
    if (!lack) return start(id)
    const { title, text, page, runtime } = LACKS[lack]
    const texgen = named('texgen')
    const way = page
      ? { label: 'Show in Browse', go: () => browse(page) }
      : runtime
        ? {
            label: 'Open Microsoft’s page',
            go: () =>
              void desk!
                .ask('runtimePage', { dotnet: runtime === 'dotnet' })
                .catch((err) => fail('Can’t open the page', err)),
          }
        : lack === 'deploy'
          ? { label: 'Deploy and run', go: () => void deploy(() => start(id)) }
          : texgen && { label: 'Run TexGen', go: () => void run(texgen.id) }
    show({
      kind: 'warning',
      title: page || runtime ? `${tool.name} ${title}` : title,
      text,
      actions: way ? [way, anyway] : [anyway],
    })
  }

  /** Takes a tool off the list, and asks about the folder that Atrium made for it. */
  async function remove({ id, name }: Tool) {
    const own = all && (await desk!.ask('toolFolders', { id }))
    await act({ type: 'removeTool', id })
    if (!own) return
    const { folders, files } = own
    const one = folders.length === 1
    const drop = async () => {
      show(null)
      try {
        await desk!.ask('deleteToolFolders', { folders, files })
        show({
          kind: 'check',
          title: `Deleted the ${one ? 'folder' : 'folders'}`,
          text: list(folders, 3),
        })
      } catch (err) {
        fail(`Can’t delete the ${one ? 'folder' : 'folders'}`, err)
      }
    }
    const more = files.length
      ? ` ${count(files.length, 'file')} in ${one ? 'it' : 'them'} ${files.length > 1 ? 'are' : 'is'} not from Atrium or changed: ${list(files.map(fileName), 3)}.`
      : ''
    show({
      kind: 'warning',
      title: `Delete the ${one ? 'folder' : 'folders'} of ${own.kind === 'dyndolod' ? 'DynDOLOD and TexGen' : name} too?`,
      text: `Atrium made ${list(folders, 3)}.${more}`,
      actions: [
        { label: one ? 'Keep folder' : 'Keep folders', go: () => show(null) },
        { label: one ? 'Delete folder' : 'Delete folders', go: () => void drop() },
      ],
      files: files.length > 3 ? files : undefined,
    })
  }

  return {
    offers,
    setUp,
    run,
    remove,
    task,
    lackOf: (id: string): Words | undefined => {
      const [lack] = all?.lacks[id] ?? []
      return lack && LACKS[lack]
    },
  }
}
export type ProgramsShelf = ReturnType<typeof usePrograms>

/** How far setting up is. */
export function SettingUp({ task }: { task: Task }) {
  const { progress, stopping } = task
  if (!progress) return null
  return (
    <section className="at-note at-adding" aria-label="Setting up a tool">
      <span>
        <Icon name="tools" />
      </span>
      <div>
        <b className="t-strong">Setting up</b>
        <Bar {...progress} />
      </div>
      <button
        className="at-tool x"
        aria-label="Cancel"
        {...hint('Cancel')}
        disabled={stopping || !progress.cancellable}
        onClick={task.stop}
      >
        <Icon name="cross" />
      </button>
    </section>
  )
}
