// A repository's tags, pull settings and index location, below its row.
import { Field, type Location, Repositories, type RepositoryLook } from "dowse-native";
import { Text, View } from "nsh";
import { useState } from "../search/state";
import { Button, IconButton, Trigger } from "../ui/button";
import { Note } from "../ui/marks";
import { Dropdown } from "../ui/menu";
import { IntervalEntries, LocationEntries, locationLabel } from "./choices";

export function Details(props: {
  repository: RepositoryLook;
  /** Where indexes are kept unless a repository says otherwise. */
  standard: Location;
}) {
  const { window } = useState();
  return (
    <View class="gap-3 border-t border-border bg-secondary py-3 pl-16 pr-3">
      <View class="flex-row items-center gap-3">
        <Label>Tags</Label>
        <View class="flex-1">
          <Field
            window={window}
            of="tags"
            item={props.repository.id}
            placeholder="Add tags: mirror dev owner:alice project:billing"
            icon="tag"
          />
        </View>
      </View>
      <View class="flex-row items-center gap-3">
        <Label>Pull</Label>
        <PullEvery repository={props.repository} />
        <Note class="min-w-0 flex-1">
          {props.repository.git
            ? "Fetches origin, then fast-forwards the default branch when it is checked out, has no uncommitted changes and no commits of its own. Otherwise it only fetches, and says why."
            : "Only git repositories can be pulled."}
        </Note>
      </View>
      <View class="flex-row items-start gap-3">
        <Label class="pt-1">Index</Label>
        <IndexLocation repository={props.repository} standard={props.standard} />
      </View>
    </View>
  );
}

function Label(props: { class?: string; children: string }) {
  return (
    <Text class={`w-[110px] flex-none text-sm text-muted-foreground ${props.class ?? ""}`}>
      {props.children}
    </Text>
  );
}

/** How often a repository is pulled, to change where it can be. */
function PullEvery(props: { repository: RepositoryLook }) {
  const { window } = useState();
  const label = () =>
    props.repository.pullEvery ? `Every ${props.repository.pullEvery}` : "Never";
  return (
    <If
      when={props.repository.git}
      else={
        <Button kind="outline" icon="timer" disabled>
          {label()}
        </Button>
      }
    >
      <Dropdown
        width={160}
        trigger={
          <Trigger kind="outline" icon="timer" caret>
            {label()}
          </Trigger>
        }
      >
        <IntervalEntries
          current={props.repository.pullEvery ?? null}
          onChoose={(every) => Repositories.setPullEvery(window, props.repository.id, every)}
        />
      </Dropdown>
    </If>
  );
}

/** Where a repository's index is kept, to change, and its folder. */
function IndexLocation(props: { repository: RepositoryLook; standard: Location }) {
  const { window } = useState();
  const outside = () => (props.repository.location ?? props.standard) === "outside";
  return (
    <View class="min-w-0 flex-1 flex-row items-start gap-3">
      <Dropdown
        width={240}
        trigger={
          <Trigger kind="outline" icon="hardDrive" caret>
            {props.repository.location
              ? locationLabel(props.repository.location)
              : `${locationLabel(props.standard)} (default)`}
          </Trigger>
        }
      >
        <LocationEntries
          standard={props.standard}
          current={props.repository.location ?? null}
          onChoose={(location) => Repositories.setLocation(window, props.repository.id, location)}
        />
      </Dropdown>
      <View class="min-w-0 flex-1 gap-1">
        <Note>
          {outside()
            ? "Kept outside the repository, where cleaning it cannot delete the index. The tgrep command line finds it with --index-path."
            : "Kept in the repository's .tgrep, where the tgrep command line finds it. Cleaning ignored files deletes it, and dowse builds it again."}
        </Note>
        <If when={props.repository.indexFolder}>
          {(folder) => (
            <View class="min-h-6 flex-row items-center gap-1">
              <Note class="line-clamp-1 min-w-0">{folder()}</Note>
              <If when={outside()}>
                <IconButton
                  icon="copy"
                  label="Copy tgrep's --index-path option for this index"
                  onPress={() => Repositories.copyIndexOption(folder())}
                />
              </If>
            </View>
          )}
        </If>
        <If when={props.repository.warning}>
          {(warning) => <Text class="text-xs text-warning">{warning()}</Text>}
        </If>
      </View>
    </View>
  );
}
