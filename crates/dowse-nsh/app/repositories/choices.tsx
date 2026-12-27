// The choices a repository, or several, can be given: how often to pull, and
// where the index is kept.
import { type Location, Repositories } from "dowse-native";
import { Entry, Separator } from "../ui/menu";

const INTERVALS = Repositories.intervals();

export function locationLabel(location: Location): string {
  return location === "inside" ? "In the repository (.tgrep)" : "Outside the repository";
}

/**
 * Rows for the pull intervals, giving `onChoose` the one picked, or null for
 * never. With `current`, the one in use is ticked.
 */
export function IntervalEntries(props: {
  current?: string | null;
  onChoose: (every: string | null) => void;
}) {
  const ticked = (every: string | null) =>
    props.current === undefined ? undefined : props.current === every;
  return (
    <>
      <Entry label="Never" checked={ticked(null)} onSelect={() => props.onChoose(null)} />
      <Separator />
      <Each of={INTERVALS} key={(every) => every}>
        {(every) => (
          <Entry
            label={`Every ${every()}`}
            checked={ticked(every())}
            onSelect={() => props.onChoose(every())}
          />
        )}
      </Each>
    </>
  );
}

/**
 * Rows for the index locations, giving `onChoose` the one picked, or null for
 * the app's `standard`. With `current`, the one in use is ticked.
 */
export function LocationEntries(props: {
  standard: Location;
  current?: Location | null;
  onChoose: (location: Location | null) => void;
}) {
  const ticked = (location: Location | null) =>
    props.current === undefined ? undefined : props.current === location;
  return (
    <>
      <Entry
        label={`Default: ${locationLabel(props.standard)}`}
        checked={ticked(null)}
        onSelect={() => props.onChoose(null)}
      />
      <Separator />
      <Entry
        label={locationLabel("inside")}
        checked={ticked("inside")}
        onSelect={() => props.onChoose("inside")}
      />
      <Entry
        label={locationLabel("outside")}
        checked={ticked("outside")}
        onSelect={() => props.onChoose("outside")}
      />
    </>
  );
}
