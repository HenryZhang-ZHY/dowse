// What a window shows before there is anything to search, and before anything
// is searched for.
import { type Cmd, Icon, Search, Shell } from "dowse-native";
import { platform, Text, View } from "nsh";
import { mono } from "../about";
import { shortcut } from "../shortcuts";
import { Button, IconButton, Link } from "../ui/button";
import { Note } from "../ui/marks";
import { Scrolling } from "../ui/scrolling";
import { useState } from "./state";

export function Welcome() {
  const { chrome, run } = useState();
  return (
    <Scrolling>
      <View class="min-h-full items-center justify-center gap-4 px-6 py-12">
        <Icon name="dowse" size={48} class="tint-foreground" />
        <Text class="text-center text-2xl font-semibold">Search across your repositories</Text>
        <Text class="max-w-[560px] text-center text-muted-foreground">
          Add the repositories you work with. Each gets a trigram index, in its .tgrep directory to
          share with the tgrep command-line tool, or outside it if you clean your working copies.
          Tag them, e.g. mirror, dev or owner:alice, to choose which ones a search covers.
        </Text>
        <View class="flex-row flex-wrap justify-center gap-2">
          <Button kind="primary" size="medium" icon="plus" onPress={() => run("addRepository")}>
            Add Repositories…
          </Button>
          <Button kind="outline" size="medium" icon="github" onPress={() => run("cloneFromGithub")}>
            Clone from GitHub…
          </Button>
          <Button
            kind="outline"
            size="medium"
            icon="folderOpen"
            onPress={() => run("openWorkspace")}
          >
            Open Workspace…
          </Button>
        </View>
        <Text class="text-center text-sm text-muted-foreground">
          Choosing a folder that holds several git repositories adds each of them.
        </Text>
        <If when={chrome().recent.length > 0}>
          <Recents />
        </If>
      </View>
    </Scrolling>
  );
}

function Recents() {
  const { window, chrome } = useState();
  return (
    <View class="items-center gap-1 pt-4">
      <Text class="text-sm text-muted-foreground">Recent workspaces</Text>
      <Each of={chrome().recent.slice(0, 5)} key={(recent) => recent.file}>
        {(recent) => (
          <View class="flex-row items-center gap-2">
            <Link class="text-sm" onPress={() => Search.openWorkspace(window, recent().file)}>
              {recent().name}
            </Link>
            <Note>{recent().folder}</Note>
            <IconButton
              icon="close"
              label="Remove from recent workspaces"
              onPress={() => Shell.forgetRecent(recent().file)}
            />
          </View>
        )}
      </Each>
    </View>
  );
}

const keys = (...commands: Cmd[]) => commands.map(shortcut).filter(Boolean).join("  ");

const TIPS: [string, string][] = [
  ["parse config", "Files containing both, on any lines"],
  ["a OR b  NOT c", "Either term; files without c"],
  ['"a b"  /a\\d+/', "Exact phrase; regular expression"],
  ["lang:rust  -path:test", "Qualifiers: path, lang, repo, branch, tag"],
  [keys("toggleCaseSensitive", "toggleWholeWord"), "Match case, whole word"],
  [`${keys("toggleRegex")}  .*`, "Whole query as one regular expression"],
  ["path:src/*.rs", "Only matching paths; -path: drops them"],
  [keys("focusPathFilter"), "A path filter box: src  *.rs  !tests"],
  ["Narrow by tag", "Pick which repositories to search"],
  [keys("newTab", "nextTab"), "New search tab, next tab"],
  ["Click a line", "Preview the file there"],
  [keys("nextMatch", "previousMatch"), "Next and previous match"],
  [platform.os === "macos" ? "⌘Click" : "Ctrl+Click", "Open in your editor directly"],
];

/** How to search, while a tab has no query. */
export function Tips() {
  const { scope } = useState();
  // Scrolls when narrow results make the tips taller than the window.
  return (
    <Scrolling>
      <View class="min-h-full items-center justify-center gap-4 p-6">
        <Icon name="dowse" size={28} class="tint-muted-foreground" />
        <Text class="text-center text-lg font-semibold">{`Search ${scope().repositories}`}</Text>
        <View class="w-full max-w-[560px] gap-1.5">
          <Each of={TIPS} key={([, what]) => what}>
            {(tip) => (
              // Each shortcut keeps its line; its description wraps below it
              // when the sidebar and the preview leave little room.
              <View class="flex-row flex-wrap gap-x-3">
                <Text style={mono} class="line-clamp-1 w-[190px] flex-none">
                  {tip()[0]}
                </Text>
                <Text class="min-w-0 grow basis-[220px] text-sm text-muted-foreground">
                  {tip()[1]}
                </Text>
              </View>
            )}
          </Each>
        </View>
      </View>
    </Scrolling>
  );
}
