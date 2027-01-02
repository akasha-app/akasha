import * as Dialog from "@kobalte/core/dialog";
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Show,
  untrack,
} from "solid-js";
import { t, time } from "../src/language.ts";
import { ask } from "../src/server.ts";
import {
  around,
  counts,
  type Findable,
  offered,
  PARTS,
  type Part,
  search,
  seenAfter,
  type Thing,
  things,
} from "./finder.ts";
import { BACK } from "./list.ts";
import { go, isToday, one, page } from "./route.ts";
import { Icon } from "./ui.tsx";

const places: Record<keyof Findable, string> = {
  desk: "/api/desk",
  briefs: "/api/briefs",
  tasks: `/api/tasks?limit=${BACK}`,
  closed: `/api/tasks?closed&limit=${BACK}`,
  runs: `/api/journal?limit=${BACK}`,
  items: `/api/inbox?limit=${BACK}`,
  calls: `/api/sent?limit=${BACK}`,
  rules: "/api/rules",
  accounts: "/api/accounts",
  ais: "/api/ais",
};

export const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);
// On a Mac, Control and K remove the rest of a line that is being written.
const isOurs = (event: KeyboardEvent) =>
  isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;

const [isOpen, setOpen] = createSignal(false);

const SEEN = "akasha-seen";
/** Only addresses are kept in the browser, and never what a thing says. */
const [seen, setSeen] = createSignal(kept().split(" ").filter(Boolean));

function kept() {
  try {
    return localStorage.getItem(SEEN) ?? "";
  } catch {
    return "";
  }
}

function keep(seen: string[]) {
  setSeen(seen);
  try {
    localStorage.setItem(SEEN, seen.join(" "));
  } catch {
    // It holds until the page is closed.
  }
}

/** Whoever uses the browser next is not shown what was looked at. */
export function forgetSeen() {
  setSeen([]);
  try {
    localStorage.removeItem(SEEN);
  } catch {
    // Nothing was kept either.
  }
}

/** Opens the finder over the page. It has the shape of a field, as the links
 * that stand near it lead to pages. */
export const FindButton = () => (
  <button
    type="button"
    class="find"
    aria-haspopup="dialog"
    aria-keyshortcuts={isMac ? "Meta+K" : "Control+K"}
    onClick={() => setOpen(true)}
  >
    <Icon name="search" />
    <span>{t("Find", "探す")}</span>
    <kbd>{isMac ? "⌘K" : "Ctrl K"}</kbd>
  </button>
);

/** Goes on from where the person was before they pressed for it. */
export const pressNext = () =>
  nextAsk(last?.checkVisibility() ? last : undefined);

/** Steps from one heading of the report, or one line of a list, to the next. */
function step(by: number, which: string) {
  const all = [...document.querySelectorAll<HTMLElement>(which)].filter((one) =>
    one.checkVisibility(),
  );
  const seen = innerHeight / 3;
  // The page as a whole is no place in it.
  const at = document.activeElement?.closest("main *");
  const from = all.findLastIndex(
    (one) => !!at && (one.contains(at) || at.contains(one)),
  );
  const below = all.findIndex((one) => one.getBoundingClientRect().top > seen);
  // From nowhere, it goes to what stands around the upper part of the window.
  const near = by > 0 ? below : (below < 0 ? all.length : below) - 1;
  const next = all[from >= 0 ? from + by : near];
  next?.focus({ preventScroll: true });
  next?.scrollIntoView({ block: "center" });
}

const STEPS = "[data-step]";
/** Where in the page the person was last. A press on the button takes the focus
 * from there, and in some browsers leaves it nowhere. */
let last: Element | undefined;
const remember = ({ target }: FocusEvent) => {
  if (target instanceof Element && target.matches("main *")) last = target;
};
const waitsIn = (place: string) => [
  ...document.querySelectorAll<HTMLElement>(
    `${place} .ask[data-ask]:not(.settled)`,
  ),
];

/** To the next thing that waits for an answer, from wherever one reads. What
 * is urgent comes before the rest. The first follows the last. */
function nextAsk(from?: Element) {
  const urgent = waitsIn(".urgent");
  const all = urgent.length ? urgent : waitsIn("main");
  const at = document.activeElement?.closest("main *") ?? from;
  const next =
    all.find((one) =>
      at
        ? at.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING &&
          !at.contains(one)
        : one.getBoundingClientRect().top > 1,
    ) ?? all[0];
  next?.focus({ preventScroll: true });
  next?.scrollIntoView({ block: "start" });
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
  if (event.key === "j") step(1, STEPS);
  if (event.key === "k") step(-1, STEPS);
  if (event.key === "n" && isToday()) nextAsk();
  const turn = { "[": ".earlier-day", "]": ".later-day" }[event.key];
  const day = turn && document.querySelectorAll<HTMLElement>(turn);
  if (day) [...day].find((link) => link.checkVisibility())?.click();
}

const parts: Record<Part, string> = {
  tasks: t("Tasks", "仕事"),
  inbox: t("Arrived", "届いたもの"),
  journal: t("Runs", "実行"),
  sent: t("Sent", "送ったもの"),
};

