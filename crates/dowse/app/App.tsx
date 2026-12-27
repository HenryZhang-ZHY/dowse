// The app's windows. Which are open is the state's to say; here they are
// only shown.
import { type Frame, Shell } from "dowse-native";
import { mount } from "nsh";
import { SearchWindow } from "./search/window";
import { ToolsWindow } from "./tools/window";

const frames = await Shell.start();

const searches = () => frames().filter((frame) => frame.window !== 0);
const tools = () => frames().find((frame) => frame.window === 0);

function App() {
  return (
    <>
      <Each of={searches()} key={(frame: Frame) => frame.window}>
        {(frame) => <SearchWindow frame={frame()} />}
      </Each>
      <ToolsWindow frame={tools()} />
    </>
  );
}

mount(App);
