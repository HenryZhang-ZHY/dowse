// The workspace's repositories, to filter, select and act on.
import {
  Field,
  Icon,
  type RepositoriesLook,
  Repositories,
  type RepositoryLook,
  Search,
} from "dowse-native";
import { computed, List, signal, Text, View, type ViewRef } from "nsh";
import { useState } from "../search/state";
import { Button, IconButton, Tip, Trigger } from "../ui/button";
import { Live } from "../ui/live";
import { Chip, EmptyState, Note, Spinner, ticked, TickBox } from "../ui/marks";
import { Dropdown, Entry, Separator } from "../ui/menu";
import { Bar } from "../ui/scrolling";
import { IntervalEntries, LocationEntries } from "./choices";
import { Details } from "./details";

type Look = () => RepositoriesLook;

export function WorkspaceSection() {
  const { window } = useState();
  return (
    <Live of={() => Repositories.list(window)}>
      {(look) => (
        <View class="min-h-0 flex-1">
          <Toolbar look={look()} />
          <If when={look().any} else={<NothingYet />}>
            <TableHeader look={look()} />
            <If when={look().rows.length > 0} else={<NoMatch />}>
              <Rows look={look} />
            </If>
          </If>
        </View>
      )}
    </Live>
  );
}

function Toolbar(props: { look: RepositoriesLook }) {
  const { window, run } = useState();
  const nothing = () => props.look.rows.length === 0;
  return (
    <View class="flex-none flex-row items-center gap-3 px-6 pb-3 pt-4">
      <View class="w-[420px]">
        <Field
          window={window}
          of="repositories"
          placeholder="Filter by name, path, branch or tag"
          icon="search"
          clearable
        />
      </View>
      <Note class="flex-none">{props.look.count}</Note>
      <View class="flex-1" />
      <Button
        icon="cloudDownload"
        tip="Pull every repository shown: fetch, and fast-forward when that is safe"
        disabled={nothing()}
        onPress={() => run("pullShown")}
      >
        Pull all
      </Button>
      <Button
        icon="refreshCw"
        tip="Update the index of every repository shown, reading only the files that changed"
        disabled={nothing()}
        onPress={() => run("indexShown")}
      >
        Update indexes
      </Button>
    </View>
  );
}

function NothingYet() {
  const { window, run } = useState();
  return (
    <EmptyState
      icon="folderGit2"
      title="No repositories in this workspace yet"
      detail="Add folders from disk, or clone repositories from GitHub."
    >
      <View class="flex-row gap-2 pt-2">
        <Button kind="outline" size="medium" icon="folderOpen" onPress={() => run("addRepository")}>
          Add Folders…
        </Button>
        <Button
          kind="primary"
          size="medium"
          icon="github"
          onPress={() => Search.showSection(window, "gitHub")}
        >
          Clone from GitHub…
        </Button>
      </View>
    </EmptyState>
  );
}

function NoMatch() {
  return (
    <View class="mx-6 rounded-b-lg border border-t-0 border-border">
      <EmptyState icon="search" title="No repositories match the filter" />
    </View>
  );
}

// ----- the header ----------------------------------------------------------------

/** The status column's width, and that of three buttons and the one that opens a row. */
const STATUS = "w-[320px]";
const ACTIONS = "w-[102px]";

/**
 * The top of the table: a box that selects every repository shown, and the
 * column names, or with some selected, what can be done to them. One height
 * for both, so choosing one moves nothing.
 */
function TableHeader(props: { look: RepositoriesLook }) {
  const { run } = useState();
  const selecting = computed(() => props.look.selected > 0);
  return (
    <View
      class={`mx-6 h-10 flex-none flex-row items-center gap-3 overflow-hidden rounded-t-lg border border-border px-3 ${
        selecting() ? "bg-accent" : "bg-secondary"
      }`}
    >
      <TickBox
        label={props.look.tick === "on" ? "Clear the selection" : "Select every repository shown"}
        state={props.look.tick}
        disabled={props.look.rows.length === 0}
        onChange={() => run("toggleAllShown")}
      />
      {selecting() ? <BulkActions look={props.look} /> : <ColumnNames />}
    </View>
  );
}

