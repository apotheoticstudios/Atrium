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
/** What people call the key with this number. */
export const keyName = (code: number) => (code < 1 ? 'No key' : (names.get(code) ?? `Key ${code}`))

const uses: Record<string, string> = {
  ...{ KeyW: 'Forward', KeyS: 'Back', KeyA: 'Strafe left', KeyD: 'Strafe right', Space: 'Jump' },
  ...{ ShiftLeft: 'Run', CapsLock: 'Always run', AltLeft: 'Sprint', ControlLeft: 'Sneak' },
  ...{ KeyC: 'Auto-move', KeyE: 'Activate', KeyR: 'Ready weapon', KeyZ: 'Shout', KeyT: 'Wait' },
  ...{ KeyF: 'Change view', Tab: 'Menu', KeyQ: 'Favorites', KeyI: 'Inventory', KeyP: 'Magic' },
  ...{ Slash: 'Skills', KeyM: 'Map', KeyJ: 'Journal', Escape: 'Pause', Backquote: 'Console' },
  ...{ F5: 'Quicksave', F9: 'Quickload', PrintScreen: 'Screenshot' },
}
const mouse: [number, string][] = [
  [256, 'Attack'],
  [257, 'Block'],
  [264, 'Zoom in'],
  [265, 'Zoom out'],
]
/**
 * What a new Skyrim does with a key, from its controlmap.txt.
 *
 * shortcut: players and mods can change these keys. Read ControlMap_Custom.txt in the folder of the
 * game if many do.
 */
export const gameUses = new Map([
  ...mouse,
  ...Object.entries(uses).map(([name, use]) => [codes.get(name)!, use] as const),
  ...[1, 2, 3, 4, 5, 6, 7, 8].flatMap((n) =>
    ['Digit', 'Numpad'].map((row) => [codes.get(row + n)!, `Hotkey ${n}`] as const),
  ),
])
