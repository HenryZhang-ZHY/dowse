// A search window: its frame, its keys, and what lies over its pages.
import { type Frame, Search, Shell } from "dowse-native";
import { computed, keymap, resource, signal, Text, View } from "nsh";
import { displays, Window } from "nsh/desktop";
import { Dialogs } from "../dialogs/dialogs";
import { RepositoriesPage } from "../repositories/page";
import { bindings } from "../shortcuts";
import { Toasts } from "../ui/toasts";
import { broughtForward, TITLE_BAR } from "../ui/window";
import { Header } from "./header";
import { Preview } from "./preview";
import { Results } from "./results";
import { ScopeBar } from "./scope";
import { Sidebar } from "./sidebar";
import { openState, type State, StateProvider, useState } from "./state";
import { StatusBar } from "./status";
import { TabStrip } from "./tabs";
import { Welcome } from "./welcome";

const SIZE = { width: 1280, height: 820 };
const MIN_SIZE = { width: 720, height: 480 };
/** How far each further window is from the one before it. */
const CASCADE = 28;

/** Where the window opened after `count` others goes: beside them. */
function placed(count: number): { x: number; y: number } | "center" {
  const area = displays().find((display) => display.primary)?.visibleBounds;
  if (!area) return "center";
  const step = CASCADE * (count % 8);
  return {
    x: area.origin.x + Math.max((area.size.width - SIZE.width) / 2, 0) + step,
    y: area.origin.y + Math.max((area.size.height - SIZE.height) / 2, 0) + step,
  };
}

export function SearchWindow(props: { frame: Frame }) {
  const { window, slot } = props.frame;
  const state = resource(() => openState(window));
  return (
    <Window
      id={`search-${window}`}
      title={state()?.chrome().title ?? "dowse"}
      defaultSize={SIZE}
      defaultPosition={placed(slot)}
      minSize={MIN_SIZE}
      titleBar={TITLE_BAR}
      closeOnPress={false}
      onClosePress={() => Search.close(window)}
      onOpenChange={(change) => {
        if (!change.open) Shell.closed(window);
      }}
      onFocusChange={(change) => {
        if (change.focused) Search.activated(window);
      }}
      ref={broughtForward(() => props.frame)}
    >
      <View class="flex-1 bg-background text-foreground">
        <If when={state()}>
          {(state) => (
            <StateProvider value={state()}>
              <Content />
            </StateProvider>
          )}
        </If>
      </View>
    </Window>
  );
}

function bindKeys({ window }: State) {
  for (const { command, keys, repeats } of bindings) {
    for (const stroke of keys) {
      keymap.bind(stroke, () => Search.press(window, command), { when: "always", repeat: repeats });
    }
  }
}

function Content() {
  const state = useState();
  bindKeys(state);
  const body = computed(() => state.chrome().body);
  const dropping = signal(false);
  return (
    <View
      class="relative flex-1"
      // A mouse's back and forward buttons.
      onAuxClick={(event) => {
        if (event.button === "back") state.run("goBack");
        if (event.button === "forward") state.run("goForward");
      }}
      onFileDragEnter={() => dropping.set(true)}
      onFileDragLeave={() => dropping.set(false)}
      onFileDrop={(event) => {
        dropping.set(false);
        Search.dropFiles(state.window, event.uris);
      }}
    >
      <Header />
      {body() === "welcome" ? (
        <Welcome />
      ) : body() === "search" ? (
        <SearchPage />
      ) : (
        <RepositoriesPage />
      )}
      <StatusBar />
      <If when={dropping()}>
        <DropHint />
      </If>
      <Dialogs />
      <Toasts window={state.window} toasts={state.toasts()} />
    </View>
  );
}

function SearchPage() {
  const { chrome } = useState();
  return (
    <View class="min-h-0 flex-1">
      <TabStrip />
      <ScopeBar />
      <View class="min-h-0 flex-1 flex-row">
        <If when={chrome().sidebar}>
          <Sidebar />
        </If>
        <Preview>
          <Results />
        </Preview>
      </View>
    </View>
  );
}

/** Says that the window takes what is dragged over it. */
function DropHint() {
  return (
    <View class="pointer-events-none absolute inset-0 items-center justify-center border-2 border-ring bg-background/75">
      <Text class="text-sm font-semibold">
        Drop folders to add them, or a workspace file to open it
      </Text>
    </View>
  );
}
