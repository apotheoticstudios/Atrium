import { useCallback, useEffect, useRef, useState } from 'react'
import { useKept } from '../kept'
import type { Choice, OutfitAnswers, Outfits } from '../outfits'
import type { Desk } from '../requests'
import type { Target } from '../types'
import { failure } from './failure'
import type { Note } from './Notice'
import { count } from './words'

/** Why nothing else can change the game folder meanwhile. */
export const BUILDING = 'Wait until the outfits are built'
const NONE: Choice = { bodies: [], presets: {} }
// Presets of several bodies often have the same name, so each says for which one it is.
const sent = ({ bodies, presets }: Choice): OutfitAnswers => ({
  bodies,
  presets: Object.entries(presets).map(([body, preset]) => `${body}=${preset}`),
})

/** Keeps clothing in the shape of the body, with the program for that, if it is beside Atrium. */
export function useOutfits({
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
  /** The library has another version of the mod with the outfits. */
  added: () => Promise<unknown>
  turnOff: (variantId: string) => void
  /** Deploys, and then does this. */
  deploy: (after: () => unknown) => Promise<unknown>
  show: (note: Note | null) => void
}) {
  const [there, setThere] = useState(false)
  const [plan, setPlan] = useState<{ profile: string; is: Outfits }>()
  const [error, setError] = useState('')
  const [building, setBuilding] = useState(false)
  const [turn, setTurn] = useState(0)
  const [kept, setKept] = useKept<Record<string, Choice>>('outfits', {})
  const choice = (profile && kept[profile]) || NONE
  const works = useRef(false)
  const latest = useRef({ choice, plan })
  latest.current = { choice, plan }
  useEffect(() => {
    void desk?.ask('hasOutfits').then(setThere, () => {})
  }, [desk])

  const choose = (choice: Choice) => setKept({ ...kept, [profile!]: choice })
  const free = there && !!deployed && !busy && !building
  useEffect(() => {
    if (!free || !profile) return
    let wanted = true
    // It only looks at what is deployed, so no change has to be saved first.
    const target = { id: profile, revision: 0 }
    desk!.ask('outfits', { target, answers: sent(choice) }).then(
      (is) => {
        if (!wanted) return
        setError('')
        setPlan({ profile, is })
        // Answers from the time of another body would build for that one.
        const bodies = choice.bodies.filter((body) => is.installed.flat().includes(body))
        if (bodies.length < choice.bodies.length) choose({ ...choice, bodies })
      },
      (err) => {
        if (!wanted) return
        setPlan(undefined)
        setError(failure(err).message)
      },
    )
    return () => {
      wanted = false
    }
  }, [desk, free, profile, deployed, choice, turn])

  async function work() {
    if (works.current) return
    works.current = true
    setBuilding(true)
    show(null)
    try {
      const target = await save()
      const { choice, plan } = latest.current
      const new_ = plan?.is.builds.reduce((sum, { changed }) => sum + (changed ?? 0), 0) ?? 0
      const built = await desk!.ask('buildOutfits', { target, answers: sent(choice) })
      if (!built) return
      const { failed } = built
      const own = await newest(target.id)
      if (!own) return
      const { name, made, id } = await desk!.ask('keepOutfits', { target: own.target })
      const lost = `${count(failed.length, 'outfit')} could not be built`
      const say = (text: string) =>
        show(
          failed.length
            ? { kind: 'warning', title: lost, text: 'The page Outfits says which.' }
            : { kind: 'check', title: 'The outfits fit your body', text },
        )
      if (made === 'same') return say('Nothing had to change.')
      if (made === 'nothing' && id && own.open) turnOff(id)
      if (made !== 'nothing') await added()
      const after = `${count(new_, 'outfit')} built.`
      if (!own.open) return say(`${after} Deploy ${own.name} to use ${name}.`)
      works.current = false
      setBuilding(false)
      await deploy(() => say(after))
    } catch (err) {
      const { code, message } = failure(err)
      if (code !== 'CANCELLED')
        show({ kind: 'cross', title: 'Can’t build the outfits', text: message })
    } finally {
      works.current = false
      setBuilding(false)
    }
  }
  return {
    /** The program is beside Atrium. */
    there,
    plan: deployed && plan?.profile === profile ? plan?.is : undefined,
    error,
    building,
    choice,
    choose,
    /** Reads everything again, since BodySlide can have changed it. */
    again: useCallback(() => setTurn((n) => n + 1), []),
    build: () => void (done ? work() : deploy(work)),
    stop: () => void desk!.cancel(),
  }
}
export type OutfitShelf = ReturnType<typeof useOutfits>
