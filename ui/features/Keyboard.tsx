import { hint } from './Hint'
import { codeOf, keyName } from './keys'

/** The rows of a keyboard. A key has the width behind its `*`, and `-` is a gap. Before the `|`, each row is
 * 15 keys wide, and behind it 7.5. In a narrow window, that second part stands below the first. */
const ROWS = [
  'Escape - F1 F2 F3 F4 -*.5 F5 F6 F7 F8 -*.5 F9 F10 F11 F12 | -*.25 PrintScreen ScrollLock Pause -*4.25',
  'Backquote Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace*2 | -*.25 Insert Home PageUp -*.25 NumLock NumpadDivide NumpadMultiply NumpadSubtract',
  'Tab*1.5 KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Backslash*1.5 | -*.25 Delete End PageDown -*.25 Numpad7 Numpad8 Numpad9 NumpadAdd',
  'CapsLock*1.75 KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Enter*2.25 | -*3.5 Numpad4 Numpad5 Numpad6 -',
  'ShiftLeft*2.25 KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight*2.75 | -*1.25 ArrowUp -*1.25 Numpad1 Numpad2 Numpad3 NumpadEnter',
  'ControlLeft*1.25 -*1.25 AltLeft*1.25 Space*6.25 AltRight*1.25 -*2.5 ControlRight*1.25 | -*.25 ArrowLeft ArrowDown ArrowRight -*.25 Numpad0*2 NumpadDecimal -',
]
const PARTS = [0, 1].map((part) =>
  ROWS.flatMap((row) =>
    row
      .split(' | ')
      [part].split(' ')
      .map((one) => {
        const [name, width = 1] = one.split('*')
        return { code: codeOf(name), width: Number(width) }
      }),
  ),
)
/** The buttons of the mouse and its wheel. */
const MOUSE = [256, 257, 258, 259, 260, 264, 265]
const SHORT: Record<string, string> = {
  ...{
    Escape: 'Esc',
    Backspace: 'Back',
    'Print Screen': 'Prt',
    'Scroll Lock': 'Scr',
    Pause: 'Brk',
  },
  ...{ Insert: 'Ins', Delete: 'Del', 'Page Up': 'PgU', 'Page Down': 'PgD', 'Caps Lock': 'Caps' },
  ...{ Home: 'Hom' },
  ...{ 'Num Lock': 'Num', 'Num Multiply': '*', 'Num Divide': '/', 'Num Subtract': '-' },
  ...{ 'Num Add': '+', 'Num Decimal': '.', 'Num Enter': 'Ent', 'Up arrow': '↑', 'Down arrow': '↓' },
  ...{ 'Left arrow': '←', 'Right arrow': '→', 'Left mouse button': 'Left click' },
  ...{ 'Right mouse button': 'Right click', 'Middle mouse button': 'Middle click' },
}
const short = (code: number) => {
  const name = keyName(code)
  return SHORT[name] ?? name.replace(/^(Left|Right|Num) (?=\w+$)/, '')
}

/** What a key does. The game has some, the mods have others, and with both it is a mistake. */
export type KeyUse = { by: 'game' | 'mods' | 'twice'; says: string[] }
/** A picture of the keys that are used and those that are free. The list below has the same as text. */
export function Keyboard({
  uses,
  isKnown,
  chosen,
  choose,
}: {
  uses: Map<number, KeyUse>
  /** Which keys Skyrim has. */
  isKnown: boolean
  chosen?: number
  choose: (code?: number) => void
}) {
  const key = (code: number, span?: number) => {
    const use = uses.get(code)
    return (
      <button
        key={code}
        type="button"
        tabIndex={-1}
        disabled={!use}
        data-by={use?.by}
        data-chosen={chosen === code || undefined}
        style={span ? { gridColumn: `span ${span}` } : undefined}
        {...hint(use && [keyName(code), ...use.says].join('\n'))}
        onClick={() => choose(chosen === code ? undefined : code)}
      >
        {short(code)}
      </button>
    )
  }
  return (
    <div className="at-keys" aria-hidden="true">
      {PARTS.map((keys, part) => (
        <div key={part}>
          {keys.map(({ code, width }, i) =>
            code ? (
              key(code, width * 4)
            ) : (
              <i key={'gap' + i} style={{ gridColumn: `span ${width * 4}` }} />
            ),
          )}
        </div>
      ))}
      <div>
        <span className="t-small muted">Mouse</span>
        {MOUSE.map((code) => key(code))}
      </div>
      <p className="t-small muted">
        <b data-by="mods" /> Mods
        {isKnown && (
          <>
            <b data-by="game" /> Skyrim
          </>
        )}
        <b data-by="twice" /> Two things
        <b /> {isKnown ? 'Free' : 'No mod uses it'}
      </p>
    </div>
  )
}
