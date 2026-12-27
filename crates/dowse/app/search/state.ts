// A search window's state as its pages read it. The state is Rust's; the
// pages follow it and ask for changes.
import { type Cmd, Search } from "dowse-native";
import { context } from "nsh";

export async function openState(window: number) {
  const [chrome, tabs, scope, facets, results, preview, status, toasts] = await Promise.all([
    Search.chrome(window),
    Search.tabs(window),
    Search.scope(window),
    Search.facets(window),
    Search.results(window),
    Search.preview(window),
    Search.status(window),
    Search.toasts(window),
  ]);
  return {
    /** The window's number, which requests name it by. */
    window,
    chrome,
    tabs,
    scope,
    facets,
    results,
    preview,
    status,
    toasts,
    run: (command: Cmd) => Search.run(window, command),
  };
}

export type State = Awaited<ReturnType<typeof openState>>;

const Shown = context<State | null>(null);

export const StateProvider = Shown.Provider;

/** The state of the window a component is in. Call it while it is made. */
export function useState(): State {
  const state = Shown();
  if (!state) throw new Error("not in a search window");
  return state;
}
