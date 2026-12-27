// The background tasks: the clones and pulls running, waiting and done.
import {
  Icon,
  type Kind,
  type Limit,
  Repositories,
  type TaskLook,
  Tasks,
  type TasksLook,
  type Tone,
} from "dowse-native";
import { Text, View } from "nsh";
import { useState } from "../search/state";
import { Button, IconButton, Tip } from "../ui/button";
import { Live } from "../ui/live";
import { EmptyState, Meter, Note } from "../ui/marks";
import { Scrolling } from "../ui/scrolling";

export function TasksSection() {
  return (
    <Live of={() => Tasks.look()}>
      {(look) => (
        <View class="min-h-0 flex-1">
          <Toolbar look={look()} />
          <If
            when={look().rows.length > 0}
            else={
              <EmptyState
                icon="listChecks"
                title="No tasks"
                detail="Clones and pulls run here in the background, so you can keep searching."
              />
            }
          >
            <Scrolling>
              <View class="mx-6 mb-6 overflow-hidden rounded-lg border border-border">
                <Each of={look().rows} key={(task) => task.id}>
                  {(task, index) => <Task task={task()} first={index() === 0} />}
                </Each>
              </View>
            </Scrolling>
          </If>
        </View>
      )}
    </Live>
  );
}

function Toolbar(props: { look: TasksLook }) {
  const { run } = useState();
  return (
    <View class="flex-none flex-row items-center gap-4 px-6 pb-3 pt-4">
      <Text class="line-clamp-1 min-w-0 text-sm">{props.look.counts}</Text>
      <View class="flex-1" />
      <Stepper label="Clones at once" kind="clone" limit={props.look.clones} />
      <Stepper label="Pulls at once" kind="pull" limit={props.look.pulls} />
      <Button icon="circleStop" disabled={!props.look.active} onPress={() => run("cancelTasks")}>
        Cancel All
      </Button>
      <Button
        icon="listX"
        disabled={!props.look.finished}
        onPress={() => run("clearFinishedTasks")}
      >
        Clear Finished
      </Button>
    </View>
  );
}

/** How many of `kind` run at once, to change. */
function Stepper(props: { label: string; kind: Kind; limit: Limit }) {
  const { window } = useState();
  return (
    <View class="flex-none flex-row items-center gap-1">
      <Note>{props.label}</Note>
      <IconButton
        icon="minus"
        label={`${props.label}: fewer`}
        disabled={!props.limit.fewer}
        onPress={() => Tasks.changeLimit(window, props.kind, false)}
      />
      <Text class="w-5 text-center text-sm">{props.limit.count}</Text>
      <IconButton
        icon="plus"
        label={`${props.label}: more`}
        disabled={!props.limit.more}
        onPress={() => Tasks.changeLimit(window, props.kind, true)}
      />
    </View>
  );
}

const TONES: Record<Tone, string> = {
  muted: "text-muted-foreground",
  plain: "text-foreground",
  success: "text-success",
  danger: "text-destructive",
};

function Task(props: { task: TaskLook; first: boolean }) {
  const clone = () => props.task.kind === "clone";
  return (
    <View
      class="flex-row items-center gap-3 border-border px-3 py-2"
      classList={{ "border-t": !props.first }}
    >
      <Icon name={clone() ? "download" : "cloudDownload"} size={16} class="tint-muted-foreground" />
      <View class="min-w-0 flex-1 gap-1">
        <View class="flex-row items-center gap-2">
          <Note class="flex-none">{clone() ? "Clone" : "Pull"}</Note>
          <Text class="line-clamp-1 min-w-0 font-semibold">{props.task.title}</Text>
        </View>
        <If when={props.task.running}>
          <View class="flex-row items-center gap-2">
            <View class="w-60 flex-none">
              <Meter label="Progress" value={props.task.fraction} />
            </View>
            <Note class="line-clamp-1 min-w-0">{props.task.detail}</Note>
          </View>
        </If>
      </View>
      <View tooltip={<Tip text={props.task.said} />} class="max-w-[420px]">
        <Text class={`line-clamp-1 text-xs ${TONES[props.task.tone]}`}>{props.task.said}</Text>
      </View>
      <Note class="w-20 flex-none text-right">{props.task.when}</Note>
      <View class="w-14 flex-none flex-row items-center justify-end gap-0.5">
        <If when={props.task.canCancel}>
          <IconButton icon="close" label="Cancel" onPress={() => Tasks.cancel(props.task.id)} />
        </If>
        <If when={props.task.canRetry}>
          <IconButton
            icon="rotateCw"
            label="Try again"
            onPress={() => Tasks.retry(props.task.id)}
          />
        </If>
        <If when={props.task.folder}>
          {(folder) => (
            <IconButton
              icon="folderOpen"
              label="Show in file manager"
              onPress={() => Repositories.reveal(folder())}
            />
          )}
        </If>
      </View>
    </View>
  );
}
