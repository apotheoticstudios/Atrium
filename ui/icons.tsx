/** Atrium's own icons, on a grid of 24. */
const shapes = {
  add: (
    <>
      <rect x="3" y="10" width="18" height="4" rx="1" />
      <rect x="10" y="3" width="4" height="9" rx="1" />
      <rect x="10" y="15.2" width="4" height="5.8" rx="1" />
    </>
  ),
  adult: (
    <>
      <path d="M1.5 11.3C4.5 9 6.5 5.5 9 5.5c1.3 0 2.2.6 3 1.5.8-.9 1.7-1.5 3-1.5 2.5 0 4.5 3.5 7.5 5.8-3.5-.2-6.5.5-10.5.5s-7-.7-10.5-.5z" />
      <path d="M3.2 13.3c3 .1 5.3.7 8.8.7s5.8-.6 8.8-.7C18.8 16.8 16 19.3 12 19.3s-6.8-2.5-8.8-6z" />
    </>
  ),
  bodyslide: (
    <>
      <rect x="3" y="6.25" width="8" height="3" rx="1" />
      <rect x="12.5" y="4" width="4" height="7.5" rx="1" />
      <rect x="18" y="6.25" width="3" height="3" rx="1" />
      <rect x="3" y="14.75" width="3" height="3" rx="1" />
      <rect x="7.5" y="12.5" width="4" height="7.5" rx="1" />
      <rect x="13" y="14.75" width="8" height="3" rx="1" />
    </>
  ),
  browse: (
    <>
      <rect x="3" y="3" width="8" height="8" rx="1.5" />
      <rect x="13" y="3" width="8" height="8" rx="1.5" />
      <rect x="3" y="13" width="8" height="8" rx="1.5" />
      <rect x="14.1" y="14.1" width="5.8" height="5.8" rx="1" transform="rotate(45 17 17)" />
    </>
  ),
  check: (
    <g transform="translate(-1.42 -.52) rotate(45 12 12)">
      <rect x="13" y="1.5" width="4" height="16.5" rx="1" />
      <rect x="6.5" y="14" width="5" height="4" rx="1" />
    </g>
  ),
  collections: (
    <>
      <rect x="7" y="3" width="10" height="2.8" rx="1" />
      <rect x="5" y="7.3" width="14" height="2.8" rx="1" />
      <rect x="3" y="11.6" width="18" height="9.4" rx="2" />
    </>
  ),
  conflicts: (
    <>
      <path d="M7 14.8H4.2V4.2h10.6V7" fill="none" stroke="currentColor" strokeWidth="2.4" />
      <rect x="9" y="9" width="12" height="12" rx="2.5" />
    </>
  ),
  cross: (
    <g transform="rotate(45 12 12)">
      <rect x="10" y="2" width="4" height="20" rx="1" />
      <rect x="12" y="10" width="10" height="4" rx="1" />
      <rect x="2" y="10" width="6.8" height="4" rx="1" />
    </g>
  ),
  deployment: (
    <>
      <rect x="10" y="2" width="4" height="6.5" rx="1" />
      <path
        d="M7.4 10.4h9.2L12 15z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <path d="M3.7 13v7.3h16.6V13" fill="none" stroke="currentColor" strokeWidth="3" />
    </>
  ),
  downloads: (
    <>
      <rect x="10" y="3" width="4" height="8" rx="1" />
      <path
        d="M6.4 10.4h11.2L12 16z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <rect x="3.5" y="17.8" width="17" height="3.2" rx="1" />
    </>
  ),
  endorse: (
    <>
      <rect x="2.5" y="10.5" width="4.5" height="10.5" rx="1" />
      <path d="M8.6 11.2 12.2 3.4a1 1 0 0 1 .9-.6c1.6 0 2.7 1.3 2.4 2.9L14.9 9h4.4a2.2 2.2 0 0 1 2.1 2.8l-2 7.5A2.3 2.3 0 0 1 17.2 21H9.6a1 1 0 0 1-1-1z" />
    </>
  ),
  fnis: (
    <>
      <rect x="13.4" y="2.6" width="4.6" height="4.6" rx="1.5" />
      <path d="M5 11.6 8.6 9H14l2.6 3.8h3.6" fill="none" stroke="currentColor" strokeWidth="2.8" />
      <path d="M12.6 9.6 10.2 14.4l4.4 2.4v4.6" fill="none" stroke="currentColor" strokeWidth="3" />
      <path d="M9.4 15.6 8 18.2H3.6" fill="none" stroke="currentColor" strokeWidth="2.8" />
    </>
  ),
  grip: (
    <>
      <rect x="6.8" y="3.6" width="3.4" height="3.4" rx="0.8" />
      <rect x="6.8" y="10.3" width="3.4" height="3.4" rx="0.8" />
      <rect x="6.8" y="17" width="3.4" height="3.4" rx="0.8" />
      <rect x="13.8" y="3.6" width="3.4" height="3.4" rx="0.8" />
      <rect x="13.8" y="10.3" width="3.4" height="3.4" rx="0.8" />
      <rect x="13.8" y="17" width="3.4" height="3.4" rx="0.8" />
    </>
  ),
  library: (
    <g transform="translate(-.35 -.12)">
      <rect x="3" y="3.5" width="4.4" height="17" rx="0.8" />
      <rect x="8.9" y="6.5" width="4.4" height="14" rx="0.8" />
      <rect x="15.7" y="5.2" width="4.4" height="15.4" rx="0.8" transform="rotate(-14 17.9 13)" />
    </g>
  ),
  logs: (
    <path
      fillRule="evenodd"
      d="M4.5 4h15A1.5 1.5 0 0 1 21 5.5v13a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5v-13A1.5 1.5 0 0 1 4.5 4zM6.2 8.6 9.6 12l-3.4 3.4 1.7 1.7L13 12 7.9 6.9zM13 14.6V17h5v-2.4z"
    />
  ),
  mods: (
    <>
      <rect x="3" y="3.5" width="4" height="4" rx="0.8" />
      <rect x="8.8" y="3.5" width="12.2" height="4" rx="1" />
      <rect x="3" y="10" width="4" height="4" rx="0.8" />
      <rect x="8.8" y="10" width="12.2" height="4" rx="1" />
      <rect x="3" y="16.5" width="4" height="4" rx="0.8" />
      <rect x="8.8" y="16.5" width="12.2" height="4" rx="1" />
    </>
  ),
  moved: (
    <>
      <path
        d="M3.6 7.6 7.25 3.2l3.65 4.4z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <rect x="5.5" y="10" width="3.5" height="11" rx="1" />
      <rect x="15" y="3" width="3.5" height="11" rx="1" />
      <path
        d="M13.1 16.4 16.75 20.8l3.65-4.4z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </>
  ),
  note: (
    <path
      fillRule="evenodd"
      d="M5.5 3h13A1.5 1.5 0 0 1 20 4.5v11L14.5 21h-9A1.5 1.5 0 0 1 4 19.5v-15A1.5 1.5 0 0 1 5.5 3zM7.5 7v2.2h9V7zm0 4.4v2.2h6v-2.2z"
    />
  ),
  off: (
    <>
      <rect
        x="3.2"
        y="6.2"
        width="17.6"
        height="11.6"
        rx="2.4"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.4"
      />
      <rect x="6" y="9" width="6" height="6" rx="1" />
    </>
  ),
  on: (
    <path
      fillRule="evenodd"
      d="M5 5h14a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3zM13.4 8.4a1 1 0 0 0-1 1v5.2a1 1 0 0 0 1 1h4.2a1 1 0 0 0 1-1V9.4a1 1 0 0 0-1-1z"
    />
  ),
  pandora: (
    <>
      <rect x="4" y="11.9" width="16" height="8.3" rx="1.5" />
      <rect x="3.6" y="5.3" width="16.8" height="3.6" rx="1" transform="rotate(-12 12 7.1)" />
    </>
  ),
  pause: (
    <>
      <rect x="5.5" y="4" width="4.6" height="16" rx="1" />
      <rect x="13.9" y="4" width="4.6" height="16" rx="1" />
    </>
  ),
  pin: (
    <>
      <rect x="7" y="3" width="10" height="3" rx="1" />
      <rect x="8.5" y="5" width="7" height="7" rx="0" />
      <rect x="5" y="11" width="14" height="3.5" rx="1" />
      <rect x="10.6" y="16" width="2.8" height="5" rx="1" />
    </>
  ),
  plugins: (
    <>
      <rect x="6.5" y="3" width="3.5" height="5" rx="1" />
      <rect x="14" y="3" width="3.5" height="5" rx="1" />
      <rect x="3" y="9.5" width="18" height="6" rx="2" />
      <rect x="10" y="17" width="4" height="4" rx="1" />
    </>
  ),
  profiles: (
    <>
      <rect x="8" y="3" width="8" height="8" rx="2.5" />
      <path d="M7 12.5h10a4 4 0 0 1 4 4V20a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-3.5a4 4 0 0 1 4-4z" />
    </>
  ),
  purge: (
    <g transform="translate(12 12) scale(.86) translate(-10.78 -12.7) rotate(40 12 12)">
      <rect x="10.5" y="-0.5" width="3" height="10.5" rx="1" />
      <rect x="6.5" y="11.4" width="11" height="3" rx="1" />
      <path d="M6.9 15.9h2.6v6H6.2a1 1 0 0 1-1-1.2zM11 15.9h2v6h-2zM14.5 15.9h2.6l1.7 4.8a1 1 0 0 1-1 1.2h-3.3z" />
    </g>
  ),
  recommended: (
    <path d="M6.8 3h10.4a1.4 1.4 0 0 1 1.4 1.4V20.4a.6.6 0 0 1-1 .45L12 16.2l-5.6 4.65a.6.6 0 0 1-1-.45V4.4A1.4 1.4 0 0 1 6.8 3z" />
  ),
  reload: (
    <>
      <path
        d="M17.7 7.2A7.3 7.3 0 1 0 19.3 12.6"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.8"
      />
      <path d="M20.9 2.9v7.7h-7.7z" />
    </>
  ),
  replace: (
    <>
      <rect x="3" y="5.5" width="11" height="3.5" rx="1" />
      <path
        d="M16.4 3.6 20.8 7.25l-4.4 3.65z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <rect x="10" y="15" width="11" height="3.5" rx="1" />
      <path
        d="M7.6 13.1 3.2 16.75l4.4 3.65z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </>
  ),
  restore: (
    <g transform="translate(.5 .6)">
      <path
        d="M7.2 3.8 2.8 8l4.4 4.2z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <path d="M9.8 8h4.4a5 5 0 0 1 0 10H6" fill="none" stroke="currentColor" strokeWidth="3.5" />
    </g>
  ),
  run: (
    <g transform="translate(.5 0)">
      <path
        d="M6.5 4.6 10.2 6.9v10.2l-3.7 2.3z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
      <path
        d="M13.4 8.9 18.4 12l-5 3.1z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </g>
  ),
  search: (
    <>
      <rect
        x="4.5"
        y="4.5"
        width="10.5"
        height="10.5"
        rx="3.4"
        fill="none"
        stroke="currentColor"
        strokeWidth="3"
      />
      <path d="M16.3 16.3 20 20" fill="none" stroke="currentColor" strokeWidth="3.2" />
    </>
  ),
  menus: (
    <path
      fillRule="evenodd"
      d="M6.75 3.5h10.5a3.75 3.75 0 0 1 0 7.5H6.75a3.75 3.75 0 0 1 0-7.5zm10.5 1.9a1.85 1.85 0 1 0 0 3.7 1.85 1.85 0 0 0 0-3.7zM6.75 13h10.5a3.75 3.75 0 0 1 0 7.5H6.75a3.75 3.75 0 0 1 0-7.5zm0 1.9a1.85 1.85 0 1 0 0 3.7 1.85 1.85 0 0 0 0-3.7z"
    />
  ),
  outfits: (
    <path d="M8.6 3.2 3 6.4l2.1 4.3 2-.9V20.8h9.8V9.8l2 .9L21 6.4l-5.6-3.2a3.4 3.4 0 0 1-6.8 0z" />
  ),
  clothing: (
    <path d="M12 2.2a3.7 3.7 0 1 0 0 7.4 3.7 3.7 0 0 0 0-7.4zM7.7 10.6 4 21.2h16l-3.7-10.6a6.4 6.4 0 0 1-8.6 0z" />
  ),
  looks: (
    <path
      fillRule="evenodd"
      d="M12 2.8a9.2 9.2 0 1 0 0 18.4c1.5 0 2.3-1 2.3-2.1 0-1.2-1-1.6-1-2.7 0-1 .8-1.7 1.9-1.7h2.3c2.2 0 3.7-1.6 3.7-3.8 0-4.6-4.1-8.1-9.2-8.1zM6.9 14.6a1.6 1.6 0 1 1 0-3.2 1.6 1.6 0 0 1 0 3.2zM9 9.3a1.6 1.6 0 1 1 0-3.2 1.6 1.6 0 0 1 0 3.2zm6 0a1.6 1.6 0 1 1 0-3.2 1.6 1.6 0 0 1 0 3.2z"
    />
  ),
  settings: (
    <path
      fillRule="evenodd"
      d="M11 2.5a2 2 0 0 1 2 0l6.5 3.75a2 2 0 0 1 1 1.73v8.04a2 2 0 0 1-1 1.73L13 21.5a2 2 0 0 1-2 0l-6.5-3.75a2 2 0 0 1-1-1.73V7.98a2 2 0 0 1 1-1.73zM9.8 8.3a1.5 1.5 0 0 0-1.5 1.5v4.4a1.5 1.5 0 0 0 1.5 1.5h4.4a1.5 1.5 0 0 0 1.5-1.5V9.8a1.5 1.5 0 0 0-1.5-1.5z"
    />
  ),
  sort: (
    <>
      <rect x="3" y="4.5" width="18" height="4" rx="1" />
      <rect x="3" y="10" width="12" height="4" rx="1" />
      <rect x="3" y="15.5" width="6" height="4" rx="1" />
    </>
  ),
  suggested: (
    <>
      <path d="M12 2a7 7 0 0 0-4.2 12.6c.6.5.9 1.1.9 1.9h6.6c0-.8.3-1.4.9-1.9A7 7 0 0 0 12 2z" />
      <rect x="8.7" y="18" width="6.6" height="4" rx="1.4" />
    </>
  ),
  tools: (
    <>
      <rect x="3" y="3.5" width="18" height="6.5" rx="1.5" />
      <rect x="9.75" y="11.5" width="4.5" height="9" rx="1" />
    </>
  ),
  warning: (
    <>
      <path
        d="M12 2.8 21.2 12 12 21.2 2.8 12z"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.4"
        strokeLinejoin="round"
      />
      <rect x="10.6" y="7" width="2.8" height="6" rx="0.8" />
      <rect x="10.6" y="14.4" width="2.8" height="2.8" rx="0.8" />
    </>
  ),
  xedit: (
    <>
      <rect x="3" y="3.5" width="9" height="4.5" rx="1" />
      <rect x="12" y="9.75" width="9" height="4.5" rx="1" />
      <rect x="12" y="16" width="9" height="4.5" rx="1" />
      <rect x="4.5" y="9.5" width="3" height="10.25" rx="1" />
      <rect x="6" y="10.5" width="4.5" height="3" rx="0" />
      <rect x="6" y="16.75" width="4.5" height="3" rx="0" />
    </>
  ),
}
export type IconName = keyof typeof shapes

