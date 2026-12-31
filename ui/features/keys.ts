/**
 * The numbers that SKSE has for keys, by what a browser calls them. Up to 255 they are the scan
 * codes of DirectInput. See InputMap.h of SKSE for those of the mouse and the controller.
 */
const rows: [number, string][] = [
  [1, 'Escape Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal'],
  [14, 'Backspace Tab KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight'],
  [28, 'Enter ControlLeft KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Backquote'],
  [42, 'ShiftLeft Backslash KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight'],
  [55, 'NumpadMultiply AltLeft Space CapsLock F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 NumLock ScrollLock'],
  [71, 'Numpad7 Numpad8 Numpad9 NumpadSubtract Numpad4 Numpad5 Numpad6 NumpadAdd'],
  [79, 'Numpad1 Numpad2 Numpad3 Numpad0 NumpadDecimal'],
  [86, 'IntlBackslash F11 F12'],
  [156, 'NumpadEnter ControlRight'],
  [181, 'NumpadDivide'],
  [183, 'PrintScreen AltRight'],
  [197, 'Pause'],
  [199, 'Home ArrowUp PageUp'],
  [203, 'ArrowLeft'],
  [205, 'ArrowRight'],
  [207, 'End ArrowDown PageDown Insert Delete'],
]
const codes = new Map(
  rows.flatMap(([first, names]) => names.split(' ').map((name, i) => [name, first + i] as const)),
)
/** The number of the key that was pressed, by its place on the keyboard as in the game. */
export const codeOf = (key: string) => codes.get(key)
/** The same for the buttons of the mouse. The left one is for the window itself. */
export const mouseCode = (button: number) => [undefined, 258, 257, 259, 260][button]
const good = [
  'KeyG KeyH KeyV KeyB KeyN KeyU KeyY KeyO KeyL KeyX KeyK KeyZ',
  'F6 F7 F8 F3 F4 F2 F1 F10 F11 Numpad0 Numpad1 Numpad2 Numpad3 Numpad4 Numpad5',
]
/** What to try for a hotkey, first the letters near the left hand. Steam takes pictures with F12. */
export const GOOD = good.flatMap((keys) => keys.split(' ').map((key) => codes.get(key)!))

const signs: Record<string, string> = {
  ...{ Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Semicolon: ';', Quote: "'" },
  ...{ Backquote: '`', Backslash: '\\', Comma: ',', Period: '.', Slash: '/', IntlBackslash: '<' },
  ...{ ControlLeft: 'Left Ctrl', ControlRight: 'Right Ctrl' },
}
const words = (name: string) =>
  signs[name] ??
  name
    .replace(/^(Key|Digit)/, '')
    .replace(/^(Shift|Alt)(Left|Right)$/, '$2 $1')
    .replace(/^Arrow(\w+)$/, '$1 arrow')
    .replace(/^Numpad(\w+)$/, 'Num $1')
    .replace(/(?<=[a-z])(?=[A-Z])/g, ' ')
const others = [
  'Left mouse button,Right mouse button,Middle mouse button,Mouse 4,Mouse 5,Mouse 6,Mouse 7',
  'Mouse 8,Wheel up,Wheel down,D-pad up,D-pad down,D-pad left,D-pad right,Start,Back',
  'Left stick,Right stick,LB,RB,A button,B button,X button,Y button,LT,RT',
]
const names = new Map([
  ...[...codes].map(([name, code]) => [code, words(name)] as const),
  ...others.flatMap((all) => all.split(',')).map((name, i) => [256 + i, name] as const),
])
/** Several keys are one value, as `42+47`: those that are held, and last the one to press. */
export const chordOf = (value: unknown) => {
  const keys = String(value ?? '')
    .split('+')
    .map(Number)
  return { key: keys.at(-1)!, held: keys.slice(0, -1) }
}
/** Shift, Ctrl, Alt and the key of Windows, each left and right. */
const HELD = [42, 54, 29, 157, 56, 184, 219, 220]
export const isHeld = (code: number) => HELD.includes(code)
/** The same number for both of a pair, since most mods do not care which one it is. */
export const kindOf = (code: number) => HELD.indexOf(code) >> 1
/** The same text for all that are the same keys to press. */
export const pressOf = (value: unknown) => {
  const { key, held } = chordOf(value)
  return [...held.map((code) => 'h' + kindOf(code)).sort(), key].join('+')
}
/** What people call the key with this number, or the keys. */
export const keyName = (value: unknown) => {
  const { key, held } = chordOf(value)
  const name = (code: number) => names.get(code) ?? `Key ${code}`
  return key > 0 ? [...held, key].map(name).join(' + ') : 'No key'
}
