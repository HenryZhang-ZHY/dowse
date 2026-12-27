// The command palette: every command of the window by name, plus the open
// tabs, the scope's tags, recent workspaces and the query language's
// qualifiers, found by fuzzy matching as you type.
import { Icon, Palette as Commands, type PaletteRow } from "dowse-native";
import { computed, resource, signal, Text, View } from "nsh";
import { Command } from "nsh/base";
import { useState } from "../search/state";
import { Note } from "../ui/marks";

export function Palette() {
  const { window } = useState();
  const query = signal("");
  const rows = resource(
    () => ({ query: query() }),
    ({ query }) => Commands.list(window, query),
    { initialValue: [] },
  );
  const found = computed(() => new Map(rows().map((row) => [row.id, row])));
  // In their groups until something is typed, then the best first.
  const ranked = () => query().trim() !== "";
  return (
    <Command
      class="max-h-[480px] p-2"
      accessibilityLabel="Command palette"
      placeholder="Type a command, a tab, a tag or a qualifier…"
      filterable={false}
      autoFocus
      query={query()}
      onQueryChange={(change) => query.set(change.query)}
      items={rows().map((row) => ({
        id: row.id,
        label: row.label,
        group: ranked() ? undefined : row.group,
      }))}
      searchPrefix={<Icon name="search" size={16} class="tint-muted-foreground" />}
      searchBarClass="h-[38px] flex-row items-center gap-2 border-b border-border px-2"
      searchClass="min-w-0 flex-1"
      listClass="pt-2"
      itemClass="h-8 rounded-md px-2 focus:bg-accent"
      groupClass="px-2 pb-1 pt-2 text-xs font-semibold text-muted-foreground"
      empty={<Text class="p-4 text-sm text-muted-foreground">No matching command</Text>}
      renderItem={(entry) => {
        const row = found().get(entry.id);
        return row ? <Row row={row} group={!entry.group} /> : <View />;
      }}
      onSelect={(chosen) => Commands.choose(window, chosen.id)}
    />
  );
}

/** Icon, label, the group when ranked, a check, and the shortcut. */
function Row(props: { row: PaletteRow; group: boolean }) {
  return (
    <View class="h-full flex-1 flex-row items-center gap-2">
      <Icon name={props.row.icon} size={14} class="tint-muted-foreground" />
      <Text class="line-clamp-1 min-w-0 flex-1 text-sm">{props.row.label}</Text>
      <If when={props.group}>
        <Note class="flex-none">{props.row.group}</Note>
      </If>
      <If when={props.row.checked}>
        <Icon name="check" size={14} class="tint-foreground" />
      </If>
      <If when={props.row.shortcut}>
        <View class="flex-none rounded-[4px] bg-secondary px-1.5 py-px">
          <Note>{props.row.shortcut ?? ""}</Note>
        </View>
      </If>
    </View>
  );
}
