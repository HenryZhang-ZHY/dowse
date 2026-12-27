// One tab per open search, each labelled with its query and how much it
// found, and a button for another.
import { Icon, Search, type TabLook } from "dowse-native";
import { Scroll, Text, View } from "nsh";
import { tip } from "../shortcuts";
import { IconButton } from "../ui/button";
import { Note, Spinner } from "../ui/marks";
import { useState } from "./state";

export function TabStrip() {
  const { tabs, run } = useState();
  return (
    <View class="flex-none border-b border-border bg-secondary">
      <Scroll horizontal scrollbar={false}>
        <View role="tablist" class="flex-row items-end gap-0.5 px-2 pt-1.5">
          <Each of={tabs()} key={(tab) => tab.id}>
            {(tab) => <SearchTab tab={tab()} />}
          </Each>
          <View class="pb-[3px] pl-1">
            <IconButton
              icon="plus"
              label={tip("newTab", "New search tab")}
              onPress={() => run("newTab")}
            />
          </View>
        </View>
      </Scroll>
    </View>
  );
}

function SearchTab(props: { tab: TabLook }) {
  const { window, tabs } = useState();
  const close = () => Search.closeTab(window, props.tab.id);
  return (
    <View
      role="tab"
      accessibilityLabel={props.tab.label}
      accessibilityState={{ selected: props.tab.active }}
      onPress={() => Search.activateTab(window, props.tab.id)}
      onAuxClick={(event) => {
        if (event.button === "middle") close();
      }}
      class={`h-[30px] max-w-[260px] flex-none cursor-pointer flex-row items-center gap-1.5 rounded-t-md border border-b-0 pl-3 pr-1 ${
        props.tab.active ? "border-border bg-background" : "border-transparent hover:bg-accent"
      }`}
    >
      <Icon name="search" size={12} class="tint-muted-foreground" />
      <Text
        class={`line-clamp-1 min-w-0 text-sm ${props.tab.active ? "text-foreground" : "text-muted-foreground"}`}
      >
        {props.tab.label}
      </Text>
      <If when={props.tab.searching}>
        <Spinner size={12} />
      </If>
      <If when={props.tab.count}>
        <Note class="flex-none">{props.tab.count ?? ""}</Note>
      </If>
      <View class="w-6 flex-none">
        <If when={tabs().length > 1}>
          <IconButton icon="close" label={tip("closeTab", "Close tab")} onPress={close} />
        </If>
      </View>
    </View>
  );
}
