// What applies to every repository rather than one: where indexes are kept,
// and Explorer's menu.
import {
  type ExplorerLook,
  Icon,
  type Location,
  Repositories,
  type SettingsLook,
} from "dowse-native";
import { type JSX, Text, View } from "nsh";
import { useState } from "../search/state";
import { Button, Trigger } from "../ui/button";
import { Live } from "../ui/live";
import { Note } from "../ui/marks";
import { Dropdown, Entry } from "../ui/menu";
import { Scrolling } from "../ui/scrolling";
import { locationLabel } from "./choices";

export function SettingsSection() {
  const { window } = useState();
  return (
    <Live of={() => Repositories.settings(window)}>
      {(look) => (
        <Scrolling>
          <View class="gap-4 pb-6 pt-4">
            <Indexes look={look()} />
            <If when={look().explorer}>{(stands) => <Explorer stands={stands()} />}</If>
          </View>
        </Scrolling>
      )}
    </Live>
  );
}

/** A bordered block of the page: what it is about, and what to do about it. */
function Panel(props: { icon: Icon; title: string; about: JSX.Element; children: JSX.Element }) {
  return (
    <View class="mx-6 flex-none flex-row items-center gap-4 rounded-lg border border-border p-3">
      <Icon name={props.icon} size={16} class="tint-muted-foreground" />
      <View class="min-w-0 flex-1 gap-1">
        <Text class="text-sm font-semibold">{props.title}</Text>
        {props.about}
      </View>
      {props.children}
    </View>
  );
}

const LOCATIONS: Location[] = ["inside", "outside"];

/**
 * Where indexes are kept unless a repository says otherwise, and the folder
 * those kept outside go under.
 */
function Indexes(props: { look: SettingsLook }) {
  const { window, run } = useState();
  return (
    <Panel
      icon="hardDrive"
      title="Indexes"
      about={
        <>
          <Note>
            {
              "Where repositories keep their indexes unless they say otherwise: in the repository's .tgrep, shared with the tgrep command line, or outside it, where cleaning ignored files cannot delete them. Indexes that change place are moved."
            }
          </Note>
          <Note class="line-clamp-1">
            {`Outside the repository means under ${props.look.folder}`}
          </Note>
        </>
      }
    >
      <Dropdown
        width={220}
        trigger={
          <Trigger kind="outline" caret>
            {locationLabel(props.look.location)}
          </Trigger>
        }
      >
        <Each of={LOCATIONS} key={(location) => location}>
          {(location) => (
            <Entry
              label={locationLabel(location())}
              checked={props.look.location === location()}
              onSelect={() => Repositories.setDefaultLocation(window, location())}
            />
          )}
        </Each>
      </Dropdown>
      <Button
        icon="folderOpen"
        tip="Choose the folder indexes kept outside repositories go under"
        onPress={() => run("browseIndexFolder")}
      >
        Change Folder…
      </Button>
    </Panel>
  );
}

const EXPLORER: Record<ExplorerLook, { change: string; about: string }> = {
  missing: {
    change: "Add to Explorer",
    about:
      'Right-click a folder in Explorer and choose "Add to dowse" to add it to the last focused window, as dowse --add does. Workspace files open with a double click.',
  },
  installed: {
    change: "Remove from Explorer",
    about:
      'Explorer offers "Add to dowse" on folders, and opens workspace files with a double click.',
  },
  elsewhere: {
    change: "Point Explorer here",
    about: 'Explorer\'s "Add to dowse" starts another copy of dowse.',
  },
};

/**
 * Offer "Add to dowse" in Explorer's folder menu, and opening workspace files
 * with a double click.
 */
function Explorer(props: { stands: ExplorerLook }) {
  const { run } = useState();
  return (
    <Panel
      icon="mousePointerClick"
      title="Explorer"
      about={<Note>{EXPLORER[props.stands].about}</Note>}
    >
      <Button kind="outline" onPress={() => run("changeExplorerMenu")}>
        {EXPLORER[props.stands].change}
      </Button>
    </Panel>
  );
}
