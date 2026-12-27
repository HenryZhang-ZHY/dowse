// The log as it is written.
import { Field, LogRecords, Tools, type ToolsLook } from "dowse-native";
import { View } from "nsh";
import { Note, Segmented, ticked, TickBox } from "../ui/marks";

const LEVELS = Tools.levels().map((level) => ({
  value: level,
  label: level.charAt(0).toUpperCase() + level.slice(1),
}));

export function Logs(props: { look: () => ToolsLook }) {
  return (
    <View class="min-h-0 flex-1">
      <View class="flex-none flex-row items-center gap-3 px-3 py-2">
        <Segmented
          choices={LEVELS}
          selected={props.look().level}
          onChoose={(level) => Tools.setLevel(level)}
        />
        <View class="w-[280px]">
          <Field
            window={0}
            of="log"
            placeholder="Filter by text or module"
            icon="search"
            clearable
          />
        </View>
        <TickBox
          label="Follow"
          words="Follow"
          state={ticked(props.look().follow)}
          onChange={() => Tools.toggleFollow()}
        />
        <View class="flex-1" />
        <Note class="tabular-nums">{props.look().records}</Note>
      </View>
      <LogRecords class="min-h-0 flex-1" />
    </View>
  );
}
