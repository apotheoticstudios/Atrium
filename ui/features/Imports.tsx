import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { NexusApi } from '../nexus'
import type {
  Choice,
  LibraryApi,
  Metadata,
  NexusSource,
  Offer,
  Profile,
  Progress,
  Target,
  Variant,
  Wizard,
  Workspace,
} from '../types'
import { Icon } from '../icons'
import { Bar } from './Dialog'
import { failure } from './failure'
import { fitting, inferMetadata, isFile, nexusFile, nexusId, sameFile } from './format'
import { hint } from './Hint'
import { Installer } from './Installer'
import type { Assign } from './Library'
import { aboutFile } from './nexus'
import { Names, Notice, type Note } from './Notice'
import { isProgram } from './programs'
import { count } from './words'

/** An archive on its way into the library. */
export type Job = Offer & {
  /** Why it did not get there. */
  failed?: string
  /** Its file is of no use, so only its page can help. */
  damaged?: boolean
}

/** As many archives as Vortex installs at once. Atrium takes fewer on a small PC. */
const AT_ONCE = 5
/** Without its installer, a mod can still be imported whole. */
const WHOLE = ['SCRIPTED_INSTALLER', 'BAD_INSTALLER']
/** An import does not wait longer than this for what Nexus Mods knows. */
const PATIENCE = 4000
/** More failures than this share one notice. */
const FEW = 3
/** How long it says that everything is installed. */
const SEEN = 6000

/** Compares names as the library does. */
const key = (text: string) => text.trim().normalize('NFKC').toLowerCase()
const pageOf = (offer: Offer) => offer.nexus?.modId ?? nexusFile(offer.filename)?.id

type Known = {
  about?: Partial<Metadata>
  source?: NexusSource
  /** The mod in the library that it is a version of, by its `modId`. */
  as?: string
}
/** Asks Nexus Mods what a file is. A ZIP from the website has the number of its mod in its name. */
async function learn(offer: Offer, variants: Variant[], nexus?: NexusApi): Promise<Known> {
  const own = offer.about ?? (offer.nexus && offer.details ? fitting(offer.details) : undefined)
  const known = { about: own, source: offer.nexus, as: offer.as }
  const id = pageOf(offer)
  if (!nexus || !id || (offer.about && offer.as)) return known
  const patience = new Promise<undefined>((resolve) => setTimeout(resolve, PATIENCE))
  // Without a connection, the name of the file has to do.
  const details = await Promise.race([nexus.details(id), patience]).catch(() => undefined)
  if (!details) return known
  const found = details.files.filter((file) =>
    offer.nexus ? file.fileId === offer.nexus.fileId : sameFile(file.filename, offer.filename),
  )
  // Two files from the same minute could both be it.
  const same = found.length === 1 ? found[0] : undefined
  // Nexus Mods knows which file it is a version of, whatever that was called then.
  const files = details.files.filter((f) => f.groupId && f.groupId === same?.groupId)
  const kin = variants.find(
    ({ archive }) => nexusId(archive) === id && files.some((file) => isFile(archive, file)),
  )
  const page = aboutFile(details, same)
  return {
    about: offer.about ?? (same ? page : { ...page, name: own?.name, version: own?.version }),
    source: same ? { modId: id, fileId: same.fileId } : offer.nexus,
    as: offer.as ?? kin?.modId,
  }
}

/** What the library should call a mod. Nobody is asked, and Mods can change all of it later. */
export function detailsOf(offer: Offer, { about, as }: Known, variants: Variant[]): Metadata {
  const page = pageOf(offer)
  const inferred = inferMetadata(offer.filename)
  // An update goes to the mod that the library has already, whatever that is called there.
  const known = variants.find(({ modId, archive }) => {
    if (as) return modId === as
    if (!page || !archive || nexusId(archive) !== page) return false
    return key(inferMetadata(archive.filename).name) === key(inferred.name)
  })
  // Files of different mods can have the same name, such as Patch. The library would take those
  // for versions of one mod.
  const plain = about?.name ?? (inferred.name || 'Unnamed mod')
  const ended = (end?: string) => end && `${plain.slice(0, 61 - end.length)} (${end})`
  const names = [plain, ended(about?.author?.slice(0, 40)), ended(page?.toString())]
  const foreign = ({ name, archive }: Variant, own: string) =>
    key(name) === key(own) && nexusId(archive) && nexusId(archive) !== page
  const free = (own?: string) => !!own && !variants.some((v) => foreign(v, own))
  const name = known?.name ?? ((page ? names.find(free) : undefined) || plain)
  const family = variants.find((v) => key(v.name) === key(name))
  return {
    name,
    version: about?.version ?? inferred.version ?? '1.0',
    author: about?.author || family?.author || '',
    category: family?.category || about?.category || '',
  }
}

/** Puts archives into the library and the open profile, one after another. The next ones are
 * unpacked in the meantime. Only the pages of an installer ask anything. */
