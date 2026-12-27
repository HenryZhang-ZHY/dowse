// The newer release and its notes, installing it and restarting, or that
// dowse is up to date.
import { type Icon, Shell, Updates as Hub, type UpdatesLook } from "dowse-native";
import { computed, type JSX, Scroll, Text, View } from "nsh";
import { TextView } from "nsh/base";
import { useState } from "../search/state";
import { Button } from "../ui/button";
import { Live } from "../ui/live";
import { Meter, Note, Spinner } from "../ui/marks";

export function Updates() {
  return <Live of={() => Hub.look()}>{(look) => <Standing look={look} />}</Live>;
}

type Look = () => UpdatesLook;

const PAGES: Record<UpdatesLook["standing"], (props: { look: Look }) => JSX.Element> = {
  checking: Checking,
  checkFailed: CheckFailed,
  upToDate: UpToDate,
  available: Available,
  installing: Installing,
  installed: Installed,
};

function Standing(props: { look: Look }) {
  const page = computed(() => props.look().standing);
  const shown = (standing: UpdatesLook["standing"]) => {
    const Page = PAGES[standing];
    return <Page look={props.look} />;
  };
  return <View class="gap-4 p-5">{shown(page())}</View>;
}

function Title(props: { children: string }) {
  return <Text class="text-lg font-semibold">{props.children}</Text>;
}

function Detail(props: { class?: string; children: string }) {
  return <Text class={`text-sm text-muted-foreground ${props.class ?? ""}`}>{props.children}</Text>;
}

function Buttons(props: { children: JSX.Element }) {
  return <View class="flex-row flex-wrap justify-end gap-2">{props.children}</View>;
}

function Quiet(props: { icon?: Icon; onPress: () => void; children: string }) {
  return (
    <Button size="medium" icon={props.icon} onPress={() => props.onPress()}>
      {props.children}
    </Button>
  );
}

function Close(props: { children: string }) {
  const { run } = useState();
  return <Quiet onPress={() => run("closeDialog")}>{props.children}</Quiet>;
}

function CheckAgain() {
  const { run } = useState();
  return (
    <Quiet icon="refreshCw" onPress={() => run("checkForUpdates")}>
      Check Again
    </Quiet>
  );
}

function Checking(props: { look: Look }) {
  return (
    <>
      <View class="gap-3">
        <View class="flex-row items-center gap-2">
          <Spinner size={16} />
          <Title>Looking for updates…</Title>
        </View>
        <Note>{props.look().automatic}</Note>
      </View>
      <Buttons>
        <Close>Close</Close>
      </Buttons>
    </>
  );
}

function CheckFailed(props: { look: Look }) {
  return (
    <>
      <View class="gap-3">
        <Title>Could not look for updates</Title>
        <Detail>{props.look().error ?? ""}</Detail>
        <Note>{props.look().automatic}</Note>
      </View>
      <Buttons>
        <CheckAgain />
        <Close>Close</Close>
      </Buttons>
    </>
  );
}

function UpToDate(props: { look: Look }) {
  return (
    <>
      <View class="gap-3">
        <Title>{`dowse ${props.look().current} is up to date`}</Title>
        <If when={props.look().checked}>
          <Detail>{`Checked ${props.look().checked}.`}</Detail>
        </If>
        <Note>{props.look().automatic}</Note>
      </View>
      <Buttons>
        <CheckAgain />
        <Close>Close</Close>
      </Buttons>
    </>
  );
}

function Installing(props: { look: Look }) {
  const { run } = useState();
  return (
    <>
      <View class="gap-3">
        <Title>{`Updating to dowse ${props.look().version}`}</Title>
        <Meter label="Update" value={props.look().fraction} />
        <Detail class="tabular-nums">{props.look().progress}</Detail>
      </View>
      <Buttons>
        <Quiet onPress={() => run("cancelUpdate")}>Cancel</Quiet>
      </Buttons>
    </>
  );
}

function Installed(props: { look: Look }) {
  const { run } = useState();
  return (
    <>
      <View class="gap-3">
        <Title>{`dowse ${props.look().version} is installed`}</Title>
        <Detail>
          {`Restart dowse to run it. Your windows and searches come back. Until then dowse ${props.look().current} keeps running.`}
        </Detail>
      </View>
      <Buttons>
        <Close>Later</Close>
        <Button
          kind="primary"
          size="medium"
          icon="rotateCw"
          disabled={props.look().restarting}
          onPress={() => run("restartIntoUpdate")}
        >
          {props.look().restarting ? "Restarting…" : "Restart Now"}
        </Button>
      </Buttons>
    </>
  );
}

function Available(props: { look: Look }) {
  const { run } = useState();
  return (
    <>
      <View class="gap-3">
        <Title>{`dowse ${props.look().version} is available`}</Title>
        <Detail>{`You have ${props.look().current}.`}</Detail>
        <If when={props.look().notes.trim()}>
          <Notes markdown={props.look().notes} />
        </If>
        <If when={props.look().error}>
          <Text class="text-sm text-destructive">{`The update failed: ${props.look().error}`}</Text>
        </If>
        <If when={props.look().cannotInstall}>
          <Detail>
            {`dowse cannot install it here: ${props.look().cannotInstall}. Download it from the release page.`}
          </Detail>
        </If>
      </View>
      <Buttons>
        <Quiet icon="github" onPress={() => Shell.browse(props.look().page)}>
          Release Page
        </Quiet>
        <If when={!props.look().skipped}>
          <Quiet onPress={() => run("skipUpdate")}>Skip This Version</Quiet>
        </If>
        <Close>Close</Close>
        <If when={!props.look().cannotInstall}>
          <Button kind="primary" size="medium" icon="download" onPress={() => run("installUpdate")}>
            {props.look().error ? "Try Again" : "Install"}
          </Button>
        </If>
      </Buttons>
    </>
  );
}

function Notes(props: { markdown: string }) {
  return (
    <View class="rounded-md border border-border">
      <Scroll class="max-h-[280px]">
        <View class="p-3">
          <TextView markdown={props.markdown} selectable links="open" class="gap-3" />
        </View>
      </Scroll>
    </View>
  );
}