function ColumnNames() {
  return (
    <View class="flex-1 flex-row items-center gap-3">
      <Note class="flex-1 pl-7">Repository</Note>
      <Note class={`text-right ${STATUS}`}>Index</Note>
      <View class={ACTIONS} />
    </View>
  );
}

function BulkActions(props: { look: RepositoriesLook }) {
  const { window, run } = useState();
  return (
    <View class="min-w-0 flex-1 flex-row items-center gap-1">
      <Text class="flex-none pr-2 text-sm font-semibold">{`${props.look.selected} selected`}</Text>
      <View class="h-[18px] w-px bg-border" />
      <Button icon="cloudDownload" onPress={() => run("pullSelected")}>
        Pull
      </Button>
      <Button icon="refreshCw" onPress={() => run("indexSelected")}>
        Update Index
      </Button>
      <Button
        icon="hammer"
        tip="Build the indexes again from every file"
        onPress={() => run("rebuildSelected")}
      >
        Rebuild
      </Button>
      <Dropdown
        width={160}
        trigger={
          <Trigger icon="timer" caret>
            Auto Pull
          </Trigger>
        }
      >
        <IntervalEntries onChoose={(every) => Repositories.setPullEvery(window, null, every)} />
      </Dropdown>
      <Dropdown
        width={240}
        trigger={
          <Trigger icon="hardDrive" caret>
            Index Location
          </Trigger>
        }
      >
        <LocationEntries
          standard={props.look.location}
          onChoose={(location) => Repositories.setLocation(window, null, location)}
        />
      </Dropdown>
      <View class="ml-2 min-w-20 shrink basis-60">
        <Field
          window={window}
          of="bulkTags"
          placeholder="Tags to add, or -tag to remove"
          icon="tag"
        />
      </View>
      <Button onPress={() => run("applyBulkTags")}>Apply Tags</Button>
      <View class="flex-1" />
      <Button
        icon="trash"
        tip="Take them out of this workspace. Their files, indexes and tags are kept."
        onPress={() => run("removeSelected")}
      >
        Remove
      </Button>
      <IconButton icon="close" label="Clear the selection" onPress={() => run("clearSelection")} />
    </View>
  );
}

// ----- the rows --------------------------------------------------------------------

/** The rows, then a note on what the page does. */
function Rows(props: { look: Look }) {
  const area = signal<ViewRef>();
  return (
    <View class="relative min-h-0 flex-1">
      <List
        ref={area}
        each={props.look().rows}
        keyExtractor={(repository) => repository.id}
        estimatedItemSize={60}
        scrollbar={false}
        footer={Explanation}
        class="flex-1"
      >
        {(repository, index) => {
          // The list gives a row's place to another repository as it scrolls.
          const id = computed(() => repository().id);
          const row = (_: string) => (
            <Row
              look={props.look}
              repository={repository()}
              last={index() === props.look().rows.length - 1}
            />
          );
          return <View>{row(id())}</View>;
        }}
      </List>
      <Bar of={area()} />
    </View>
  );
}

function Explanation() {
  return (
    <Note class="px-6 pb-6 pt-4">
      {
        "Click a repository for its tags, pull settings and where its index is kept. Tags such as mirror, dev or owner:alice choose what a search covers; every repository is also tagged with its branch, and sync:<interval> when dowse pulls it. Removing takes a repository out of this workspace only; its files, index and tags are kept. Where indexes are kept, and Explorer's menu, are under Settings."
      }
    </Note>
  );
}

