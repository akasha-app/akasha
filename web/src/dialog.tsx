import * as Dialog from "@kobalte/core/dialog";
import type { JSX } from "@solidjs/web";

/** Asks or tells something before the page goes on. */
export const Modal = (props: {
  open: boolean;
  close: () => void;
  title: string;
  children: JSX.Element;
}) => (
  <Dialog.Root open={props.open} onOpenChange={(on) => on || props.close()}>
    <Dialog.Portal mount={document.getElementById("app") ?? undefined}>
      <Dialog.Overlay class="veil" />
      <div class="modal-place">
        <Dialog.Content class="modal">
          <Dialog.Title class="modal-title">{props.title}</Dialog.Title>
          {props.children}
        </Dialog.Content>
      </div>
    </Dialog.Portal>
  </Dialog.Root>
);
