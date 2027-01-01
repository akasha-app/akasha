import * as Dialog from "@kobalte/core/dialog";
import { createEffect, createMemo, createSignal, For, Show } from "solid-js";
import { type Findable, search, type Thing, things } from "./finder.ts";
import { t } from "./language.ts";
import { BACK } from "./list.ts";
import { go } from "./route.ts";
import { ask } from "./server.ts";
import { Icon } from "./ui.tsx";

const places: Record<keyof Findable, string> = {
  desk: "/api/desk",
  tasks: `/api/tasks?limit=${BACK}`,
  closed: `/api/tasks?closed&limit=${BACK}`,
  runs: `/api/journal?limit=${BACK}`,
  items: `/api/inbox?limit=${BACK}`,
  calls: `/api/sent?limit=${BACK}`,
  rules: "/api/rules",
  accounts: "/api/accounts",
  ais: "/api/ais",
};

const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
// On a Mac, Control and K remove the rest of a line that is being written.
const isOurs = (event: KeyboardEvent) =>
  isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;

const [isOpen, setOpen] = createSignal(false);

export const FindButton = (props: { big?: boolean }) => (
  <button type="button" class="find" onClick={() => setOpen(true)}>
    <Icon name="search" />
    <span>{t("Find, go to", "探す・移る")}</span>
    <Show when={!props.big}>
      <kbd>{isMac ? "⌘K" : "Ctrl K"}</kbd>
    </Show>
  </button>
);

/** Steps through the list that is on the page. */
function step(by: number) {
  const rows = [...document.querySelectorAll<HTMLElement>(".list .row > a")];
  const at = rows.findIndex((row) => row.closest(".row.on"));
  const next = rows[at < 0 ? 0 : at + by];
  // On a phone the one that is open hides the list.
  if (!next?.checkVisibility()) return;
  next.click();
  next.scrollIntoView({ block: "nearest" });
}

function press(event: KeyboardEvent) {
  if (event.isComposing || event.altKey || event.shiftKey) return;
  const isBusy = !!document.querySelector("[role=dialog]");
  if (event.key === "k" && isOurs(event)) {
    event.preventDefault();
    if (!isBusy) setOpen(true);
    return;
  }
  if (isBusy || event.metaKey || event.ctrlKey) return;
  if ((event.target as Element).closest?.("input, textarea, select")) return;
  if (event.key === "j") step(1);
  if (event.key === "k") step(-1);
}

const option = (at: number) => `found-${at}`;

/** Finds a page or a thing by its words, and goes there. */
export function Finder(props: { pages: Thing[] }) {
  const [words, setWords] = createSignal("");
  const [told, setTold] = createSignal<Findable>({});
  const [reads, setReads] = createSignal(0);
  const [missed, setMissed] = createSignal(0);
  const [at, setAt] = createSignal(0);
  const found = createMemo(() =>
    search(words(), [...props.pages, ...things(told())]),
  );
  createEffect(
    () => undefined,
    () => {
      document.addEventListener("keydown", press);
      return () => document.removeEventListener("keydown", press);
    },
  );
  createEffect(isOpen, (isOpen) => {
    if (!isOpen) return;
    let isOver = false;
    const all = Object.entries(places);
    setMissed(0);
    setReads(all.length);
    for (const [name, place] of all)
      ask(place)
        .then(
          (said) => !isOver && setTold((had) => ({ ...had, [name]: said })),
          () => !isOver && setMissed((n) => n + 1),
        )
        .finally(() => !isOver && setReads((n) => n - 1));
    return () => {
      isOver = true;
    };
  });
  const close = () => {
    setOpen(false);
    // What is gone by the next time, or cannot be read then, is not found.
    setTold({});
    setWords("");
    setAt(0);
  };
  const key = (event: KeyboardEvent) => {
    if (event.isComposing) return;
    const by = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (by) {
      event.preventDefault();
      setAt(Math.max(0, Math.min(found().length - 1, at() + by)));
    }
    const thing = event.key === "Enter" && found()[at()];
    if (!thing) return;
    event.preventDefault();
    close();
    go(thing.to);
  };
  return (
    <Dialog.Root open={isOpen()} onOpenChange={(on) => on || close()}>
      <Dialog.Portal mount={document.getElementById("app") ?? undefined}>
        <Dialog.Overlay class="veil" />
        <div class="modal-place top">
          <Dialog.Content class="modal finder">
            <Dialog.Title class="hush">
              {t("Find, go to", "探す・移る")}
            </Dialog.Title>
            <input
              // The dialog gives it the focus later than one begins to type.
              ref={(field) => queueMicrotask(() => field.focus())}
              type="text"
              role="combobox"
              aria-expanded="true"
              aria-controls="found"
              aria-activedescendant={found().length ? option(at()) : undefined}
              aria-label={t("Find", "探す")}
              placeholder={t("A name, a number, a word", "名前、番号、言葉")}
              autocomplete="off"
              value={words()}
              onInput={(event) => {
                setWords(event.currentTarget.value);
                setAt(0);
              }}
              onKeyDown={key}
            />
            <div id="found" role="listbox" aria-label={t("Found", "結果")}>
              <For each={found()} keyed={(thing) => thing.to}>
                {(thing, n) => (
                  <a
                    id={option(n())}
                    role="option"
                    tabindex="-1"
                    aria-selected={n() === at() ? "true" : "false"}
                    class={{ on: n() === at() }}
                    href={thing().to}
                    onClick={close}
                  >
                    <Icon name={thing().icon} />
                    <span class="clip">{thing().name}</span>
                    <small>
                      {thing().kind} {thing().number}
                    </small>
                  </a>
                )}
              </For>
            </div>
            <p class="hint" role="status">
              <Show when={!found().length}>
                {reads()
                  ? t("Reading…", "読んでいます…")
                  : t("Nothing is found. ", "見つかりません。")}
              </Show>
              <Show when={!found().length && !reads() && !missed()}>
                {t(
                  `Of what grows, the latest ${BACK} are looked through.`,
                  `仕事や実行などは、それぞれ新しい${BACK}件から探しています。`,
                )}
              </Show>
              <Show when={missed() && !reads()}>
                {t(
                  "A part could not be read, and is not among these.",
                  "読めなかったものがあり、ここには出ていません。",
                )}
              </Show>
            </p>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
