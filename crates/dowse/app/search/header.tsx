// The window's title bar: the menu, back and forward, the search box with
// its options, and the tools beside the window's own buttons.
import { type Cmd, Field, type Icon } from "dowse-native";
import { View } from "nsh";
import { TitleBar } from "nsh/base";
import { tip } from "../shortcuts";
import { IconButton } from "../ui/button";
import { MainMenu, MoreMenu } from "./menus";
import { useState } from "./state";

export function Header() {
  const { window, chrome } = useState();
  return (
    <TitleBar class="h-[46px] flex-none border-b border-border bg-sidebar">
      <View class="h-full flex-1 flex-row items-center gap-3 px-3">
        <Navigation />
        <View class="max-w-[960px] flex-1">
          <Field
            window={window}
            of="search"
            placeholder="Search code…  e.g. parse config lang:rust -path:tests"
            icon="search"
            size="medium"
            clearable
            disabled={chrome().body === "welcome"}
          >
            <Options />
          </Field>
        </View>
        <If when={chrome().pathFilter}>
          <View class="w-[280px] flex-none">
            <Field
              window={window}
              of="path"
              placeholder="Filter paths: src *.rs !test"
              icon="funnel"
              size="medium"
              clearable
              disabled={chrome().body === "welcome"}
            />
          </View>
        </If>
        {/* Somewhere to take hold of the window, however narrow. */}
        <View class="w-10 flex-none" />
        <View class="ml-auto flex-none flex-row items-center gap-1">
          <PaneButton
            icon="panelRight"
            open={chrome().preview}
            hide="Hide the preview"
            show="Show the preview"
            command="togglePreview"
          />
          <MoreMenu />
        </View>
      </View>
    </TitleBar>
  );
}

function Navigation() {
  const { chrome, run } = useState();
  return (
    <View class="flex-none flex-row items-center gap-0.5">
      <MainMenu />
      <PaneButton
        icon="panelLeft"
        open={chrome().sidebar}
        hide="Hide the filters"
        show="Show the filters"
        command="toggleSidebar"
      />
      <IconButton
        icon="arrowLeft"
        label={chrome().back}
        disabled={!chrome().canGoBack}
        onPress={() => run("goBack")}
      />
      <IconButton
        icon="arrowRight"
        label={chrome().forward}
        disabled={!chrome().canGoForward}
        onPress={() => run("goForward")}
      />
    </View>
  );
}

/** Shows and hides a pane of the results page. */
function PaneButton(props: {
  icon: Icon;
  open: boolean;
  hide: string;
  show: string;
  command: Cmd;
}) {
  const { chrome, run } = useState();
  return (
    <IconButton
      icon={props.icon}
      label={tip(props.command, props.open ? props.hide : props.show)}
      selected={chrome().panes && props.open}
      disabled={!chrome().panes}
      onPress={() => run(props.command)}
    />
  );
}

/** How the query is matched, inside the search box. */
function Options() {
  const { chrome, run } = useState();
  return (
    <View class="flex-none flex-row items-center gap-0.5">
      <IconButton
        icon="caseSensitive"
        label={tip("toggleCaseSensitive", "Match case")}
        strong
        selected={chrome().caseSensitive}
        onPress={() => run("toggleCaseSensitive")}
      />
      <IconButton
        icon="wholeWord"
        label={tip("toggleWholeWord", "Match whole word")}
        strong
        selected={chrome().wholeWord}
        onPress={() => run("toggleWholeWord")}
      />
      <IconButton
        icon="regex"
        label={`${tip("toggleRegex", "Whole query is one regular expression")}; use /…/ for a regex term`}
        strong
        selected={chrome().regex}
        onPress={() => run("toggleRegex")}
      />
      <IconButton
        icon="funnel"
        label={`${tip("focusPathFilter", "Filter paths")}; path: in the query does the same`}
        strong
        selected={chrome().pathFilter}
        onPress={() => run("togglePathFilter")}
      />
    </View>
  );
}
