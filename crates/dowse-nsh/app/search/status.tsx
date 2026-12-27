// The bar along the bottom: the workspace, and what goes on in the
// background.
import { Icon, type UpdateNote } from "dowse-native";
import { View } from "nsh";
import { tip } from "../shortcuts";
import { Action, Button, Tip } from "../ui/button";
import { Note, Spinner } from "../ui/marks";
import { useState } from "./state";

export function StatusBar() {
  const { chrome, status, run } = useState();
  return (
    <View class="h-[30px] flex-none flex-row items-center gap-3 border-t border-border bg-sidebar px-3">
      <View class="flex-none flex-row items-center gap-1">
        <Icon name="layers" size={12} class="tint-muted-foreground" />
        <Note>{chrome().workspace}</Note>
      </View>
      <Note>{status().repositories}</Note>
      <View class="flex-1" />
      <If when={status().update}>{(note) => <Update note={note()} />}</If>
      <If when={status().tasks}>
        <View class="flex-row items-center gap-1">
          <Spinner size={12} />
          <Action
            color="text-muted-foreground"
            tip="Show the background tasks"
            onPress={() => run("showTasks")}
          >
            {status().tasks ?? ""}
          </Action>
        </View>
      </If>
      <If when={status().indexing}>
        <View class="flex-row items-center gap-1">
          <Spinner size={12} />
          <Note>{status().indexing ?? ""}</Note>
        </View>
      </If>
      <If when={status().problems}>
        <Action color="text-destructive" onPress={() => run("manageRepositories")}>
          {status().problems ?? ""}
        </Action>
      </If>
      <If when={status().changed}>
        <View
          tooltip={
            <Tip text="Files changed since their repository was indexed. Searches read them directly, so results stay current." />
          }
        >
          <Note>{status().changed ?? ""}</Note>
        </View>
      </If>
      <If when={status().any}>
        <Button
          icon="refreshCw"
          tip={tip(
            "updateIndex",
            "Bring the indexes in scope up to date, reading only the files that changed",
          )}
          disabled={!status().canIndex}
          onPress={() => run("updateIndex")}
        >
          Update indexes
        </Button>
      </If>
    </View>
  );
}

function Update(props: { note: UpdateNote }) {
  const { run } = useState();
  const color = () =>
    props.note.problem ? "destructive" : props.note.icon ? "info" : "muted-foreground";
  return (
    <View class="flex-none flex-row items-center gap-1">
      <If when={props.note.icon} else={<Spinner size={12} />}>
        {(icon) => (
          <Icon
            name={icon()}
            size={12}
            class={color() === "destructive" ? "tint-destructive" : "tint-info"}
          />
        )}
      </If>
      <Action
        color={
          color() === "destructive"
            ? "text-destructive"
            : color() === "info"
              ? "text-info"
              : "text-muted-foreground"
        }
        tip={props.note.tip}
        onPress={() => run("showUpdates")}
      >
        {props.note.text}
      </Action>
    </View>
  );
}
