// The dialogs over a search window.
import { computed } from "nsh";
import { useState } from "../search/state";
import { Dialog } from "../ui/dialog";
import { About } from "./about";
import { Palette } from "./palette";
import { Updates } from "./updates";

export function Dialogs() {
  const { chrome, run } = useState();
  const shown = computed(() => chrome().dialog);
  const close = () => run("closeDialog");
  return (
    <>
      <If when={shown() === "about"}>
        <Dialog label="About dowse" place="m-auto w-[400px]" onClose={close}>
          <About />
        </Dialog>
      </If>
      <If when={shown() === "updates"}>
        <Dialog label="Updates" place="m-auto w-[560px]" onClose={close}>
          <Updates />
        </Dialog>
      </If>
      <If when={shown() === "commandPalette"}>
        <Dialog label="Command palette" place="mx-auto mt-[72px] w-[640px]" onClose={close}>
          <Palette />
        </Dialog>
      </If>
    </>
  );
}
