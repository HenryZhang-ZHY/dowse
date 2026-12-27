// Menus that open from a button.
import { Icon } from "dowse-native";
import { type JSX, Text, View } from "nsh";
import { Menu, MenuItem, MenuSeparator, Submenu } from "nsh/base";

const ROW = "flex-row items-center gap-2 min-h-7 rounded-md hover:bg-accent";

/** A menu opened by `trigger`, `width` points wide or wider. */
export function Dropdown(props: { trigger: JSX.Element; width: number; children: JSX.Element }) {
  return (
    <Menu
      offset={4}
      trigger={props.trigger}
      popupClass="rounded-lg border border-border bg-popover p-1 shadow-lg"
      popupStyle={{ minWidth: props.width }}
    >
      {props.children}
    </Menu>
  );
}

/** One row of a menu; with `checked`, one that is on or off. */
export function Entry(props: {
  label: string;
  icon?: Icon;
  shortcut?: string;
  checked?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}) {
  return (
    <MenuItem
      checked={props.checked}
      disabled={props.disabled}
      onSelect={() => props.onSelect()}
      class={`${ROW} px-2 focus:bg-accent disabled:opacity-45`}
    >
      <If when={props.icon}>
        {(icon) => <Icon name={icon()} size={16} class="tint-muted-foreground" />}
      </If>
      <Text class="line-clamp-1 flex-1 text-sm text-foreground">{props.label}</Text>
      <If when={props.shortcut}>
        <Text class="flex-none pl-4 text-xs text-muted-foreground">{props.shortcut}</Text>
      </If>
      <If when={props.checked !== undefined}>
        <View class="w-4 flex-none">
          <If when={props.checked}>
            <Icon name="check" size={16} class="tint-foreground" />
          </If>
        </View>
      </If>
    </MenuItem>
  );
}

/** A row with a button of its own at its end. */
export function EntryWith(props: { onSelect: () => void; children: JSX.Element }) {
  return (
    <MenuItem
      onSelect={() => props.onSelect()}
      class={`${ROW} max-w-[420px] pl-2 pr-1 focus:bg-accent`}
    >
      {props.children}
    </MenuItem>
  );
}

/** A menu that opens beside its row. */
export function Nested(props: { label: string; children: JSX.Element }) {
  return (
    <Submenu
      trigger={
        <View class={`${ROW} px-2`}>
          <Text class="flex-1 text-sm text-foreground">{props.label}</Text>
          <Icon name="chevronRight" size={14} class="tint-muted-foreground" />
        </View>
      }
    >
      {props.children}
    </Submenu>
  );
}

export function Separator() {
  return <MenuSeparator class="my-1 h-px bg-border" />;
}

/** A title over the rows below it. */
export function Heading(props: { children: string }) {
  return (
    <Text class="px-2 py-1 text-xs font-semibold text-muted-foreground">{props.children}</Text>
  );
}
