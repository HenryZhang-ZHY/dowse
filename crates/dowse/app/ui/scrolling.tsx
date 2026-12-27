// Scrolling areas with a bar that shows where they are.
import { type JSX, Scroll, signal, View, type ViewRef } from "nsh";
import { Scrollbar } from "nsh/base";

/** Its children, scrolling down in what room there is. */
export function Scrolling(props: { children: JSX.Element }) {
  const area = signal<ViewRef>();
  return (
    <View class="relative min-h-0 min-w-0 flex-1">
      <Scroll ref={area} scrollbar={false} class="flex-1">
        {props.children}
      </Scroll>
      <Bar of={area()} />
    </View>
  );
}

/**
 * The bar along the right of the scrolling area or list `of`, in a view that
 * holds both and is positioned.
 */
export function Bar(props: { of?: ViewRef }) {
  return (
    <Scrollbar
      scroll={props.of}
      class="group absolute bottom-0 right-0 top-0 w-3 items-end p-0.5"
      thumbClass="w-1.5 rounded-full bg-muted-foreground opacity-45 group-hover:w-2 group-hover:opacity-80"
    />
  );
}
