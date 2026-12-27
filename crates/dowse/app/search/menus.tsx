// The window's main menu, at the left of the title bar, and the short one
// at its right.
import { type Cmd, type Icon, type Recent, Search, Shell } from "dowse-native";
import { Text } from "nsh";
import { about } from "../about";
import { shortcut } from "../shortcuts";
import { IconButton, Trigger } from "../ui/button";
import { Dropdown, Entry, EntryWith, Heading, Nested, Separator } from "../ui/menu";
import { useState } from "./state";

/** A row that runs `run`, showing its shortcut. */
function Command(props: {
  label: string;
  run: Cmd;
  /** The command whose shortcut to show, when that is another. */
  keys?: Cmd;
  icon?: Icon;
  checked?: boolean;
  disabled?: boolean;
}) {
  const { run } = useState();
  return (
    <Entry
      label={props.label}
      icon={props.icon}
      shortcut={shortcut(props.keys ?? props.run)}
      checked={props.checked}
      disabled={props.disabled}
      onSelect={() => run(props.run)}
    />
  );
}

function Link(props: { label: string; url: string }) {
  return (
    <Entry
      icon="squareArrowOutUpRight"
      label={props.label}
      onSelect={() => Shell.browse(props.url)}
    />
  );
}

export function MainMenu() {
  return (
    <Dropdown width={200} trigger={<Trigger icon="menu" label="Menu" />}>
      <Nested label="File">
        <Command label="New Window" run="newWindow" />
        <Command label="New Tab" run="newTab" />
        <Command label="Close Tab" run="closeTab" />
        <Separator />
        <Command label="Quit" run="quit" />
      </Nested>
      <Nested label="Workspace">
        <WorkspaceMenu />
      </Nested>
      <Nested label="Repositories">
        <RepositoriesMenu />
      </Nested>
      <Nested label="View">
        <ViewMenu />
      </Nested>
      <Nested label="Help">
        <HelpMenu />
      </Nested>
    </Dropdown>
  );
}

/**
 * What is seldom needed from the title bar: the command palette, which its
 * shortcut opens anyway, and the theme.
 */
export function MoreMenu() {
  const { chrome } = useState();
  return (
    <Dropdown width={240} trigger={<Trigger icon="ellipsisVertical" label="More" />}>
      <Command icon="command" label="Command Palette" run="commandPalette" />
      <Separator />
      <Command icon="moon" label="Dark Theme" run="toggleTheme" checked={chrome().dark} />
    </Dropdown>
  );
}

/**
 * The workspace commands, then the recent workspaces, each with a button
 * that takes it off the list.
 */
function WorkspaceMenu() {
  const { chrome } = useState();
  return (
    <>
      <Heading>{chrome().workspace}</Heading>
      <Command label="New Workspace" run="newWorkspace" />
      <Command label="Open Workspace…" run="openWorkspace" />
      <Command
        label={chrome().saved ? "Save Workspace As…" : "Save Workspace…"}
        run="saveWorkspaceAs"
      />
      <If when={chrome().recent.length > 0}>
        <Separator />
        <Heading>Recent</Heading>
      </If>
      <Each of={chrome().recent} key={(recent) => recent.file}>
        {(recent) => <RecentRow recent={recent()} />}
      </Each>
    </>
  );
}

function RecentRow(props: { recent: Recent }) {
  const { window } = useState();
  return (
    <EntryWith onSelect={() => Search.openWorkspace(window, props.recent.file)}>
      <Text class="flex-none text-sm text-foreground">{props.recent.name}</Text>
      <Text class="line-clamp-1 min-w-0 flex-1 text-xs text-muted-foreground">
        {props.recent.folder}
      </Text>
      <IconButton
        icon="close"
        label="Remove from recent workspaces"
        onPress={() => Shell.forgetRecent(props.recent.file)}
      />
    </EntryWith>
  );
}

function RepositoriesMenu() {
  return (
    <>
      <Command label="Manage Repositories" run="manageRepositories" keys="showRepositories" />
      <Separator />
      <Command label="Add Repositories…" run="addRepository" />
      <Command label="Clone from GitHub…" run="cloneFromGithub" />
      <Separator />
      <Command label="Pull Repositories in Scope" run="pullScope" />
      <Command label="Update Indexes in Scope" run="updateIndex" />
      <Command label="Rebuild Indexes in Scope" run="rebuildIndexes" />
      <Separator />
      <Command label="Background Tasks" run="showTasks" />
      <Command label="Repository Settings" run="showSettings" />
    </>
  );
}

function ViewMenu() {
  const { chrome } = useState();
  return (
    <>
      <Command label="Back" run="goBack" disabled={!chrome().canGoBack} />
      <Command label="Forward" run="goForward" disabled={!chrome().canGoForward} />
      <Separator />
      <Command label="Filters Sidebar" run="toggleSidebar" checked={chrome().sidebar} />
      <Command label="Preview Pane" run="togglePreview" checked={chrome().preview} />
      <Command label="Results as Table" run="toggleResultsView" checked={chrome().table} />
      <Separator />
      <Command label="Command Palette" run="commandPalette" />
      <Command label="Dark Theme" run="toggleTheme" checked={chrome().dark} />
      <Separator />
      <Command label="Developer Tools" run="devTools" />
    </>
  );
}

function HelpMenu() {
  const { chrome } = useState();
  return (
    <>
      <Link label="dowse on GitHub" url={about.repository} />
      <Link label="Release Notes" url={`${about.repository}/releases`} />
      <Link label="Report an Issue" url={`${about.repository}/issues/new`} />
      <Separator />
      <Command label="Check for Updates…" run="checkForUpdates" />
      <Command
        label="Check for Updates Automatically"
        run="toggleAutomaticUpdates"
        checked={chrome().automaticUpdates}
      />
      <Separator />
      <Command label="About dowse" run="about" />
    </>
  );
}
