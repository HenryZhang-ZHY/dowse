// The commands' keys, which the state decides.
import { type Cmd, Shell } from "dowse-native";

export const bindings = await Shell.bindings();

const shortcuts = new Map(bindings.map((binding) => [binding.command, binding.shortcut]));

/** How the keys of `command` read on this machine. */
export const shortcut = (command: Cmd) => shortcuts.get(command);

/** `what`, followed by the shortcut of `command`. */
export function tip(command: Cmd, what: string): string {
  const keys = shortcut(command);
  return keys ? `${what} (${keys})` : what;
}
