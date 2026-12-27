// Small things that say something, and small choices.
import { Icon, type Tick } from "dowse-native";
import { type JSX, Text, View } from "nsh";
import { Checkbox, Progress, Tab, Tabs } from "nsh/base";

/** Words, in the size of explanations. */
export function Note(props: { class?: string; children: string }) {
  return <Text class={`text-xs text-muted-foreground ${props.class ?? ""}`}>{props.children}</Text>;
}

/** A small title over a group of rows. */
export function SectionTitle(props: { class?: string; children: string }) {
  return <Note class={`font-semibold ${props.class ?? ""}`}>{props.children.toUpperCase()}</Note>;
}

/** Something is going on. */
export function Spinner(props: { size: number }) {
  return <Icon name="loaderCircle" size={props.size} class="animate-spin tint-muted-foreground" />;
}

/** A small rounded label. */
export function Chip(props: { icon: Icon; strong?: boolean; children: string }) {
  return (
    <View class="flex-none flex-row items-center gap-1 rounded-[4px] border border-border px-1.5 py-px">
      <Icon
        name={props.icon}
        size={12}
        class={props.strong ? "tint-foreground" : "tint-muted-foreground"}
      />
      <Text
        class={`line-clamp-1 text-xs ${props.strong ? "text-foreground" : "text-muted-foreground"}`}
      >
        {props.children}
      </Text>
    </View>
  );
}

/** What a place says when it has nothing else to show. */
export function EmptyState(props: {
  icon: Icon;
  danger?: boolean;
  title: string;
  detail?: string;
  children?: JSX.Element;
}) {
  return (
    <View class="flex-1 items-center justify-center gap-2 px-8 py-12">
      <Icon
        name={props.icon}
        size={28}
        class={props.danger ? "tint-destructive" : "tint-muted-foreground"}
      />
      <Text class="text-center text-sm font-semibold">{props.title}</Text>
      <Text class="max-w-[560px] text-center text-sm text-muted-foreground">
        {props.detail ?? ""}
      </Text>
      {props.children}
    </View>
  );
}

/** A bar filled to `value` of 1, or moving when that is unknown. */
export function Meter(props: { label: string; value?: number | null }) {
  return (
    <Progress
      accessibilityLabel={props.label}
      value={(props.value ?? 0) * 100}
      indeterminate={props.value == null}
      trackClass="h-1.5 overflow-hidden rounded-full bg-accent"
      indicatorClass="h-full rounded-full bg-primary"
    />
  );
}

/** A checkbox; `words` beside it are part of what can be pressed. */
export function TickBox(props: {
  label: string;
  words?: string;
  state: Tick;
  disabled?: boolean;
  onChange: () => void;
}) {
  return (
    <Checkbox
      accessibilityLabel={props.label}
      checked={props.state !== "off"}
      disabled={props.disabled}
      onChange={() => props.onChange()}
      class="flex-none flex-row items-center gap-1.5 focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50"
      indicatorClass="size-4 items-center justify-center rounded-[4px] border border-muted-foreground checked:border-primary checked:bg-primary"
      indicator={
        <If when={props.state !== "off"}>
          <Icon
            name={props.state === "some" ? "minus" : "check"}
            size={12}
            class="tint-primary-foreground"
          />
        </If>
      }
    >
      {props.words ? <Text class="text-sm">{props.words}</Text> : null}
    </Checkbox>
  );
}

export const ticked = (on: boolean): Tick => (on ? "on" : "off");

export interface Choice<T extends string> {
  value: T;
  icon?: Icon;
  label: string;
}

/** One of a few choices, side by side. */
export function Segmented<T extends string>(props: {
  choices: Choice<T>[];
  selected: T;
  onChoose: (value: T) => void;
}) {
  return (
    <Tabs
      class="flex-none flex-row rounded-[8px] bg-secondary p-[3px]"
      indicatorClass="bottom-[3px] top-[3px] rounded-md bg-background shadow-sm"
    >
      <Each of={props.choices} key={(choice) => choice.value}>
        {(choice) => (
          <Tab
            selected={props.selected === choice().value}
            onPress={() => props.onChoose(choice().value)}
            class="h-6 flex-row items-center gap-1.5 rounded-md px-2.5 focus-visible:outline-2 focus-visible:outline-ring"
          >
            <If when={choice().icon}>
              {(icon) => <Icon name={icon()} size={14} class="tint-foreground" />}
            </If>
            <Text class="line-clamp-1 text-xs font-medium">{choice().label}</Text>
          </Tab>
        )}
      </Each>
    </Tabs>
  );
}
