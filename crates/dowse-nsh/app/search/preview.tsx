// The previewed file beside the results: its place, its matches to step
// through, and its text.
import { Icon, PreviewText } from "dowse-native";
import { computed, type JSX, Text, View } from "nsh";
import { ResizablePanel, ResizablePanelGroup } from "nsh/base";
import { tip } from "../shortcuts";
import { Button, IconButton } from "../ui/button";
import { EmptyState, Note, Spinner } from "../ui/marks";
import { useState } from "./state";

/** Its child, and beside it the preview while that is open, with a divider to share the room. */
export function Preview(props: { children: JSX.Element }) {
  const { chrome } = useState();
  return (
    <ResizablePanelGroup
      class="min-w-0 flex-1"
      handleClass="bg-border"
      handleAccessibilityLabel="Resize the preview"
    >
      <ResizablePanel minSize={320}>{props.children}</ResizablePanel>
      <ResizablePanel size={720} minSize={360} visible={chrome().preview}>
        <If when={chrome().preview}>
          <Pane />
        </If>
      </ResizablePanel>
    </ResizablePanelGroup>
  );
}

function Pane() {
  const { window, preview } = useState();
  const state = computed(() => preview().state);
  return (
    <View class="min-w-0 flex-1">
      <If
        when={preview().shown}
        else={
          <EmptyState
            icon="panelRight"
            title="Nothing to preview"
            detail="Click a line in the results to show its file here."
          />
        }
      >
        <Heading />
        {state() === "ready" ? (
          <PreviewText window={window} class="min-h-0 flex-1" />
        ) : state() === "failed" ? (
          <EmptyState
            icon="triangleAlert"
            title="Can't preview this file"
            detail={preview().error}
          />
        ) : (
          <View class="flex-1 items-center justify-center">
            <Spinner size={20} />
          </View>
        )}
      </If>
    </View>
  );
}

function Heading() {
  const { preview, run } = useState();
  return (
    <View class="h-[38px] flex-none flex-row items-center gap-2 border-b border-border bg-secondary px-3">
      <Repository />
      <Path />
      <If when={preview().position}>
        <View class="flex-none flex-row items-center">
          <Note class="pr-1 tabular-nums">{preview().position ?? ""}</Note>
          <IconButton
            icon="chevronUp"
            label={tip("previousMatch", "Previous match")}
            onPress={() => run("previousMatch")}
          />
          <IconButton
            icon="chevronDown"
            label={tip("nextMatch", "Next match")}
            onPress={() => run("nextMatch")}
          />
        </View>
      </If>
      <Button
        kind="primary"
        icon="squareArrowOutUpRight"
        tip={`Open at cursor line ${preview().line}`}
        disabled={preview().state !== "ready"}
        onPress={() => run("openPreviewed")}
      >
        Open in Editor
      </Button>
      <View class="flex-none flex-row items-center">
        <IconButton icon="copy" label="Copy path" onPress={() => run("copyPreviewedPath")} />
        <IconButton
          icon="folderOpen"
          label="Reveal in file manager"
          onPress={() => run("revealPreviewed")}
        />
        <IconButton
          icon="close"
          label={tip("closePreview", "Close preview")}
          onPress={() => run("closePreview")}
        />
      </View>
    </View>
  );
}

function Repository() {
  const { preview } = useState();
  return (
    <View class="flex-none flex-row items-center gap-1 rounded-md border border-border bg-background px-1.5 py-0.5">
      <Icon name="folderGit2" size={12} class="tint-muted-foreground" />
      <Text class="text-xs">{preview().repository}</Text>
      <If when={preview().branch}>
        <View class="flex-row items-center gap-1">
          <Icon name="gitBranch" size={12} class="tint-muted-foreground" />
          <Note>{preview().branch ?? ""}</Note>
        </View>
      </If>
    </View>
  );
}

/** The file's folder, which gives way first, and its name. */
function Path() {
  const { preview } = useState();
  const start = () => preview().path.lastIndexOf("/") + 1;
  return (
    <View class="min-w-0 flex-auto flex-row items-center overflow-hidden">
      <Text class="line-clamp-1 min-w-0 shrink text-sm text-muted-foreground">
        {preview().path.slice(0, start())}
      </Text>
      <Text class="line-clamp-1 flex-none text-sm font-semibold">
        {preview().path.slice(start())}
      </Text>
    </View>
  );
}
