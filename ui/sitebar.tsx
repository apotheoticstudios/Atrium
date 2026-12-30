import { createRoot } from 'react-dom/client'
import { SiteBar, type BarState } from './features/SiteBar'
import { read } from './kept'
import './design.css'

declare global {
  interface Window {
    /** The desktop calls this, since this page cannot ask it for anything. */
    bar?: (state: BarState) => void
  }
}

const root = createRoot(document.getElementById('root')!)
window.bar = (state) => {
  document.documentElement.dataset.theme = read('theme', 'dark')
  // The desktop reads these addresses, and none of them ever opens.
  root.render(<SiteBar {...state} press={(what) => location.assign('/' + what)} />)
}
// The menu of the browser has a Back and a Reload for this page.
document.addEventListener('contextmenu', (e) => e.preventDefault())
