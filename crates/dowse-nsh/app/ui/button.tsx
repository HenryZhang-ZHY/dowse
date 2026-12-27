// Buttons: of an icon, of an icon and words, and words that act as a link.
import { Icon } from "dowse-native";
import { type JSX, Text, View } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";

/** `ghost` shows its surface only under the pointer; `primary` is the one thing to do here. */
export type Kind = "ghost" | "outline" | "primary";
export type Size = "small" | "medium";

const RING = "focus-visible:outline-2 focus-visible:outline-ring";

const KINDS: Record<Kind, string> = {
  ghost: "hover:bg-accent",
  outline: "border border-input bg-background hover:bg-accent",
  primary: "bg-primary hover:opacity-88",
};

const shape = (kind: Kind, size: Size) =>
  `flex-row flex-none items-center justify-center gap-1.5 rounded-md active:opacity-70 ${KINDS[kind]} ${
    size === "medium" ? "h-[30px]" : "h-6"
  }`;

const wide = (size: Size) => (size === "medium" ? "px-3" : "px-2");
const square = (size: Size) => (size === "medium" ? "w-[30px]" : "w-6");
const iconSize = (size: Size) => (size === "medium" ? 16 : 14);
const tint = (kind: Kind) => (kind === "primary" ? "tint-primary-foreground" : "tint-foreground");

/** What a control does, shown while the pointer rests on it. */
export function Tip(props: { text: string }) {
  return (
    <Tooltip
      placement="bottom"
      class="max-w-[420px] rounded-md border border-border bg-popover px-2 py-1 shadow-md"
    >
      <Text class="text-xs text-foreground">{props.text}</Text>
    </Tooltip>
  );
}

function Words(props: { kind: Kind; size: Size; children: string }) {
  return (
    <Text
      class={`line-clamp-1 font-medium ${props.size === "medium" ? "text-sm" : "text-xs"} ${
        props.kind === "primary" ? "text-primary-foreground" : "text-foreground"
      }`}
    >
      {props.children}
    </Text>
  );
}

/** A button showing only an icon; `label` says what it does. */
export function IconButton(props: {
  icon: Icon;
  label: string;
  /** It stands for something that is on. */
  selected?: boolean;
  /** How that shows: `strong` for an option in force, else as something open. */
  strong?: boolean;
  /** What it opens is shown. */
  expanded?: boolean;
  disabled?: boolean;
  onPress: () => void;
}) {
  const strong = () => !!props.selected && !!props.strong;
  return (
    <BaseButton
      accessibilityLabel={props.label}
      selected={props.selected}
      expanded={props.expanded}
      disabled={props.disabled}
      onPress={() => props.onPress()}
      tooltip={<Tip text={props.label} />}
      class={`${shape("ghost", "small")} ${square("small")} ${RING} disabled:opacity-40`}
      classList={{
        "bg-primary": strong(),
        "bg-accent": !!props.selected && !strong(),
        "rotate-180": !!props.expanded,
      }}
    >
      <Icon
        name={props.icon}
        size={iconSize("small")}
        class={strong() ? "tint-primary-foreground" : "tint-foreground"}
      />
    </BaseButton>
  );
}

/** A button with words, and an icon before them when there is one. */
export function Button(props: {
  kind?: Kind;
  size?: Size;
  icon?: Icon;
  tip?: string;
  disabled?: boolean;
  onPress?: () => void;
  children: string;
}) {
  const kind = props.kind ?? "ghost";
  const size = props.size ?? "small";
  const icon = props.icon;
  return (
    <BaseButton
      disabled={props.disabled}
      onPress={() => props.onPress?.()}
      tooltip={props.tip ? <Tip text={props.tip} /> : undefined}
      class={`${shape(kind, size)} ${wide(size)} ${RING} disabled:opacity-40`}
    >
      {icon ? <Icon name={icon} size={iconSize(size)} class={tint(kind)} /> : null}
      <Words kind={kind} size={size}>
        {props.children}
      </Words>
    </BaseButton>
  );
}

/** What opens a menu: a button in looks. The menu itself answers the press. */
export function Trigger(props: {
  kind?: Kind;
  icon?: Icon;
  /** Its name, where it shows only an icon. */
  label?: string;
  tip?: string;
  /** A sign that it opens something. */
  caret?: boolean;
  children?: string;
}) {
  const kind = props.kind ?? "ghost";
  const icon = props.icon;
  const words = props.label === undefined;
  return (
    <View
      accessibilityLabel={props.label}
      tooltip={props.tip ? <Tip text={props.tip} /> : undefined}
      class={`${shape(kind, "small")} ${words ? wide("small") : square("small")} cursor-pointer`}
    >
      {icon ? <Icon name={icon} size={iconSize("small")} class={tint(kind)} /> : null}
      {words ? (
        <Words kind={kind} size="small">
          {props.children ?? ""}
        </Words>
      ) : null}
      {props.caret ? <Icon name="chevronDown" size={12} class={tint(kind)} /> : null}
    </View>
  );
}

/** Words that do something, underlined under the pointer. */
export function Link(props: { onPress: () => void; class?: string; children: string }) {
  return (
    <BaseButton onPress={() => props.onPress()} class={`group flex-none rounded-[3px] ${RING}`}>
      <Text class={`line-clamp-1 text-info group-hover:underline ${props.class ?? "text-xs"}`}>
        {props.children}
      </Text>
    </BaseButton>
  );
}

/** Words in a bar that do something. */
export function Action(props: {
  color: string;
  tip?: string;
  onPress: () => void;
  children: string;
}): JSX.Element {
  return (
    <BaseButton
      onPress={() => props.onPress()}
      tooltip={props.tip ? <Tip text={props.tip} /> : undefined}
      class={`flex-none rounded-[3px] hover:opacity-70 ${RING}`}
    >
      <Text class={`text-xs ${props.color}`}>{props.children}</Text>
    </BaseButton>
  );
}
