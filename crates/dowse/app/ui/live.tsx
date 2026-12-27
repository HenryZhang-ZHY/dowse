// What the state gives as a promise of an accessor, for the pages to read.
import { type JSX, resource } from "nsh";

/** Its child, once what it shows is known, which then follows the state. */
export function Live<T>(props: {
  of: () => Promise<() => T>;
  children: (look: () => T) => JSX.Element;
}) {
  const asked = resource(() => props.of());
  return <If when={asked()}>{(look) => props.children(() => look()())}</If>;
}
