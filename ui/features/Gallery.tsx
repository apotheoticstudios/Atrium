import { useEffect, useState } from 'react'
import { Icon } from '../icons'

/** The picture of a mod, and those of its description to go through. Many of these are headlines,
 * banners or buttons, so each is measured before it counts. */
export function Gallery({ first, all }: { first: string | null; all: string[] }) {
  const [ready, setReady] = useState(!first)
  const [good, setGood] = useState<string[]>([])
  const [at, setAt] = useState<string>()
  useEffect(() => {
    // The first picture never waits for the others.
    if (!ready) return
    const tests = all.map((src) => {
      const test = new Image()
      test.referrerPolicy = 'no-referrer'
      test.onload = () => {
        const { naturalWidth: wide, naturalHeight: high } = test
        if (wide >= 300 && wide <= 3 * high) setGood((old) => [...old, src])
      }
      test.src = src
      return test
    })
    return () =>
      tests.forEach((test) => {
        test.onload = null
        test.src = ''
      })
  }, [all, ready])
  const shown = all.filter((src) => src === first || good.includes(src))
  if (!shown.length) return null
  // One that loads later can come before this one.
  const now = Math.max(0, shown.indexOf(at ?? ''))
  const step = (by: number) => setAt(shown.at((now + by) % shown.length))
  const several = shown.length > 1
  return (
    <div
      className="at-gallery"
      role={several ? 'group' : undefined}
      aria-label={several ? 'Pictures' : undefined}
      onKeyDown={(e) => {
        const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
        if (!by) return
        e.preventDefault()
        step(by)
      }}
    >
      <img
        key={shown[now]}
        className={shown[now] === first ? 'big' : 'big whole'}
        src={shown[now]}
        alt=""
        referrerPolicy="no-referrer"
        onLoad={() => setReady(true)}
        onError={() => setReady(true)}
      />
      {several && (
        <>
          <button className="step" aria-label="Previous picture" onClick={() => step(-1)}>
            <Icon name="next" />
          </button>
          <button className="step" aria-label="Next picture" onClick={() => step(1)}>
            <Icon name="next" />
          </button>
          <span className="count t-small" aria-live={at ? 'polite' : undefined}>
            {now + 1} / {shown.length}
          </span>
        </>
      )}
    </div>
  )
}
