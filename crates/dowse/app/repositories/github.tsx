// An owner's repositories on GitHub, to clone.
import { Field, Github, type GithubLook, Icon, RemoteRepositories } from "dowse-native";
import { Text, View } from "nsh";
import { useState } from "../search/state";
import { Button, Tip, Trigger } from "../ui/button";
import { Live } from "../ui/live";
import { EmptyState, Note, Spinner, ticked, TickBox } from "../ui/marks";
import { Dropdown, Entry } from "../ui/menu";
import { IntervalEntries } from "./choices";

export function GithubSection() {
  const { window } = useState();
  return (
    <Live of={() => Github.look(window)}>
      {(look) => (
        <View class="min-h-0 flex-1">
          <Source look={look()} />
          <Filters look={look()} />
          <If when={look().any} else={<Nothing look={look()} />}>
            <RemoteRepositories window={window} class="min-h-0 flex-1" />
          </If>
          <CloneBar look={look()} />
        </View>
      )}
    </Live>
  );
}

/** Why there are no repositories to show, once that is known. */
function Nothing(props: { look: GithubLook }) {
  return (
    <If when={props.look.nothing} else={<View class="flex-1" />}>
      {(nothing) => (
        <EmptyState icon={nothing().icon} title={nothing().title} detail={nothing().detail} />
      )}
    </If>
  );
}

/** Whose repositories to list, and how the listing goes. */
function Source(props: { look: GithubLook }) {
  const { window, run } = useState();
  return (
    <View class="flex-none flex-row items-center gap-3 px-6 pt-4">
      <View class="w-[340px] flex-none">
        <Field window={window} of="owner" placeholder="Owner, or empty for your own" icon="users" />
      </View>
      <If
        when={props.look.loading}
        else={
          <Button
            kind="outline"
            icon="refreshCw"
            tip="List the owner's repositories with the GitHub CLI (gh)"
            onPress={() => run("listRemotes")}
          >
            {props.look.listed ? "Refresh" : "List"}
          </Button>
        }
      >
        <Button
          kind="outline"
          icon="circleStop"
          tip="Stop listing, keeping the repositories listed so far"
          onPress={() => run("stopListing")}
        >
          Stop
        </Button>
      </If>
      <View class="min-w-0 flex-1 flex-row items-center gap-1.5">
        <If when={props.look.loading}>
          <Spinner size={12} />
        </If>
        <If when={props.look.said}>
          <View tooltip={<Tip text={props.look.said} />} class="min-w-0">
            <Text
              class={`line-clamp-1 text-xs ${props.look.failed ? "text-destructive" : "text-muted-foreground"}`}
            >
              {props.look.said}
            </Text>
          </View>
        </If>
      </View>
      <If when={props.look.me}>
        {(me) => (
          <View class="flex-none flex-row items-center gap-1">
            <Icon name="circleUser" size={12} class="tint-muted-foreground" />
            <Note>{`Signed in to gh as ${me()}`}</Note>
          </View>
        )}
      </If>
    </View>
  );
}

function Filters(props: { look: GithubLook }) {
  const { window, run } = useState();
  return (
    <View class="flex-none flex-row items-center gap-3 px-6 pb-2 pt-3">
      <View class="w-[420px]">
        <Field
          window={window}
          of="remotes"
          placeholder="Filter by name, description or language"
          icon="search"
          clearable
        />
      </View>
      <TickBox
        label="Forks"
        words="Forks"
        state={ticked(props.look.forks)}
        onChange={() => run("toggleForks")}
      />
      <TickBox
        label="Archived"
        words="Archived"
        state={ticked(props.look.archived)}
        onChange={() => run("toggleArchived")}
      />
      <View class="flex-1" />
      <Note>{props.look.shown}</Note>
    </View>
  );
}

const MODES = Github.modes();

/** Where and how the chosen repositories are cloned. */
function CloneBar(props: { look: GithubLook }) {
  const { window, run } = useState();
  return (
    <View class="mx-6 my-4 flex-none gap-2 rounded-lg border border-border bg-secondary p-3">
      <View class="flex-row items-center gap-2">
        <Label>Clone into</Label>
        <View class="flex-1">
          <Field
            window={window}
            of="destination"
            placeholder="Folder to clone into, as <folder>/<owner>/<name>"
            icon="folder"
          />
        </View>
        <Button kind="outline" onPress={() => run("browseDestination")}>
          Browse…
        </Button>
      </View>
      <View class="flex-row items-center gap-2">
        <Label>Options</Label>
        <Dropdown
          width={420}
          trigger={
            <Trigger kind="outline" icon="gitCommitHorizontal" caret tip={props.look.mode.detail}>
              {props.look.mode.label}
            </Trigger>
          }
        >
          <Each of={MODES} key={(mode) => mode.label}>
            {(mode) => (
              <Entry
                label={`${mode().label}: ${mode().detail}`}
                checked={props.look.mode.label === mode().label}
                onSelect={() => Github.setMode(window, mode().label)}
              />
            )}
          </Each>
        </Dropdown>
        <Dropdown
          width={160}
          trigger={
            <Trigger kind="outline" icon="timer" caret>
              {props.look.pullEvery ? `Pull every ${props.look.pullEvery}` : "No auto pull"}
            </Trigger>
          }
        >
          <IntervalEntries
            current={props.look.pullEvery ?? null}
            onChoose={(every) => Github.setPullEvery(window, every)}
          />
        </Dropdown>
        <View class="w-[260px]">
          <Field
            window={window}
            of="cloneTags"
            placeholder="Tags for the clones, e.g. mirror"
            icon="tag"
          />
        </View>
        <View class="flex-1" />
        <Button
          kind="primary"
          icon="download"
          disabled={!props.look.canClone}
          onPress={() => run("cloneSelected")}
        >
          {props.look.clone}
        </Button>
      </View>
      <Note>{props.look.destination}</Note>
    </View>
  );
}

function Label(props: { children: string }) {
  return <Text class="w-[70px] flex-none text-sm text-muted-foreground">{props.children}</Text>;
}
