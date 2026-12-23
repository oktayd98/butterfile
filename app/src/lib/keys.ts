export const MAC = navigator.userAgent.includes("Mac");

type Keys = { ctrlKey: boolean; metaKey: boolean };
/** The key for shortcuts and for adding to a selection: Command on macOS, Ctrl elsewhere. */
export const mod = (event: Keys) => (MAC ? event.metaKey : event.ctrlKey);

/** A right click. On macOS that is also Ctrl with the main button. */
export const secondary = (event: Keys & { button: number }) => event.button === 2 || (MAC && event.ctrlKey);

/** A shortcut as it is written on this system: "Ctrl+F" is ⌘F on macOS. */
export const keys = (text: string) => (MAC ? text.replace("Ctrl+", "⌘").replace("Alt+Left", "⌘[").replace("Alt+Right", "⌘]") : text);
