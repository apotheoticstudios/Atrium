import { useEffect, useRef, useState } from 'react'
import type { Clothing, ClothingRules } from '../clothing'
import { useKept } from '../kept'
import type { Desk } from '../requests'
import type { Target } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'
import { count } from './words'

const NONE: ClothingRules = { rules: [], clothes: {} }
/** Somebody who changes several things does not wait for each of them. */
const PAUSE = 250

/** Dresses people by rules, with the program for that, if it is beside Atrium. */
export function useClothing({
  desk,
  profile,
  deployed,
  busy,
  done,
  save,
  newest,
  added,
  turnOff,
  deploy,
  show,
}: {
  desk: Desk | undefined
  profile: string | undefined
  /** Another object after each deploy, and nothing if another profile is deployed. */
  deployed: object | undefined
  /** A deploy or purge goes on. */
  busy: boolean
  /** The folder of the game matches the profile. */
  done: boolean
  save: () => Promise<Target>
  /** Saves too, and says what the revision of this profile is, which may not be open any more. */
  newest: (id: string) => Promise<{ target: Target; open: boolean; name: string } | undefined>
  /** The library has another version of the mod with the clothing. */
  added: () => Promise<unknown>
  turnOff: (variantId: string) => void
  /** Deploys, and then does this. */
  deploy: (after: () => unknown) => Promise<unknown>
  show: (note: Note | null) => void
}) {
  const [there, setThere] = useState(false)
  const [now, setNow] = useState<{ profile: string; is: Clothing; rules: ClothingRules }>()
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const [turn, setTurn] = useState(0)
  const [kept, setKept] = useKept<Record<string, ClothingRules>>('clothing', {})
  const rules = (profile && kept[profile]) || NONE
  const choose = (rules: ClothingRules) => setKept({ ...kept, [profile!]: rules })
  const works = useRef(false)
  const latest = useRef(rules)
  latest.current = rules
  useEffect(() => {
    void desk?.ask('hasClothing').then(setThere, () => {})
  }, [desk])

  const free = there && !!deployed && !busy && !saving
  useEffect(() => {
    if (!free || !profile) return
    let wanted = true
    const ask = () =>
      // It only looks at what is deployed, so no change has to be saved first.
      desk!.ask('clothing', { target: { id: profile, revision: 0 }, rules }).then(
        (is) => {
          if (!wanted) return
          setError('')
          // A copy of a profile starts with the list of the first one.
          if (rules === NONE && is.saved) return choose(is.saved)
          setNow({ profile, is, rules })
        },
        (err) => {
          if (!wanted) return
          setNow(undefined)
          setError(failure(err).message)
        },
      )
    const timer = setTimeout(() => void ask(), PAUSE)
    return () => {
      wanted = false
      clearTimeout(timer)
    }
  }, [desk, free, profile, deployed, rules, turn])

  async function work() {
    if (works.current) return
    works.current = true
    setSaving(true)
    show(null)
    try {
      const target = await save()
      const rules = latest.current
      const { name, made, id } = await desk!.ask('keepClothing', { target, rules })
      const own = await newest(target.id)
      if (!own) return
      const say = (text: string) => show({ kind: 'check', title: 'The clothes are saved', text })
      if (made === 'same') return say('Nothing had to change.')
      if (made === 'nothing' && id && own.open) turnOff(id)
      if (made !== 'nothing') await added()
      if (!own.open) return say(`Deploy ${own.name} to use ${name}.`)
      works.current = false
      setSaving(false)
      await deploy(() =>
        say(
          made === 'nothing'
            ? 'Everybody wears their own clothes again.'
            : 'People wear them from the next start of Skyrim. In an old save, some only change later.',
        ),
      )
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED')
        show({ kind: 'cross', title: 'Can’t save the clothes', text: message })
    } finally {
      works.current = false
      setSaving(false)
    }
  }
  const is = deployed && now?.profile === profile ? now?.is : undefined
  return {
    /** The program is beside Atrium. */
    there,
    is,
    /** The rules have changed since the program looked at them. */
    looking: !!is && now!.rules !== rules,
    error,
    saving,
    rules,
    choose,
    again: () => setTurn((n) => n + 1),
    save: () => void (done ? work() : deploy(work)),
  }
}
export type Wardrobe = ReturnType<typeof useClothing>
/** "412 people" */
export const people = (n: number) => count(n, 'person', 'people')