export function Icon({ name, className = '' }: { name: IconName; className?: string }) {
  return (
    <svg className={'i ' + className} viewBox="0 0 24 24" aria-hidden="true">
      {shapes[name]}
    </svg>
  )
}

export function Logo({ size = 24 }: { size?: number }) {
  return (
    <svg
      className="at-logo"
      viewBox="0 0 48 48"
      width={size}
      height={size}
      fill="currentColor"
      aria-hidden="true"
    >
      <path d="M20 4H32Q44 4 44 16V41Q44 44 41 44H36.5Q33.5 44 33.5 41V18Q33.5 14.5 30 14.5H25Q22.6 14.5 21.7 16.8L12.2 42Q11.4 44 9.3 44H5.8Q2.7 44 3.8 41.1L16 8Q17.4 4 20 4Z" />
      <rect x="21" y="26" width="9.2" height="9.2" rx="2.6" />
    </svg>
  )
}

/** The small arrow of lists that open and of buttons with a menu. */
export function Arrow() {
  return (
    <svg viewBox="0 0 8 10" width="8" height="10" aria-hidden="true">
      <path d="M1.4 1.5a.6.6 0 0 1 .95-.5l4.6 3.5a.6.6 0 0 1 0 1L2.35 9a.6.6 0 0 1-.95-.5z" />
    </svg>
  )
}
