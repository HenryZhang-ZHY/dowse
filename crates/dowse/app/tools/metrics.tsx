// How the app does, in numbers.
import { type MetricsLook, type Tile as TileLook, Tools } from "dowse-native";
import { Text, View } from "nsh";
import { Live } from "../ui/live";
import { Note, SectionTitle } from "../ui/marks";
import { Scrolling } from "../ui/scrolling";

export function Metrics() {
  return <Live of={() => Tools.metrics()}>{(look) => <Content look={look()} />}</Live>;
}

function Content(props: { look: MetricsLook }) {
  return (
    <Scrolling>
      <View class="gap-4 p-4">
        <View class="flex-row flex-wrap gap-3">
          <Each of={props.look.tiles} key={(tile) => tile.title}>
            {(tile) => <Tile tile={tile()} />}
          </Each>
        </View>
        <SectionTitle>Command-line requests</SectionTitle>
        <Text class="text-sm">{props.look.requests}</Text>
        <SectionTitle>Open repositories</SectionTitle>
        <If
          when={props.look.repositories.length > 0}
          else={<Text class="text-sm text-muted-foreground">none</Text>}
        >
          <View>
            <Each of={props.look.repositories}>
              {(repository) => (
                <View class="min-h-8 flex-row items-center gap-3 border-b border-border">
                  <Text class="line-clamp-1 w-[200px] text-sm font-semibold">
                    {repository().name}
                  </Text>
                  <Text class="line-clamp-1 min-w-0 flex-1 text-sm text-muted-foreground">
                    {repository().index}
                  </Text>
                </View>
              )}
            </Each>
          </View>
        </If>
      </View>
    </Scrolling>
  );
}

function Tile(props: { tile: TileLook }) {
  return (
    <View class="w-[250px] gap-1 rounded-lg border border-border p-3">
      <Note>{props.tile.title}</Note>
      <Text class="text-xl font-semibold tabular-nums">{props.tile.value}</Text>
      <Note class="tabular-nums">{props.tile.detail}</Note>
    </View>
  );
}
