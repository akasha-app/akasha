import * as Dialog from "@kobalte/core/dialog";
import type { JSX } from "@solidjs/web";
import { createSignal, onCleanup, Show } from "solid-js";
import { t } from "./language.ts";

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

/** A step that takes the passkey. It tells first what it does. */
export function Confirm(props: {
  open: boolean;
  close: () => void;
  title: string;
  /** Whether one is registered for this address. */
  passkey: boolean;
  /** Whether an earlier answer still holds for it. */
  holds?: boolean;
  go: string;
  /** Whether the person still has to choose something here. */
  unchosen?: boolean;
  /** What is told below the buttons, after what is said of the passkey. */
  hint?: string;
  /** Throws what the person is told here. */
  act: (signal: AbortSignal) => Promise<void>;
  children: JSX.Element;
}) {
  const [isBusy, setBusy] = createSignal(false);
  const [failed, setFailed] = createSignal("");
  let asking = new AbortController();
  onCleanup(() => asking.abort());
  // An answer given after the person went back does nothing.
  const close = () => {
    asking.abort();
    setFailed("");
    props.close();
  };
  const act = async () => {
    setBusy(true);
    setFailed("");
    asking = new AbortController();
    try {
      await props.act(asking.signal);
    } catch (error) {
      if (!asking.signal.aborted)
        setFailed(error instanceof Error ? error.message : String(error));
    }
    setBusy(false);
  };
  return (
    <Modal open={props.open} close={close} title={props.title}>
      <Show
        when={props.passkey}
        fallback={
          <>
            <p>
              {t(
                "This takes a passkey, and none is registered for this address yet.",
                "本人だと確かめるため、パスキーを使います。この端末はまだ登録されていません。",
              )}
            </p>
            <div class="modal-bar">
              <a class="button go" href="/settings/devices">
                {t("Register this device", "この端末を登録する")}
              </a>
              <button type="button" onClick={close}>
                {t("Back", "戻る")}
              </button>
            </div>
          </>
        }
      >
        {props.children}
        <Show when={failed()}>
          <p class="bad" role="alert">
            {failed()}
          </p>
        </Show>
        <div class="modal-bar">
          <button
            type="button"
            class="go"
            disabled={isBusy() || props.unchosen}
            onClick={() => void act()}
          >
            {isBusy() ? t("One moment…", "確かめています…") : props.go}
          </button>
          <button type="button" onClick={close}>
            {t("Back", "戻る")}
          </button>
        </div>
        <p class="hint">
          {props.holds
            ? t(
                "You answered with your passkey a moment ago, so you are not asked for it now.",
                "さっき確かめたばかりなので、いまはパスキーを聞きません。",
              )
            : t(
                "Your passkey confirms it.",
                "押すと、パスキーで本人かを確かめます。",
              )}{" "}
          {props.hint}
        </p>
      </Show>
    </Modal>
  );
}
