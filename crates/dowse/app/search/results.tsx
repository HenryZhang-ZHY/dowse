// The results: a line that sums them up, and their snippets or a table, or a
// note where there is nothing to show.
import { MatchTable, type ResultsLook, type ResultsView, Search, Snippets } from "dowse-native";
import { computed, type JSX, Text, View } from "nsh";
import { shortcut, tip } from "../shortcuts";
import { Tip, Trigger } from "../ui/button";
import { type Choice, EmptyState, Segmented, Spinner } from "../ui/marks";
import { Dropdown, Entry, Separator } from "../ui/menu";
import { useState } from "./state";
import { Tips } from "./welcome";

export function Results() {
  const { window, results } = useState();
  const shown = computed(() => results().shown);
  return (
    <View class="min-h-0 min-w-0 flex-1">
      <Summary />
      {body(shown(), window, results)}
    </View>
  );
}

function body(
  shown: ResultsLook["shown"],
  window: number,
  results: () => ResultsLook,
): JSX.Element {
  switch (shown) {
    case "tips":
      return <Tips />;
    case "searching":
      return <View class="flex-1" />;
    case "queryError":
      return (
        <EmptyState icon="triangleAlert" danger title="Invalid query" detail={results().detail} />
      );
    case "nothingInScope":
      return <EmptyState icon="tag" title="No repositories in scope" detail={results().detail} />;
    case "noMatches":
      return (
        <EmptyState
          icon="search"
          title="No results"
          detail="Try a shorter query, turn off whole word or case matching, widen the path filter, or widen the scope."
        />
      );
    case "noneLeft":
      return (
        <EmptyState
          icon="search"
          title="No results"
          detail="Nothing matches with the current filters. Try clearing them."
        />
      );
    case "table":
      return <MatchTable window={window} class="min-h-0 flex-1" />;
    case "snippets":
      return <Snippets window={window} class="min-h-0 flex-1" />;
  }
}

function Summary() {
  const { results } = useState();
  return (
    <View class="min-h-9 flex-none flex-row flex-wrap items-center gap-2 px-4 py-1">
      <If when={results().searching}>
        <Spinner size={14} />
      </If>
      <Text class="line-clamp-1 min-w-[240px] flex-1 text-sm text-muted-foreground">
        {results().summary}
      </Text>
      <If when={results().found}>
        <Controls />
      </If>
    </View>
  );
}

const VIEWS: Choice<ResultsView>[] = [
  { value: "snippets", icon: "rows3", label: "Snippets" },
  { value: "table", icon: "table", label: "Table" },
];

/** Switch between snippets and the table, and export or copy the rows. */
function Controls() {
  const { window, results } = useState();
  return (
    <View class="flex-none flex-row items-center gap-2">
      <View tooltip={<Tip text={tip("toggleResultsView", "Snippets, or a table to sort")} />}>
        <Segmented
          choices={VIEWS}
          selected={results().view}
          onChoose={(view) => Search.setView(window, view)}
        />
      </View>
      <Dropdown
        width={280}
        trigger={
          <Trigger icon="download" caret tip="Save or copy the matching lines as a table">
            Export
          </Trigger>
        }
      >
        <ExportMenu />
      </Dropdown>
    </View>
  );
}

function ExportMenu() {
  const { window } = useState();
  return (
    <>
      <Each of={Search.exportFormats()} key={(format) => format}>
        {(format) => (
          <Entry
            icon="download"
            label={`Export as ${format()}…`}
            shortcut={format() === "CSV" ? shortcut("exportResults") : undefined}
            onSelect={() => Search.exportResults(window, format())}
          />
        )}
      </Each>
      <Separator />
      <Entry
        icon="copy"
        label="Copy as TSV, for spreadsheets"
        onSelect={() => Search.copyResults(window, "TSV")}
      />
      <Entry
        icon="copy"
        label="Copy as Markdown"
        onSelect={() => Search.copyResults(window, "Markdown")}
      />
    </>
  );
}
