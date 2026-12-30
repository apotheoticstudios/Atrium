import { createRoot } from 'react-dom/client'
import { Progress, type ProgressRow } from './features/Progress'
import { read } from './kept'
import './design.css'

declare global {
  interface Window {
    /** The desktop calls this, since this page cannot ask it for anything. */
    progress?: (rows: ProgressRow[], all: number) => void
  }
}

const root = createRoot(document.getElementById('root')!)
window.progress = (rows, all) => {
  document.documentElement.dataset.theme = read('theme', 'dark')
  root.render(<Progress rows={rows} all={all} />)
}