function Row(props: { look: Look; repository: RepositoryLook; last: boolean }) {
  const { window } = useState();
  return (
    // The table's sides, and its bottom under the last row.
    <View class="px-6">
      <View
        class="overflow-hidden border border-t-0 border-border"
        classList={{ "rounded-b-lg": props.last }}
      >
        <View
          onPress={() => Repositories.toggleExpanded(window, props.repository.id)}
          class="cursor-pointer flex-row items-center gap-3 px-3 py-2 hover:bg-accent"
          classList={{ "bg-accent": props.repository.selected }}
        >
          <TickBox
            label={`Select ${props.repository.name}`}
            state={ticked(props.repository.selected)}
            onChange={() => Repositories.toggleSelected(window, props.repository.id)}
          />
          <Icon
            name={props.repository.git ? "folderGit2" : "folder"}
            size={16}
            class={props.repository.problem ? "tint-destructive" : "tint-muted-foreground"}
          />
          <View class="min-w-0 flex-1 gap-1">
            <View class="min-w-0 flex-row items-center gap-2">
              <Text class="flex-none text-sm font-semibold">{props.repository.name}</Text>
              <Chips repository={props.repository} />
            </View>
            <Note class="line-clamp-1">{props.repository.id}</Note>
          </View>
          <Status repository={props.repository} />
          <Actions repository={props.repository} />
        </View>
        <If when={props.repository.expanded}>
          <Details repository={props.repository} standard={props.look().location} />
        </If>
      </View>
    </View>
  );
}

function Chips(props: { repository: RepositoryLook }) {
  return (
    <View class="min-w-0 flex-1 flex-row flex-wrap items-center gap-1">
      <If when={props.repository.branch}>{(branch) => <Chip icon="gitBranch">{branch()}</Chip>}</If>
      <If when={props.repository.pullEvery}>
        {(every) => (
          <Chip icon="timer" strong>
            {`pull every ${every()}`}
          </Chip>
        )}
      </If>
      <Each of={props.repository.tags} key={(tag) => tag}>
        {(tag) => <Chip icon="tag">{tag()}</Chip>}
      </Each>
    </View>
  );
}

/** Where the index stands, and what the last pull said. */
function Status(props: { repository: RepositoryLook }) {
  return (
    <View class={`flex-none items-end gap-0.5 ${STATUS}`}>
      <View class="max-w-[320px] flex-row items-center gap-1">
        <If when={props.repository.busy}>
          <Spinner size={12} />
        </If>
        <Text
          class={`line-clamp-1 min-w-0 text-xs ${
            props.repository.problem ? "text-destructive" : "text-muted-foreground"
          }`}
        >
          {props.repository.index}
        </Text>
      </View>
      <If when={props.repository.pulling}>
        <View class="flex-row items-center gap-1">
          <Spinner size={12} />
          <Note>Pulling…</Note>
        </View>
      </If>
      <If when={props.repository.pulling ? null : props.repository.pull}>
        {(pull) => (
          <View tooltip={<Tip text={pull().text} />} class="max-w-[320px]">
            <Text class={`line-clamp-1 text-xs ${pull().ok ? "text-success" : "text-destructive"}`}>
              {pull().text}
            </Text>
          </View>
        )}
      </If>
    </View>
  );
}

function Actions(props: { repository: RepositoryLook }) {
  const { window } = useState();
  const id = () => props.repository.id;
  return (
    <View class="flex-none flex-row items-center gap-0.5">
      <IconButton
        icon="cloudDownload"
        label="Pull: fetch, and fast-forward the default branch when it is safe"
        disabled={!props.repository.git || props.repository.pulling}
        onPress={() => Repositories.pull(window, id())}
      />
      <IconButton
        icon="refreshCw"
        label="Update the index, reading only the files that changed"
        disabled={props.repository.busy || props.repository.missing}
        onPress={() => Repositories.updateIndex(window, id())}
      />
      <Dropdown width={220} trigger={<Trigger icon="ellipsis" label="More" />}>
        <Entry
          icon="hammer"
          label="Rebuild Index"
          onSelect={() => Repositories.rebuildIndex(window, id())}
        />
        <Entry
          icon="folderOpen"
          label="Show in File Manager"
          onSelect={() => Repositories.reveal(id())}
        />
        <Entry icon="copy" label="Copy Path" onSelect={() => Repositories.copyPath(window, id())} />
        <Separator />
        <Entry
          icon="trash"
          label="Remove from Workspace"
          onSelect={() => Repositories.remove(window, id())}
        />
      </Dropdown>
      <IconButton
        icon="chevronDown"
        label="Tags and pull settings"
        expanded={props.repository.expanded}
        onPress={() => Repositories.toggleExpanded(window, id())}
      />
    </View>
  );
}
