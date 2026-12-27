// The developer tools window: the log as it is written, the metrics, and the
// latest searches.
import { type Frame, type Page, Search, Shell, Tools, type ToolsLook } from "dowse-native";
import { computed, keymap, View } from "nsh";
import { TitleBar } from "nsh/base";
import { currentWindow, Window } from "nsh/desktop";
import { bindings } from "../shortcuts";
import { Button } from "../ui/button";
import { Live } from "../ui/live";
import { type Choice, Segmented } from "../ui/marks";
import { Toasts } from "../ui/toasts";
import { broughtForward, TITLE_BAR } from "../ui/window";
import { Logs } from "./logs";
import { Metrics } from "./metrics";
import { Searches } from "./searches";

/** The number the state knows this window by. */
const WINDOW = 0;

export function ToolsWindow(props: { frame?: Frame }) {
  return (
    <Window
      id="devtools"
      title="Developer Tools — dowse"
      open={props.frame !== undefined}
      defaultSize={{ width: 1100, height: 720 }}
      defaultPosition="center"
      minSize={{ width: 640, height: 400 }}
      titleBar={TITLE_BAR}
      onOpenChange={(change) => {
        if (!change.open) Shell.closed(WINDOW);
      }}
      ref={broughtForward(() => props.frame)}
    >
      <View class="relative flex-1 bg-background text-foreground">
        <Live of={() => Tools.look()}>{(look) => <Content look={look} />}</Live>
        <Live of={() => Search.toasts(WINDOW)}>
          {(toasts) => <Toasts window={WINDOW} toasts={toasts()} />}
        </Live>
      </View>
    </Window>
  );
}

/** The keys that open the window close it too. */
function bindKeys() {
  const window = currentWindow();
  for (const { command, keys } of bindings) {
    if (command !== "devTools") continue;
    for (const stroke of keys) keymap.bind(stroke, () => window.close(), { when: "always" });
  }
}

const PAGES: Choice<Page>[] = [
  { value: "logs", label: "Logs" },
  { value: "metrics", label: "Metrics" },
  { value: "searches", label: "Searches" },
];

function Content(props: { look: () => ToolsLook }) {
  bindKeys();
  const page = computed(() => props.look().page);
  return (
    <View class="min-h-0 flex-1">
      <TitleBar class="h-[46px] flex-none border-b border-border bg-sidebar">
        <View class="h-full flex-1 flex-row items-center gap-2 px-3">
          <Segmented choices={PAGES} selected={page()} onChoose={(page) => Tools.showPage(page)} />
          <View class="flex-1" />
          <Button
            icon="clipboardCopy"
            tip="Copy the status, metrics and latest log records"
            onPress={() => Tools.copyDiagnostics()}
          >
            Copy Diagnostics
          </Button>
          <Button
            icon="folderOpen"
            tip="Show the log file in the file manager"
            onPress={() => Tools.showLogFile()}
          >
            Log File
          </Button>
        </View>
      </TitleBar>
      {page() === "logs" ? (
        <Logs look={props.look} />
      ) : page() === "metrics" ? (
        <Metrics />
      ) : (
        <Searches />
      )}
    </View>
  );
}