const option = (at: number) => `found-${at}`;

/** Finds a page or a thing by its words, and goes there. */
export function Finder(props: { pages: Thing[] }) {
  const [words, setWords] = createSignal("");
  const [told, setTold] = createSignal<Findable>({});
  const [reads, setReads] = createSignal(0);
  const [missed, setMissed] = createSignal(0);
  const [at, setAt] = createSignal(0);
  const [part, setPart] = createSignal<Part>();
  const all = createMemo(() => [...props.pages, ...things(told())]);
  const isBare = () => !words().trim() && !part();
  const shelves = createMemo((): { name: string; things: Thing[] }[] => {
    if (!isBare())
      return [
        { name: t("Found", "結果"), things: search(words(), all(), part()) },
      ];
    const {
      waiting,
      waits,
      seen: last,
    } = offered(all(), seen(), location.pathname);
    return [
      {
        name: t(`Waits for you (${waiting})`, `待っているもの ${waiting}件`),
        // The name of the shelf says it already.
        things: waits.map((one) => ({ ...one, kind: "" })),
      },
      { name: t("Seen last", "最近見たもの"), things: last },
    ].filter(({ things }) => things.length);
  });
  /** How many wait, where not all of them are offered. */
  const restOfWaits = () => {
    const { waiting, waits } = offered(all(), [], "");
    return waiting > waits.length ? waiting : undefined;
  };
  const found = createMemo(() => shelves().flatMap(({ things }) => things));
  const many = createMemo(() => counts(words(), all()));
  const narrow = (to: Part | undefined) => {
    setPart(to);
    setAt(0);
  };
  createEffect(
    () => undefined,
    () => {
      document.addEventListener("keydown", press);
      document.addEventListener("focusin", remember);
      return () => {
        document.removeEventListener("keydown", press);
        document.removeEventListener("focusin", remember);
      };
    },
  );
  createEffect(
    () => page() && one() && location.pathname,
    (to) => {
      if (!to) return;
      keep(seenAfter(untrack(seen), to));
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
    narrow(undefined);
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
            <div class="finder-field">
              <Icon name="search" />
              <input
                // The dialog gives it the focus later than one begins to type.
                ref={(field) => queueMicrotask(() => field.focus())}
                type="text"
                role="combobox"
                aria-expanded="true"
                aria-controls="found"
                aria-activedescendant={
                  found().length ? option(at()) : undefined
                }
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
              <button
                type="button"
                class="finder-close"
                aria-label={t("Close", "閉じる")}
                onClick={close}
              >
                <Icon name="no" />
              </button>
            </div>
            <fieldset class="filter" aria-label={t("Which", "種類")}>
              <For each={[undefined, ...PARTS]}>
                {(one) => (
                  <button
                    type="button"
                    aria-pressed={part() === one ? "true" : "false"}
                    onClick={() => narrow(one)}
                  >
                    {one ? parts[one] : t("All", "すべて")}
                    <Show when={words().trim() ? one : undefined}>
                      {(one) => <small>{many()[one()]}</small>}
                    </Show>
                  </button>
                )}
              </For>
            </fieldset>
            <div id="found" role="listbox" aria-label={t("Found", "結果")}>
              <For each={shelves()} keyed={({ name }) => name}>
                {(shelf) => (
                  <fieldset aria-label={shelf().name}>
                    <Show when={isBare()}>
                      <p class="finder-of" aria-hidden="true">
                        {shelf().name}
                      </p>
                    </Show>
                    <For each={shelf().things} keyed={({ to }) => to}>
                      {(thing) => {
                        const n = () =>
                          found().findIndex(({ to }) => to === thing().to);
                        return (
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
                            <span class="clip">
                              {thing().name}
                              <Show when={around(words(), thing())}>
                                {(text) => <small>{text()}</small>}
                              </Show>
                            </span>
                            <small>
                              {thing().kind} {thing().number}
                              <Show when={thing().at}>
                                {(at) => <time>{time(at())}</time>}
                              </Show>
                            </small>
                          </a>
                        );
                      }}
                    </For>
                  </fieldset>
                )}
              </For>
            </div>
            <Show when={isBare() && restOfWaits()}>
              {(waiting) => (
                <a class="goes" href="/" onClick={close}>
                  {t(
                    `All ${waiting()} that wait for you`,
                    `待っているもの ${waiting()}件をすべて見る`,
                  )}
                </a>
              )}
            </Show>
            <Show when={part()}>
              {(part) => (
                <a class="goes" href={`/${part()}`} onClick={close}>
                  {t(
                    `The whole list: ${parts[part()]}`,
                    `「${parts[part()]}」の一覧を開く`,
                  )}
                </a>
              )}
            </Show>
            <p class="hint" role="status">
              <Show when={!found().length}>
                {reads()
                  ? t("Reading…", "読んでいます…")
                  : isBare()
                    ? t(
                        "Nothing waits for you.",
                        "待っているものはありません。",
                      )
                    : t("Nothing is found. ", "見つかりません。")}
              </Show>
              <Show
                when={!isBare() && !found().length && !reads() && !missed()}
              >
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
