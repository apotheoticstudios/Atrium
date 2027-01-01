import { useEffect, useRef, useState, type RefObject } from 'react'
import { Arrow } from '../icons'
import { Tiles } from './Bench'
import { Dialog } from './Dialog'
import { Track } from './Downloads'
import { failure } from './failure'
import { Picture, type Pictures } from './Garments'
import { FRONT, paint, turned, zoomed, type Frame, type View } from './model'

/** The clothes that somebody wants to see from all sides. */
export function Turned({
  pictures,
  next,
  isShape = false,
}: {
  pictures: Pictures
  /** Loads them as they will be after a build, if that changes them. */
  next?: (of: string) => Load | undefined
  /** It is a body, which can be slim or heavy. */
  isShape?: boolean
}) {
  const { turning, turn } = pictures
  if (!turning) return null
  const close = () => turn!(undefined)
  return <Shown {...turning} {...{ pictures, isShape, close }} next={next?.(turning.of)} />
}
type Load = () => ReturnType<NonNullable<Pictures['model']>>

const HEAVY = 100
/** The game draws each person somewhere between slim and heavy. */
const WEIGHTS = [
  { value: '0', name: 'Slim' },
  { value: '50', name: 'Medium' },
  { value: String(HEAVY), name: 'Heavy' },
]

function Shown({
  of,
  name,
  woman,
  weight: own,
  pictures,
  next,
  isShape,
  close,
}: NonNullable<Pictures['turning']> & {
  pictures: Pictures
  next?: Load
  isShape: boolean
  close: () => void
}) {
  const views = pictures.all.get(of)
  const both = !!views?.men && !!views.women && views.men !== views.women
  // A person has one of them on. If only one was made, it is that one.
  const female = !!views?.women && (woman !== false || !views.men)
  const [now, setNow] = useState<Which>({
    who: female ? 'women' : 'men',
    ...(isShape && { weight: own ?? HEAVY }),
  })
  // What was there once stays, so that two of them can be compared without a pause.
  const [open, setOpen] = useState([now])
  const [states, setStates] = useState<Partial<Record<string, string>>>({})
  const state = states[keyOf(now)]
  const view = useRef(FRONT)
  const frame = useRef<Frame>(undefined)
  const see = (to: Partial<Which>) => {
    const next = { ...now, ...to }
    setNow(next)
    if (!open.some((one) => keyOf(one) === keyOf(next))) setOpen([...open, next])
  }
  const choices = (all: { value: Which['who']; name: string }[], label: string) => (
    <Tiles
      label={label}
      all={all}
      chosen={(value) => value === now.who}
      press={(value) => see({ who: value as Which['who'] })}
    />
  )
  const weights = [
    ...(own === undefined ? [] : [{ value: String(own), name: 'Their own weight' }]),
    ...WEIGHTS.filter(({ value }) => Number(value) !== own),
  ]
  return (
    <Dialog title={name} className="turned" close={close}>
      <div className="stage">
        {open.map((which) => (
          <Canvas
            key={keyOf(which)}
            shown={keyOf(which) === keyOf(now)}
            name={state ? name : `${name} in 3D. The arrow keys turn it.`}
            ready={states[keyOf(which)] === ''}
            view={view}
            frame={next && frame}
            load={
              which.who === 'next'
                ? next!
                : () => pictures.model!(of, which.who === 'women', which.weight)
            }
            done={(why) => setStates((old) => ({ ...old, [keyOf(which)]: why }))}
          />
        ))}
        {state !== '' && <Picture of={of} woman={now.who !== 'men'} pictures={pictures} />}
        {state === undefined && <Track name="Progress" at={undefined} />}
      </div>
      {next
        ? choices(
            [
              { value: female ? 'women' : 'men', name: 'Now' },
              { value: 'next', name: 'After the build' },
            ],
            'When',
          )
        : both &&
          woman !== false &&
          woman !== true &&
          choices(
            [
              { value: 'women', name: 'On women' },
              { value: 'men', name: 'On men' },
            ],
            'Who wears it',
          )}
      {isShape && (
        <Tiles
          label="Weight"
          all={weights}
          chosen={(value) => Number(value) === now.weight}
          press={(value) => see({ weight: Number(value) })}
        />
      )}
      <footer>
        <p className="t-small muted" role="status">
          {state === undefined
            ? 'Getting it ready'
            : state || 'Drag it or use the arrows to turn it. Scroll or press + to come closer.'}
        </p>
        <button className="at-btn t-strong" onClick={close}>
          Close
        </button>
      </footer>
    </Dialog>
  )
}

