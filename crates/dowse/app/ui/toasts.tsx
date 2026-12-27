// The messages over a window's lower right corner.
import { Icon, Search, type ToastLook } from "dowse-native";
import { Text, View } from "nsh";
import { IconButton } from "./button";

export function Toasts(props: { window: number; toasts: ToastLook[] }) {
  return (
    <View class="absolute bottom-10 right-4 items-end gap-2">
      <Each of={props.toasts} key={(toast) => toast.id}>
        {(toast) => (
          <View
            role="alert"
            accessibilityLabel={toast().text}
            class="w-[380px] flex-row items-start gap-2 rounded-lg border border-border bg-popover py-2 pl-3 pr-1 shadow-lg"
          >
            <Icon
              name={toast().error ? "triangleAlert" : "info"}
              size={16}
              class={`mt-1 ${toast().error ? "tint-destructive" : "tint-info"}`}
            />
            <Text class="select-text min-w-0 flex-1 py-0.5 text-sm">
              {toast().text}
            </Text>
            <IconButton
              icon="close"
              label="Dismiss"
              onPress={() => Search.dismiss(props.window, toast().id)}
            />
          </View>
        )}
      </Each>
    </View>
  );
}
