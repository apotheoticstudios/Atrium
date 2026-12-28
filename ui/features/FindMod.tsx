import { useCallback, useEffect, useState } from 'react'
import type { Search } from '../history'
import type { Desk } from '../requests'
import type { Profile, Target, Variant } from '../types'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { verdictOf } from './history'
import { Names } from './Notice'
import { Tool } from './Toolbar'
import { count } from './words'

/** The searches for a broken mod that are not over. `news` is another one after each change. */
export function useSearches(desk: Desk | undefined, news: unknown) {
  const [searches, setSearches] = useState<Search[]>([])
  useEffect(() => {
    let wanted = true
    desk?.ask('searches').then(
      (all) => wanted && setSearches(all),
      () => undefined,
    )
    return () => {
      wanted = false
    }
  }, [desk, news])
  return searches
}

const label = (mod: Variant) => `${mod.name} ${mod.version}`
/** The mods of a profile that are new since Skyrim last went well, if it ever did. */
async function changedSince(desk: Desk, { id, rows }: Profile, variants: Map<string, Variant>) {
  const query = { kinds: ['game'], profileId: id, search: '', limit: 1000 }
  const good = (await desk.ask('events', { query })).find((run) => verdictOf(run) === 'good')
  if (!good) return []
  const is = await desk.ask('compareProfiles', {
    from: { profileId: id, event: good.id },
    to: { profileId: id, event: null },
  })
  const updated = is.updated.map(({ name, to }) => `${name} ${to}`)
  const names = new Set([...is.mods.added, ...is.mods.on, ...updated])
  return rows
    .filter((row) => row.enabled && names.has(label(variants.get(row.variantId)!)))
    .map((row) => row.variantId)
}

/** Starts to look for the mod that causes a problem. */
export function FindMod({
  desk,
  profile,
  variants,
  reaches,
  save,
  refresh,
  close,
}: {
  desk: Desk
  profile: Profile
  variants: Map<string, Variant>
  /** Whether a deploy goes to Skyrim itself. */
  reaches: boolean
  save: () => Promise<Target>
  refresh: () => Promise<unknown>
  close: () => void
}) {
  const [changed, setChanged] = useState<string[]>()
  const [few, setFew] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => {
    let wanted = true
    save()
      .then(() => changedSince(desk, profile, variants))
      .then(
        (ids) => wanted && setChanged(ids),
        () => wanted && setChanged([]),
      )
    return () => {
      wanted = false
    }
  }, [])
  const on = profile.rows.filter((row) => row.enabled).length
  const suspects = few ? changed!.length : on
  async function go() {
    setBusy(true)
    setError('')
    try {
      await desk.ask('beginSearch', { target: await save(), suspects: few ? changed : null })
      await refresh()
      close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  return (
    <Dialog title="Find a broken mod" className="at-prof" locked={busy} close={close}>
      <p className="t-body">
        Atrium turns off half of the mods in a copy of {profile.name}. You start Skyrim and say
        whether the problem is still there. After about{' '}
        {count(Math.max(1, Math.ceil(Math.log2(suspects))), 'start')}, one mod is left.
      </p>
      <div className="at-form at-name">
        <label className="t-small" htmlFor="at-suspects">
          Among
        </label>
        <select
          id="at-suspects"
          className="t-body"
          disabled={busy}
          value={few ? 'few' : 'all'}
          onChange={(e) => setFew(e.currentTarget.value === 'few')}
        >
          <option value="all">All {count(on, 'mod')} that are on</option>
          <option value="few" disabled={!changed || changed.length < 2}>
            New since the last good run{changed ? `, ${count(changed.length, 'mod')}` : ''}
          </option>
        </select>
      </div>
      {!reaches && (
        <p className="at-fail2 t-small warning">
          Atrium does not put your mods into Skyrim yet, so a start cannot show the problem.
        </p>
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
        <button
          className="at-btn t-strong primary"
          disabled={busy || suspects < 2}
          onClick={() => void go()}
        >
          Begin
        </button>
      </footer>
    </Dialog>
  )
}

/** Where a search stands, and what the person has to say next. */
export function SearchPanel({
  desk,
  search,
  profile,
  profiles,
  variants,
  ending,
  refresh,
  open,
  end,
}: {
  desk: Desk
  search: Search
  /** The open one. */
  profile: Profile
  profiles: Profile[]
  variants: Map<string, Variant>
  /** It is over once something else than its copy is deployed. */
  ending: boolean
  refresh: () => Promise<unknown>
  open: (id: string) => Promise<unknown>
  /** Ends the search, and turns this version off in the profile that has the problem. */
  end: (search: Search, off?: string) => Promise<unknown>
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [listing, setListing] = useState(false)
  const run = useCallback(async (work: () => Promise<unknown>) => {
    setBusy(true)
    setError('')
    try {
      await work()
    } catch (err) {
      setError(failure(err).message)
    }
    setBusy(false)
  }, [])
  const { trial, suspects, left, done } = search
  const name = (id: string) => profiles.find((p) => p.id === id)?.name ?? 'a profile that is gone'
  const names = suspects.map((id) => (variants.has(id) ? label(variants.get(id)!) : id))
  const here = profile.id === trial
  const answer = (answer: Answer) => () =>
    void run(async () => {
      await desk.ask('answerSearch', { trial, answer })
      await refresh()
    })
  return (
    <section className="at-sheet at-search" aria-label="Search for a broken mod" aria-busy={busy}>
      <div>
        <b className="t-strong">
          {ending
            ? `Deploy ${name(search.profile)} to end the search`
            : done
              ? `Most likely it is ${names[0]}`
              : 'Is the problem still there?'}
        </b>
        <p className="t-small muted">
          {ending
            ? 'Its copy is still deployed.'
            : done
              ? 'If it only comes up together with another mod, this is one of the two.'
              : here
                ? `Deploy, start Skyrim and look. ${count(suspects.length, 'mod')} left, about ${count(left, 'more start')}.`
                : `This search in ${name(search.profile)} goes on in its copy ${name(trial)}.`}
        </p>
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="row">
        {ending ? (
          <Tool disabled={busy} onClick={() => void run(() => open(trial))}>
            Keep searching
          </Tool>
        ) : done ? (
          <button
            className="at-btn t-strong primary"
            disabled={busy}
            onClick={() => void run(() => end(search, suspects[0]))}
          >
            Turn it off
          </button>
        ) : here ? (
          <>
            <button className="at-btn t-strong" disabled={busy} onClick={answer('bad')}>
              Yes
            </button>
            <button className="at-btn t-strong" disabled={busy} onClick={answer('good')}>
              No
            </button>
            <Tool title="The next try has other mods" disabled={busy} onClick={answer('unclear')}>
              Can’t tell
            </Tool>
          </>
        ) : (
          <button
            className="at-btn t-strong primary"
            disabled={busy}
            onClick={() => void run(() => open(trial))}
          >
            Go on
          </button>
        )}
        {!done && !ending && <Tool onClick={() => setListing(true)}>Show mods</Tool>}
        {!ending && (
          <Tool
            title={`Deletes the copy and goes back to ${name(search.profile)}`}
            disabled={busy}
            onClick={() => void run(() => end(search))}
          >
            End search
          </Tool>
        )}
      </div>
      {listing && (
        <Names title="Mods left" names={names} mono={false} close={() => setListing(false)} />
      )}
    </section>
  )
}
type Answer = 'good' | 'bad' | 'unclear'
