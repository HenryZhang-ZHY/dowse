// What the app's windows have in common.
import type { Frame } from "dowse-native";
import { effect } from "nsh";
import type { WindowRef } from "nsh/desktop";

/** The windows' title bar, which is their header; the system draws its buttons over it. */
export const TITLE_BAR = { style: "hidden", height: 46 } as const;

/** Takes a window's ref, and brings the window to the front each time the state asks. */
export function broughtForward(frame: () => Frame | undefined) {
  let shown: WindowRef | undefined;
  effect(() => {
    if ((frame()?.focus ?? 0) > 0) shown?.focus();
  });
  return (window: WindowRef) => {
    shown = window;
  };
}
