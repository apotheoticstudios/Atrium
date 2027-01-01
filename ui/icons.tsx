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
  // People, and what groups of them are.
  people: (
    <>
      <circle cx="8" cy="7.5" r="3.7" />
      <path d="M1.8 20.5V17A4.6 4.6 0 0 1 6.4 12.4h3.2A4.6 4.6 0 0 1 14.2 17v3.5z" />
      <circle cx="17.2" cy="8.5" r="2.9" />
      <path d="M16 20.5V17c0-1.7-.6-3.3-1.6-4.5.5-.2 1-.3 1.6-.3h2.2a4 4 0 0 1 4 4v4.3z" />
    </>
  ),
  person: (
    <>
      <circle cx="12" cy="7" r="4.3" />
      <path d="M4.3 21.2v-3.2a5.3 5.3 0 0 1 5.3-5.3h4.8a5.3 5.3 0 0 1 5.3 5.3v3.2z" />
    </>
  ),
  crown: (
    <>
      <path d="M2.6 7.2a1 1 0 0 1 1.6-.9L8 9.2l3.2-5.4a.95.95 0 0 1 1.6 0L16 9.2l3.8-2.9a1 1 0 0 1 1.6.9L19.8 15.8H4.2z" />
      <rect x="4.2" y="17.4" width="15.6" height="3.4" rx="1" />
    </>
  ),
  axe: (
    <>
      <rect x="10.6" y="2" width="2.8" height="20" rx="1" />
      <path d="M9.3 4.8C7.2 5.5 4.8 5.1 3 3.6c-1.2 4.2-1.2 6.7 0 10.8 1.8-1.5 4.2-1.9 6.3-1.2zM14.7 4.8c2.1.7 4.5.3 6.3-1.2 1.2 4.2 1.2 6.7 0 10.8-1.8-1.5-4.2-1.9-6.3-1.2z" />
    </>
  ),
  magic: (
    <>
      <path d="M9.8 2.5c.9 5.6 2.9 7.6 8.5 8.5-5.6.9-7.6 2.9-8.5 8.5-.9-5.6-2.9-7.6-8.5-8.5 5.6-.9 7.6-2.9 8.5-8.5z" />
      <path d="M18.4 13.8c.5 2.8 1.4 3.7 4.2 4.2-2.8.5-3.7 1.4-4.2 4.2-.5-2.8-1.4-3.7-4.2-4.2 2.8-.5 3.7-1.4 4.2-4.2z" />
    </>
  ),
  sun: (
    <>
      <circle cx="12" cy="12" r="4.6" />
      {[0, 45, 90, 135, 180, 225, 270, 315].map((turn) => (
        <rect
          key={turn}
          x="10.7"
          y="1.5"
          width="2.6"
          height="4.3"
          rx="1"
          transform={`rotate(${turn} 12 12)`}
        />
      ))}
    </>
  ),
  shield: <path d="M12 2.2 20.5 5v6.5c0 5-3.5 8.5-8.5 10.3-5-1.8-8.5-5.3-8.5-10.3V5z" />,
  swords: (
    <>
      {[45, -45].map((turn) => (
        <g key={turn} transform={`rotate(${turn} 12 12)`}>
          <path d="M12-1.5 13.5 1.2V14h-3V1.2z" />
          <rect x="7.8" y="14.8" width="8.4" height="2.6" rx=".8" />
          <rect x="10.6" y="18.2" width="2.8" height="5" rx="1" />
        </g>
      ))}
    </>
  ),
  wings: (
    <path d="M11 9.5 1.5 3.5c0 3.2 1.5 5.5 4.3 6.8l-3-.2c.7 2.7 2.5 4.3 5.2 4.8l-2.3.6c1.1 2.1 2.9 3.1 5.3 3zM13 9.5l9.5-6c0 3.2-1.5 5.5-4.3 6.8l3-.2c-.7 2.7-2.5 4.3-5.2 4.8l2.3.6c-1.1 2.1-2.9 3.1-5.3 3z" />
  ),
  wolf: (
    <path
      fillRule="evenodd"
      d="M3.2 2.2 9 6.5h6l5.8-4.3.7 9.8-4 3.8-2.3 5a1.3 1.3 0 0 1-1.2.8h-4a1.3 1.3 0 0 1-1.2-.8l-2.3-5-4-3.8zM6.8 10.8l3.9 3.1.3-2.2zm10.4 0-4.2.9.3 2.2z"
    />
  ),
  lock: (
    <>
      <path
        d="M7.2 10V6.8a4.3 4.3 0 0 1 8.4-1.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.6"
      />
      <path
        fillRule="evenodd"
        d="M5.7 10h12.6A1.7 1.7 0 0 1 20 11.7v8.1a1.7 1.7 0 0 1-1.7 1.7H5.7A1.7 1.7 0 0 1 4 19.8v-8.1A1.7 1.7 0 0 1 5.7 10zM12 12.8a1.9 1.9 0 0 0-1 3.5v2.4h2v-2.4a1.9 1.9 0 0 0-1-3.5z"
      />
    </>
  ),
  hood: (
    <>
      <path
        fillRule="evenodd"
        d="M12 1.8C7 1.8 4 6.5 4 12c0 4 .5 7.2 1.3 9.8h13.4C19.5 19.2 20 16 20 12c0-5.5-3-10.2-8-10.2zM12 6.8c2.7 0 4.3 2.5 4.3 5.7S14.6 18 12 18s-4.3-2.3-4.3-5.5S9.3 6.8 12 6.8z"
      />
      <circle cx="10.2" cy="12.2" r="1" />
      <circle cx="13.8" cy="12.2" r="1" />
    </>
  ),
  crossbow: (
    <>
      <path d="M12 1.2 15.2 6h-1.9v15a1.3 1.3 0 0 1-2.6 0V6H8.8z" />
      <path
        d="M2.8 14.5C4 9.8 7.5 8.4 12 8.4s8 1.4 9.2 6.1"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.6"
      />
      <path d="M2.8 14.5 12 17l9.2-2.5" fill="none" stroke="currentColor" strokeWidth="1.3" />
    </>
  ),
  bat: (
    <path d="m12 18.5-2.1-3.6c-1-.9-2.2-1-3.3-.2-.9-1.4-2.4-1.7-4.3-.9.5-2.7.2-5-1.1-7.3 3.7-.4 6.6.4 8.6 2.3l.6-3L12 8l1.6-2.2.6 3c2-1.9 4.9-2.7 8.6-2.3-1.3 2.3-1.6 4.6-1.1 7.3-1.9-.8-3.4-.5-4.3.9-1.1-.8-2.3-.7-3.3.2z" />
  ),
  skull: (
    <path
      fillRule="evenodd"
      d="M12 2.2a8.3 8.3 0 0 0-8.3 8.3c0 2.9 1.3 5 3.3 6.3v3.2a1.7 1.7 0 0 0 1.7 1.7h6.6a1.7 1.7 0 0 0 1.7-1.7v-3.2c2-1.3 3.3-3.4 3.3-6.3A8.3 8.3 0 0 0 12 2.2zM8.5 8.8a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4zm7 0a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4zM12 14.2l1.5 2.9h-3z"
    />
  ),
  antlers: (
    <path
      d="M12 21.5v-6.3M12 15.2C7.8 14.5 5 11.2 5 4M12 15.2c4.2-.7 7-4 7-11.2M6.2 10 2.5 8.2M17.8 10l3.7-1.8M8.2 13l1.3-5M15.8 13l-1.3-5"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.4"
      strokeLinecap="round"
    />
  ),
  dagger: (
    <g transform="rotate(45 12 12)">
      <path d="M12-1.5 14.6 2.5V14H9.4V2.5z" />
      <rect x="6.5" y="15" width="11" height="2.8" rx="1" />
      <rect x="10.4" y="18.8" width="3.2" height="5" rx="1" />
    </g>
  ),
  bowl: (
    <>
      <circle cx="12" cy="6.3" r="3.8" />
      <path d="M2.8 12h18.4c0 4-2.3 6.7-5.7 7.9v1.6h-7v-1.6C5.1 18.7 2.8 16 2.8 12z" />
    </>
  ),
  mug: (
    <>
      <path d="M3.5 7.4a2.7 2.7 0 0 1 2.2-4.3 3.8 3.8 0 0 1 7.1 0A2.7 2.7 0 0 1 15 7.4z" />
      <rect x="3.5" y="9" width="11.5" height="12.5" rx="1.6" />
      <path
        d="M15 11.7h2.7a2.2 2.2 0 0 1 2.2 2.2v2.2a2.2 2.2 0 0 1-2.2 2.2H15"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.4"
      />
    </>
  ),
  pitchfork: (
    <>
      <rect x="10.7" y="2" width="2.6" height="20" rx="1" />
      <path
        d="M5 2.2v5.3a3.3 3.3 0 0 0 3.3 3.3h7.4A3.3 3.3 0 0 0 19 7.5V2.2"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.6"
      />
    </>
  ),
  house: (
    <path d="M10.9 2.7a1.7 1.7 0 0 1 2.2 0l8.2 7.2a1 1 0 0 1-.7 1.8H19v8.3a1.5 1.5 0 0 1-1.5 1.5h-3.1V15H9.6v6.5H6.5A1.5 1.5 0 0 1 5 20v-8.3H3.4a1 1 0 0 1-.7-1.8z" />
  ),
  // Kinds of clothes, and pieces of them.
  strong: (
    <>
      <path d="M8.2 5.2 12 7.6l3.8-2.4 2.6 3.6-1.2 4 1 6.8c-1.9 1.3-3.9 1.9-6.2 1.9s-4.3-.6-6.2-1.9l1-6.8-1.2-4z" />
      <path d="M6.9 4.3 1.2 1.8l.6 8.7 2.8.7-.6-2.7zM17.1 4.3l5.7-2.5-.6 8.7-2.8.7.6-2.7z" />
    </>
  ),
  heavy: (
    <>
      <path d="M8.2 4.2 12 6.6l3.8-2.4 2.6 3.6-1.2 4.5 1 7.3c-1.9 1.3-3.9 1.9-6.2 1.9s-4.3-.6-6.2-1.9l1-7.3-1.2-4.5z" />
      <path d="M6.7 3.7C3.7 3.5 1.7 5.4 1.5 9.3l2.9.9-.4-2.7zM17.3 3.7c3-.2 5 1.7 5.2 5.6l-2.9.9.4-2.7z" />
    </>
  ),
  light: (
    <path
      fillRule="evenodd"
      d="M8 2.5 4 5l1.9 5.3L4.6 21.5h14.8l-1.3-11.2L20 5l-4-2.5-4 4.3zM10.9 9.8h2.2v1.7h-2.2zm0 3.3h2.2v1.7h-2.2zm0 3.3h2.2v1.7h-2.2z"
    />
  ),
  robes: (
    <path
      fillRule="evenodd"
      d="M12 1.5a4.9 4.9 0 0 0-4.9 4.9c0 1.2.4 2.3 1 3.2L2.6 14l2.1 3.2 2.2-1.4L5.2 22.5h13.6l-1.7-6.7 2.2 1.4 2.1-3.2-5.5-4.4c.6-.9 1-2 1-3.2A4.9 4.9 0 0 0 12 1.5zM12 4.2a2.2 2.2 0 0 1 2.2 2.3c0 1.4-.9 2.5-2.2 2.5s-2.2-1.1-2.2-2.5A2.2 2.2 0 0 1 12 4.2z"
    />
  ),
  fine: (
    <>
      <path d="M8.8 2.2 5.5 4l1.4 5.8 1.5 1.7h7.2l1.5-1.7L18.5 4l-3.3-1.8L12 5.8z" />
      <path d="M8.4 13h7.2l3.9 8.5H4.5z" />
    </>
  ),
  simple: (
    <>
      <path d="M8.6 2.7 2.8 6l2.2 4.5 2-1V13h10V9.5l2 1L21.2 6l-5.8-3.3a3.4 3.4 0 0 1-6.8 0z" />
      <rect x="7" y="14.8" width="10" height="6.7" rx="1" />
    </>
  ),
  boots: (
    <>
      <path d="M6.3 2.5h7v10.2l5 2a3.5 3.5 0 0 1 2.2 3.2v.6H6.3z" />
      <rect x="6.3" y="19.8" width="14.2" height="2.2" rx=".6" />
    </>
  ),
  gloves: (
    <>
      <path d="M6.5 15V7a1.6 1.6 0 0 1 3.2 0V4a1.6 1.6 0 0 1 3.2 0v1a1.6 1.6 0 0 1 3.2 0v5l1.2-1.5a1.6 1.6 0 0 1 2.5 2L16.6 15z" />
      <rect x="6" y="16.6" width="11" height="5" rx="1" />
    </>
  ),
  helmet: (
    <path d="M12 2.2a8.3 8.3 0 0 0-8.3 8.3v9.3a1.7 1.7 0 0 0 1.7 1.7h4.5v-7.3H7v-2.8h10v2.8h-2.9v7.3h4.5a1.7 1.7 0 0 0 1.7-1.7v-9.3A8.3 8.3 0 0 0 12 2.2z" />
  ),
  cloak: (
    <path d="M12 2.2c-2.7 0-4.7 1.2-5.2 3.2C5.4 10.6 4.2 15.8 3 21c2.7.9 4.9 1 6.7.3L12 8.5l2.3 12.8c1.8.7 4 .6 6.7-.3-1.2-5.2-2.4-10.4-3.8-15.6-.5-2-2.5-3.2-5.2-3.2z" />
  ),
  skimpy: (
    <>
      <path d="M6.9 2.2h2.3v2.6c0 1.9 1.1 3.1 2.8 3.1s2.8-1.2 2.8-3.1V2.2h2.3v3.6c0 2 .7 3.2 2.1 4.1l-1.3 3.6H6.1L4.8 9.9c1.4-.9 2.1-2.1 2.1-4.1z" />
      <path d="M6.3 16h11.4l2.1 5.8H4.2z" />
    </>
  ),
  night: <path d="M14.6 2.4A9.8 9.8 0 1 0 21.7 15a8.1 8.1 0 0 1-7.1-12.6z" />,
  hat: (
    <>
      <path d="M6.9 14.4 8.4 5.7a2.4 2.4 0 0 1 2.4-2h2.4a2.4 2.4 0 0 1 2.4 2l1.5 8.7c-3.2.6-7 .6-10.2 0z" />
      <path d="M1.6 14.8c3 1.2 6.5 1.7 10.4 1.7s7.4-.5 10.4-1.7c.4 2.9-4 5.3-10.4 5.3S1.2 17.7 1.6 14.8z" />
    </>
  ),
  bag: (
    <path
      fillRule="evenodd"
      d="M8 7.2V6a4 4 0 0 1 8 0v1.2h2a1.6 1.6 0 0 1 1.6 1.5l1 11.2a1.6 1.6 0 0 1-1.6 1.7H5a1.6 1.6 0 0 1-1.6-1.7l1-11.2A1.6 1.6 0 0 1 6 7.2zm2.5 0h3V6a1.5 1.5 0 0 0-3 0z"
    />
  ),
  ring: (
    <>
      <path d="M8.4 1.6h7.2l2 3L12 9 6.4 4.6z" />
      <circle cx="12" cy="15.2" r="5.6" fill="none" stroke="currentColor" strokeWidth="2.6" />
    </>
  ),
  necklace: (
    <>
      <path
        d="M4.2 2.5c0 7 3.2 11 7.8 11s7.8-4 7.8-11"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.4"
      />
      <path d="m12 12.4 3.6 4.4-3.6 5-3.6-5z" />
    </>
  ),
  // Places on somebody.
  face: (
    <path
      fillRule="evenodd"
      d="M12 2.2c-4.7 0-7.5 3.1-7.5 7.8 0 5.7 3.2 11.8 7.5 11.8s7.5-6.1 7.5-11.8c0-4.7-2.8-7.8-7.5-7.8zM8 9.8h3v2H8zm5 0h3v2h-3zm-3.5 6h5v1.8h-5z"
    />
  ),
  hand: (
    <path d="M5.5 14V7.5a1.7 1.7 0 0 1 3.4 0V4.2a1.7 1.7 0 0 1 3.4 0v.6a1.7 1.7 0 0 1 3.4 0V11l1.5-2a1.7 1.7 0 0 1 2.7 2.1L16.5 17.5c-1.2 2.6-3 4-5.5 4-3.4 0-5.5-2.6-5.5-7.5z" />
  ),
  foot: (
    <>
      <path d="M9.7 8.8c3.2 0 5.8 2 5.8 5.2s-1.6 3.2-1.6 5.2-1.3 3-3.1 3-3.1-1.3-3.1-3.7-2.6-3.3-2.6-6 1.7-3.7 4.6-3.7z" />
      <circle cx="6.4" cy="5" r="2.3" />
      <circle cx="11.1" cy="4.6" r="1.7" />
      <circle cx="14.7" cy="6" r="1.5" />
      <circle cx="17.3" cy="8.6" r="1.3" />
    </>
  ),
  figure: (
    <>
      <circle cx="12" cy="4.7" r="3" />
      <path d="M8 8.9h8a2.5 2.5 0 0 1 2.5 2.5v5h-2.7V22h-7.6v-5.6H5.5v-5A2.5 2.5 0 0 1 8 8.9z" />
    </>
  ),
  woman: (
    <>
      <circle cx="12" cy="4.7" r="3" />
      <path d="M9.7 8.9h4.6l4.7 8.6h-3.7V22H8.7v-4.5H5z" />
    </>
  ),
  /** Cloth that moves. */

  /** Something in 3D that can be turned. */
  model: (
    <path
      fillRule="evenodd"
      d="M12 1.8 21 7v10l-9 5.2L3 17V7zM12 4.7 7 7.6l5 2.9 5-2.9zM5.5 10v5.6l5.2 3v-5.7zm13 0-5.2 2.9v5.7l5.2-3z"
    />
  ),
  // Kinds of settings.
  switch: (
    <path
      fillRule="evenodd"
      d="M8 5.5h8a6.5 6.5 0 0 1 0 13H8a6.5 6.5 0 0 1 0-13zm8 2.6a3.9 3.9 0 1 0 0 7.8 3.9 3.9 0 0 0 0-7.8z"
    />
  ),
  number: (
    <>
      <rect x="2" y="5.3" width="8.2" height="3.4" rx="1" />
      <circle cx="15" cy="7" r="4" />
      <rect x="19.8" y="5.3" width="2.2" height="3.4" rx="1" />
      <rect x="2" y="15.3" width="2.2" height="3.4" rx="1" />
      <circle cx="9" cy="17" r="4" />
      <rect x="13.8" y="15.3" width="8.2" height="3.4" rx="1" />
    </>
  ),
  choice: (
    <>
      <rect x="2.5" y="3" width="4.4" height="4.4" rx="1.2" />
      <rect x="9.2" y="3.5" width="12.3" height="3.4" rx="1" />
      <rect x="2.5" y="9.8" width="4.4" height="4.4" rx="1.2" />
      <rect x="9.2" y="10.3" width="12.3" height="3.4" rx="1" />
      <rect x="2.5" y="16.6" width="4.4" height="4.4" rx="1.2" />
      <rect x="9.2" y="17.1" width="12.3" height="3.4" rx="1" />
    </>
  ),
  text: (
    <>
      <rect x="3" y="3" width="18" height="4.4" rx="1" />
      <rect x="9.8" y="4" width="4.4" height="17.5" rx="1" />
    </>
  ),
  colour: <path d="M12 1.5c4 4.6 8 8.6 8 13a8 8 0 0 1-16 0c0-4.4 4-8.4 8-13z" />,
  /** One key of a keyboard, seen from above. */
  key: (
    <path
      fillRule="evenodd"
      d="M5 2h14a3 3 0 0 1 3 3v14a3 3 0 0 1-3 3H5a3 3 0 0 1-3-3V5a3 3 0 0 1 3-3zm.6 2.4a1.2 1.2 0 0 0-1.2 1.2v11.2A1.2 1.2 0 0 0 5.6 18h12.8a1.2 1.2 0 0 0 1.2-1.2V5.6a1.2 1.2 0 0 0-1.2-1.2zM10.6 6.5h2.800l3 9.300h-2.700l-.5-1.700h-2.400l-.5 1.700H7.600zm1.400 3-.7 2.600h1.400z"
    />
  ),
  // What happened to settings.
  save: (
    <path
      fillRule="evenodd"
      d="M5 3h11.2L21 7.8V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zm2.5 2.5v4h7v-4zM7 13v5.5h10V13z"
    />
  ),
  changed: (
    <path d="M15.4 3.6a2 2 0 0 1 2.8 0l2.2 2.2a2 2 0 0 1 0 2.8L9 20l-5.4 1.4a.8.8 0 0 1-1-1L4 15z" />
  ),
  /** The next of several pictures. The style sheet turns it around for the one before. */
  next: (
    <g transform="translate(-2.4 0) rotate(45 12 12)">
      <rect x="6.5" y="6" width="11.5" height="4" rx="1" />
      <rect x="14" y="6" width="4" height="11.5" rx="1" />
    </g>
  ),
  /** Back to what it was. */
  undo: (
    <path d="M9.5 3.2v4H14a6.9 6.9 0 0 1 0 13.800H7.5v-3.400H14a3.5 3.5 0 0 0 0-7H9.5v4a.8.8 0 0 1-1.300.6L2 9.5a.8.8 0 0 1 0-1.200l6.200-5.700a.8.8 0 0 1 1.300.6z" />
  ),
  earlier: (
    <path
      fillRule="evenodd"
      d="M12 2.5a9.5 9.5 0 1 0 0 19 9.5 9.5 0 0 0 0-19zm-1.4 4h2.8v4.9l3.2 2.2-1.6 2.3-4.4-3z"
    />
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
