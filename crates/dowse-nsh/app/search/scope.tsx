// Which repositories are searched: the selected tags as removable chips,
// and a picker listing every tag.
import { Icon, Search, type TagLook } from "dowse-native";
import { Scroll, Text, View } from "nsh";
import { Popover } from "nsh/base";
import { Link, Tip, Trigger } from "../ui/button";
import { Note, SectionTitle } from "../ui/marks";
import { useState } from "./state";

export function ScopeBar() {
  const { scope, run } = useState();
  return (
    <View class="min-h-9 flex-none flex-row flex-wrap items-center gap-2 border-b border-border px-4 py-1">
      <Text class="text-sm text-muted-foreground">{scope().summary}</Text>
      <Each of={scope().selected} key={(tag) => tag.tag}>
        {(tag) => <Selected tag={tag()} />}
      </Each>
      <Picker />
      <If when={scope().selected.length > 0}>
        <Link onPress={() => run("clearScope")}>Clear</Link>
      </If>
    </View>
  );
}

function Selected(props: { tag: TagLook }) {
  const { window } = useState();
  return (
    <View
      role="button"
      accessibilityLabel={`Remove ${props.tag.label} from scope`}
      tooltip={<Tip text="Remove from scope" />}
      onPress={() => Search.toggleTag(window, props.tag.tag)}
      class="cursor-pointer flex-row items-center gap-1 rounded-full bg-accent py-0.5 pl-2 pr-1.5 hover:opacity-80"
    >
      <Text class="text-xs text-accent-foreground">{props.tag.label}</Text>
      <Icon name="close" size={12} class="tint-accent-foreground" />
    </View>
  );
}

function Picker() {
  const { scope } = useState();
  return (
    <Popover
      offset={4}
      align="start"
      trigger={
        <Trigger icon="tag">{scope().selected.length > 0 ? "Tags" : "Narrow by tag"}</Trigger>
      }
    >
      <View class="max-h-[440px] w-[300px] rounded-lg border border-border bg-popover p-2 shadow-lg">
        <If when={scope().groups.length > 0} else={<NoTags />}>
          <Scroll class="max-h-[422px]">
            <View class="gap-2">
              <Each of={scope().groups} key={(group) => group.title}>
                {(group) => (
                  <View class="gap-0.5">
                    <SectionTitle class="px-2 pt-1">{group().title}</SectionTitle>
                    <Each of={group().tags} key={(tag) => tag.tag}>
                      {(tag) => <Option tag={tag()} />}
                    </Each>
                  </View>
                )}
              </Each>
              <Note class="px-2">
                Tags in one group are alternatives; groups narrow each other.
              </Note>
            </View>
          </Scroll>
        </If>
      </View>
    </Popover>
  );
}

function NoTags() {
  return (
    <View class="gap-2 p-1">
      <Text class="text-sm">No tags yet.</Text>
      <Text class="text-sm text-muted-foreground">
        Tag repositories on the Repositories page, e.g. mirror, dev or owner:alice.
      </Text>
    </View>
  );
}

function Option(props: { tag: TagLook }) {
  const { window } = useState();
  return (
    <View
      role="checkbox"
      accessibilityLabel={props.tag.label}
      accessibilityState={{ checked: props.tag.selected }}
      onPress={() => Search.toggleTag(window, props.tag.tag)}
      class="cursor-pointer flex-row items-center gap-2 rounded-md px-2 py-1 hover:bg-accent"
    >
      <View class="w-4 flex-none">
        <If when={props.tag.selected}>
          <Icon name="check" size={14} class="tint-foreground" />
        </If>
      </View>
      <Text class="line-clamp-1 min-w-0 flex-1 text-sm">{props.tag.value}</Text>
      <Note class="flex-none">{props.tag.repos}</Note>
    </View>
  );
}
