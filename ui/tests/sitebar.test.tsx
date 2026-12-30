import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, test } from 'vitest'
import { SiteBar, type BarState } from '../features/SiteBar'

test('the bar of a website only offers what works, and says when a page is not there', async () => {
  const pressed: string[] = []
  const host = document.body.appendChild(document.createElement('div'))
  const root = createRoot(host)
  const draw = (more: Partial<BarState>) =>
    act(async () =>
      root.render(
        <SiteBar
          {...{ host: 'files.example.com', back: false, forward: false }}
          {...{ loading: false, failed: false, ...more }}
          press={(what) => pressed.push(what)}
        />,
      ),
    )
  const buttons = () => [...host.querySelectorAll('button')]
  const words = () =>
    buttons().map((b) => (b.ariaLabel ?? b.textContent) + (b.disabled ? ' off' : ''))
  const press = () => act(async () => buttons().forEach((b) => b.click()))

  await draw({ loading: true })
  expect(words()).toEqual(['Back off', 'Forward off', 'Stop'])
  expect(host.textContent).toBe('files.example.com')
  await press()
  expect(pressed.splice(0)).toEqual(['stop'])
  await draw({ back: true, forward: true })
  expect(words()).toEqual(['Back', 'Forward', 'Reload'])
  await press()
  expect(pressed.splice(0)).toEqual(['back', 'forward', 'reload'])

  await draw({ back: true, failed: true })
  expect(host.querySelector('[role=alert]')!.textContent).toBe(
    'Can’t reach files.example.com.Try again',
  )
  await act(async () => buttons().at(-1)!.click())
  expect(pressed).toEqual(['reload'])
  // The words stay while it tries again.
  await draw({ back: true, failed: true, loading: true })
  expect(words()).toEqual(['Back', 'Forward off', 'Stop', 'Try again off'])
})