export function Imports(props: {
  jobs: Job[]
  setJobs: (change: (jobs: Job[]) => Job[]) => void
  api: LibraryApi
  nexus?: NexusApi
  data: Workspace
  profile: Profile
  save: () => Promise<Target>
  refresh: () => Promise<Workspace>
  assign: Assign
  /** Opens the page of a damaged download once more. */
  lost: (site: string) => void
  /** Atrium has something to ask or to say. */
  front: () => void
  /** Atrium must not close while this is on. */
  lock: (on: boolean) => void
  tell: (note: Note) => void
}) {
  const { jobs, setJobs, api } = props
  const latest = useRef(props)
  useLayoutEffect(() => {
    latest.current = props
  })
  /** The open installer. */
  const [open, setOpen] = useState<{
    token: number
    details: Metadata
    profile?: string
    wizard: Wizard
    choices: Choice[]
    done: (choices: Choice[] | null) => void
  }>()
  const [progress, setProgress] = useState<{ token: number; progress: Progress }>()
  const [done, setDone] = useState<string[]>([])
  const [turn, setTurn] = useState(0)
  /** Whether the names of all that failed are open. */
  const [listing, setListing] = useState(false)
  const running = useRef(false)
  const current = useRef<number>(undefined)
  const waiting = jobs.filter((job) => !job.failed)
  const job: Job | undefined = waiting[0]

  useEffect(() => {
    const sub = api.progress((update) => {
      if (update.token === current.current) setProgress(update)
    })
    return () => void sub.then((stop) => stop())
  }, [api])

  /** What unpacks already, by its token. Without a promise it has to start again. */
  const asked = useRef(new Map<number, Promise<void> | undefined>())
  function prepare(token: number) {
    const own = asked.current.get(token) ?? api.prepare(token)
    asked.current.set(token, own)
    return own
  }
  useEffect(() => {
    // Nobody wants these any more, so what is unpacked can go.
    for (const token of asked.current.keys())
      if (!jobs.some((job) => job.token === token)) {
        asked.current.delete(token)
        void api.cancel(token)
      }
    // Why it failed is said once its turn comes.
    for (const { token } of waiting.slice(0, AT_ONCE)) prepare(token).catch(() => undefined)
  }, [api, jobs])

  const drop = (token: number) => setJobs((jobs) => jobs.filter((job) => job.token !== token))
  async function install(job: Job) {
    const { token } = job
    const { variants } = latest.current.data
    const gone = () => !latest.current.jobs.some((job) => job.token === token)
    try {
      const { profile } = latest.current
      const mods = new Map(variants.map((v) => [v.id, v.modId]))
      const has = profile.rows.some((row) => mods.get(row.variantId) === job.as)
      const own = await latest.current.save()
      // An update of a mod that this profile does not have is not meant for it.
      const to = job.as && !job.add && !has ? null : own
      const look = api.installer(token, to).then(
        (wizard) => ({ wizard, script: '' }),
        (err) => {
          const { code = '' } = failure(err)
          if (!WHOLE.includes(code)) throw err
          return { wizard: null, script: code }
        },
      )
      const [{ wizard, script }, known] = await Promise.all([
        look,
        learn(job, variants, latest.current.nexus),
      ])
      if (gone()) return
      const details = detailsOf(job, known, variants)
      let choices: Choice[] | null = wizard && []
      if (wizard?.pages.length) {
        // It suggests its own again if the old ones do not fit.
        const old = job.choices?.length
          ? await api.pages(token, job.choices).catch(() => null)
          : null
        choices = await new Promise<Choice[] | null>((done) =>
          setOpen({
            ...{ token, details, done, wizard: old ?? wizard },
            choices: old ? job.choices! : [],
            profile: to ? profile.name : undefined,
          }),
        )
        setOpen(undefined)
        if (!choices) return drop(token)
      }
      // Importing keeps the library busy, so all that can be done before that is.
      await prepare(token)
      if (gone()) return
      latest.current.lock(true)
      const result = await api.importZip(token, details, choices, known.source)
      const next = await latest.current.refresh()
      const mod = next.variants.find((v) => v.id === result.variantId)
      if (to && mod && !isProgram(mod)) await latest.current.assign([to.id], [mod.modId], mod.id)
      const label = mod ? `${mod.name} ${mod.version}` : job.filename
      drop(token)
      const { tell } = latest.current
      if (script)
        tell({
          kind: 'warning',
          title: `Installed all files of ${label}`,
          text:
            (script === 'SCRIPTED_INSTALLER'
              ? 'The installer of this mod is a script, which Atrium never runs. '
              : 'Atrium cannot read the installer of this mod. ') +
            'Some files can be in the wrong place.',
        })
      else if (result.repaired)
        tell({
          kind: 'check',
          title: 'Repaired ' + label,
          text: 'The library had lost or damaged some of its files.',
        })
      else if (result.alreadyImported)
        tell({
          kind: 'check',
          title: job.stored ? 'Nothing was missing' : 'Already in the library',
          text: label,
        })
      else if (result.notes.length && !wizard?.pages.length)
        tell({ kind: 'warning', title: 'Check ' + label, text: result.notes.join(' ') })
      else setDone((all) => [...all, label])
    } catch (err) {
      const { code, message } = failure(err)
      asked.current.set(token, undefined)
      if (code === 'CANCELLED') drop(token)
      else
        setJobs((jobs) =>
          jobs.map((job) =>
            job.token === token ? { ...job, failed: message, damaged: code === 'DAMAGED' } : job,
          ),
        )
    } finally {
      latest.current.lock(false)
    }
  }
  const token = job?.token
  useEffect(() => {
    if (!job || running.current) return
    running.current = true
    current.current = job.token
    void install(job).finally(() => {
      running.current = false
      setTurn((n) => n + 1)
    })
  }, [token, turn])
  useEffect(() => {
    if (token !== undefined || !done.length) return
    const timer = setTimeout(() => setDone([]), SEEN)
    return () => clearTimeout(timer)
  }, [token, done])

  const nameOf = (job: Job) => job.about?.name ?? inferMetadata(job.filename).name
  const work = progress && progress.token === token ? progress.progress : undefined
  const failed = jobs.filter((job) => job.failed)
  const again = (some: Job[]) =>
    setJobs((jobs) => [
      ...jobs.filter((job) => !some.includes(job)),
      ...some.map((job) => ({ ...job, failed: undefined })),
    ])
  // Only its page can help with a damaged one, and nobody wants many pages at once.
  const lost = (job: Job) => !!job.site && !!job.damaged
  const rest = failed.filter((job) => !lost(job))
  const many = rest.length > FEW ? rest : []
  const same = many.every((job) => job.failed === many[0].failed)
  const { front } = props
  useEffect(() => {
    if (open?.token !== undefined || failed.length) front()
  }, [open?.token, failed.length, front])
  return (
    <>
      {many.length > 0 && (
        <Notice
          note={{
            kind: 'cross',
            title: 'Can’t install ' + count(many.length, 'mod'),
            text: same ? many[0].failed! : 'The reasons differ. Press Show mods to read them.',
            actions: [
              { label: 'Try again', go: () => again(many) },
              { label: 'Show mods', go: () => setListing(true) },
            ],
          }}
          close={() => setJobs((jobs) => jobs.filter((job) => !many.includes(job)))}
        />
      )}
      {listing && many.length > 0 && (
        <Names
          title="Not installed"
          names={many.map((job) => nameOf(job) + (same ? '' : ': ' + job.failed))}
          mono={false}
          close={() => setListing(false)}
        />
      )}
      {(many.length ? failed.filter(lost) : failed).map((job) => (
        <div key={job.token} className="at-note" role="alert">
          <span className="blocked">
            <Icon name="cross" />
          </span>
          <div>
            <b className="t-strong">Can’t install {nameOf(job)}</b>
            <p className="t-body">{job.failed}</p>
            <div className="row">
              <button
                className="at-btn t-strong primary"
                onClick={() => {
                  if (!lost(job)) return again([job])
                  drop(job.token)
                  props.lost(job.site!)
                }}
              >
                Try again
              </button>
            </div>
          </div>
          <button
            className="at-tool x"
            aria-label={`Close ${nameOf(job)}`}
            {...hint('Close')}
            onClick={() => drop(job.token)}
          >
            <Icon name="cross" />
          </button>
        </div>
      ))}
      {job && !open && (
        <section className="at-note at-adding" aria-label="Installing">
          <span>
            <Icon name="downloads" />
          </span>
          <div>
            <b className="t-strong">Installing {nameOf(job)}</b>
            <Bar
              {...(work ?? { stage: 'Reading archive', done: 0, total: 0, cancellable: true })}
            />
            {waiting.length > 1 && (
              <p className="t-small muted">{count(waiting.length - 1, 'more mod')} after this</p>
            )}
          </div>
          <button
            className="at-tool x"
            aria-label={`Cancel ${nameOf(job)}`}
            {...hint('Cancel')}
            disabled={work && !work.cancellable}
            onClick={() => drop(job.token)}
          >
            <Icon name="cross" />
          </button>
        </section>
      )}
      {!job && done.length > 0 && (
        <div className="at-note" role="status">
          <span>
            <Icon name="check" />
          </span>
          <div>
            <b className="t-strong">
              {done.length > 1 ? `Installed ${count(done.length, 'mod')}` : `Installed ${done[0]}`}
            </b>
          </div>
        </div>
      )}
      {open && (
        <Installer
          key={open.token}
          api={api}
          token={open.token}
          title={open.details.name}
          version={open.details.version}
          profile={open.profile}
          wizard={open.wizard}
          setWizard={(wizard) => setOpen((open) => open && { ...open, wizard })}
          choices={open.choices}
          setChoices={(choices) => setOpen((open) => open && { ...open, choices })}
          go={() => open.done(open.choices)}
          close={() => open.done(null)}
        />
      )}
    </>
  )
}
