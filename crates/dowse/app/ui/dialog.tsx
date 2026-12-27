// Dialogs over a window.
import type { JSX } from "nsh";
import { Dialog as BaseDialog } from "nsh/base";

/**
 * A card over a darkened window. Escape and a press outside close it.
 * `place` is a class: its width, and its margins, which say where it stands.
 */
export function Dialog(props: {
  label: string;
  place: string;
  onClose: () => void;
  children: JSX.Element;
}) {
  return (
    <BaseDialog
      animation="none"
      accessibilityLabel={props.label}
      closeOnBackdropPress
      onOpenChange={(change) => {
        if (!change.open) props.onClose();
      }}
      backdropClass="absolute inset-0 bg-backdrop"
      class={`max-h-[90%] max-w-[94%] rounded-[12px] border border-border bg-popover shadow-xl ${props.place}`}
    >
      {props.children}
    </BaseDialog>
  );
}
