// The facets of the results, which narrow them.
import { type FacetLook, type FacetSection, Search } from "dowse-native";
import { Text, View } from "nsh";
import { Link } from "../ui/button";
import { Note, SectionTitle } from "../ui/marks";
import { Scrolling } from "../ui/scrolling";
import { useState } from "./state";

export function Sidebar() {
  const { facets } = useState();
  return (
    <View class="w-60 flex-none border-r border-border bg-sidebar">
      <Scrolling>
        <View class="gap-5 p-3">
          <If when={!facets().known}>
            <Text class="text-sm text-muted-foreground">
              Filters appear here once a search finds matches. They narrow the results without
              changing which repositories are searched.
            </Text>
          </If>
          <Each of={facets().sections} key={(section) => section.kind}>
            {(section) => <Section section={section()} />}
          </Each>
        </View>
      </Scrolling>
    </View>
  );
}

function Section(props: { section: FacetSection }) {
  const { window } = useState();
  return (
    <View class="gap-0.5">
      <View class="flex-row items-center px-2 pb-1">
        <SectionTitle class="flex-1">{props.section.title}</SectionTitle>
        <If when={props.section.narrowed}>
          <Link onPress={() => Search.clearFacet(window, props.section.kind)}>Clear</Link>
        </If>
      </View>
      <Each of={props.section.values} key={(facet) => facet.value}>
        {(facet) => (
          <Facet
            facet={facet()}
            onPress={() => Search.toggleFacet(window, props.section.kind, facet().value)}
          />
        )}
      </Each>
      <If when={props.section.more}>
        <Note class="px-2 pt-1">{props.section.more ?? ""}</Note>
      </If>
    </View>
  );
}

function Facet(props: { facet: FacetLook; onPress: () => void }) {
  return (
    <View
      role="button"
      accessibilityLabel={props.facet.spoken}
      accessibilityState={{ selected: props.facet.chosen }}
      onPress={() => props.onPress()}
      class="cursor-pointer flex-row items-center gap-2 rounded-md px-2 py-1 hover:bg-accent"
      classList={{ "bg-accent": props.facet.chosen }}
    >
      <Text
        class={`line-clamp-1 min-w-0 flex-1 text-sm ${props.facet.chosen ? "font-semibold" : ""}`}
      >
        {props.facet.label}
      </Text>
      <Note class="flex-none">{props.facet.count}</Note>
    </View>
  );
}