/** Who has it on, and how heavy they are if that changes it. */
type Which = { who: 'women' | 'men' | 'next'; weight?: number }
const keyOf = ({ who, weight }: Which) => `${who} ${weight ?? ''}`

/** What `turned` takes for this much of the way around. */
const EIGHTH = 25 * Math.PI
const CANNOT = 'This computer cannot show it in 3D, so there is only the picture.'
function Canvas({
  shown,
  name,
  ready,
  view,
  frame,
  load,
  done,
}: {
  shown: boolean
  name: string
  ready: boolean
  /** All that are there turn together. */
  view: RefObject<View>
  /** From the first of them, if they have the same place and size. */
  frame?: RefObject<Frame | undefined>
  load: Load
  /** Says why there is nothing to see, or nothing if all is well. */
  done: (why: string) => void
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const draw = useRef<(view: View) => void>(undefined)
  const look = (next: View) => draw.current?.((view.current = next))
  useEffect(() => {
    let here = true
    const box = canvas.current!
    const show = async () => {
      const model = await load()
      if (!here) return
      if ('why' in model) return `It ${model.why}, so there is only the picture.`
      const ready = await paint(box, model, frame)
      if (!here) return
      if (!ready) return CANNOT
      draw.current = ready
      look(view.current)
      return ''
    }
    show()
      .catch((err) => failure(err).message)
      .then((why) => here && done(why!))
    const again = () => look(view.current)
    const lost = () => done(CANNOT)
    addEventListener('resize', again)
    box.addEventListener('webglcontextlost', lost)
    return () => {
      here = false
      box.removeEventListener('webglcontextlost', lost)
      // The memory would otherwise be free only much later.
      box.getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext()
      removeEventListener('resize', again)
    }
  }, [])
  useEffect(() => {
    if (shown) look(view.current)
  }, [shown])
  // Not everybody can drag or use a keyboard. A press is an eighth of the way around.
  const step = (name: string, x: number) => (
    <button aria-label={name} onClick={() => look(turned(view.current, x, 0))}>
      <Arrow />
    </button>
  )
  const stage = (
    <canvas
      ref={canvas}
      hidden={!shown}
      tabIndex={0}
      role="img"
      aria-label={name}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => e.buttons && look(turned(view.current, e.movementX, e.movementY))}
      onDoubleClick={() => look(FRONT)}
      onWheel={({ deltaY, clientX, clientY, currentTarget }) => {
        const { left, top, width, height } = currentTarget.getBoundingClientRect()
        const x = ((clientX - left) / width) * 2 - 1
        const y = 1 - ((clientY - top) / height) * 2
        look(zoomed(view.current, Math.exp(-deltaY * 0.002), [x, y]))
      }}
      onKeyDown={(e) => {
        const now = view.current
        const next = {
          ArrowLeft: () => turned(now, -20, 0),
          ArrowRight: () => turned(now, 20, 0),
          ArrowUp: () => turned(now, 0, -20),
          ArrowDown: () => turned(now, 0, 20),
          '+': () => zoomed(now, 1.25),
          '=': () => zoomed(now, 1.25),
          '-': () => zoomed(now, 0.8),
          Home: () => FRONT,
        }[e.key]
        if (!next || e.ctrlKey || e.metaKey || e.altKey) return
        e.preventDefault()
        look(next())
      }}
    />
  )
  return (
    <>
      {stage}
      {shown && ready && step('Turn left', -EIGHTH)}
      {shown && ready && step('Turn right', EIGHTH)}
    </>
  )
}
