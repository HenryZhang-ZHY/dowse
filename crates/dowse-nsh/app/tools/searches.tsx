// The latest searches, newest first.
import { type SearchLook, Tools } from "dowse-native";
import { Text, View } from "nsh";
import { Live } from "../ui/live";
import { Note } from "../ui/marks";
import { Scrolling } from "../ui/scrolling";

/** The columns and their widths; the last takes what is left. */
const COLUMNS: { of: keyof SearchLook; name: string; width: string }[] = [
  { of: "time", name: "Time", width: "w-[70px] flex-none" },
  { of: "from", name: "From", width: "w-[60px] flex-none" },
  { of: "took", name: "Took", width: "w-[72px] flex-none" },
  { of: "choosing", name: "Choosing", width: "w-[72px] flex-none" },
  { of: "read", name: "Read", width: "w-[120px] flex-none" },
  { of: "found", name: "Found", width: "w-[160px] flex-none" },
  { of: "bytes", name: "Bytes", width: "w-20 flex-none" },
  { of: "query", name: "Query", width: "min-w-0 flex-1" },
];

export function Searches() {
  return (
    <View class="min-h-0 flex-1">
      <View class="flex-none flex-row items-center gap-3 border-b border-border px-3 py-1">
        <Each of={COLUMNS}>{(column) => <Note class={column().width}>{column().name}</Note>}</Each>
      </View>
      <Live of={() => Tools.searches()}>{(searches) => <Rows searches={searches()} />}</Live>
    </View>
  );
}

function Rows(props: { searches: SearchLook[] }) {
  return (
    <Scrolling>
      <If
        when={props.searches.length > 0}
        else={
          <Text class="p-4 text-sm text-muted-foreground">
            No searches yet. Searches from windows and from the command line show here, newest
            first.
          </Text>
        }
      >
        <Each of={props.searches}>
          {(search, index) => (
            <View
              class="flex-row items-center gap-3 px-3 py-1"
              classList={{ "bg-secondary": index() % 2 === 1 }}
            >
              <Each of={COLUMNS}>
                {(column) => (
                  <Text class={`line-clamp-1 text-sm tabular-nums ${column().width}`}>
                    {search()[column().of]}
                  </Text>
                )}
              </Each>
            </View>
          )}
        </Each>
      </If>
    </Scrolling>
  );
}
