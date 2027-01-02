import { createSignal } from "solid-js";

// An answer leaves its trace where it was asked for. Akasha keeps what came of
// it in its own places. This is only what stands in the report until the
// person opens it anew.

export interface Trace {
  words: string;
  at: string;
}

const [traces, setTraces] = createSignal<Record<string, Trace[]>>({});

export const tracesOf = (ask: string) => traces()[ask] ?? [];

export const leaveTrace = (ask: string, words: string) =>
  setTraces((all) => ({
    ...all,
    [ask]: [...(all[ask] ?? []), { words, at: new Date().toISOString() }],
  }));

/** The address that the chat leads to, and where an answer came from. */
export const askPlace = (ask: string) => `ask-${ask}`;

/** Returns there unless the person went to something else meanwhile. */
export function returning(ask: string) {
  const from = document.activeElement;
  // Not every browser moves the focus to a button that is pressed, and then it
  // is still in the field where the person goes on writing.
  const isWriting = from?.matches("textarea, input, select") ?? false;
  return () =>
    requestAnimationFrame(() => {
      const now = document.activeElement;
      if (!now || now === document.body || (now === from && !isWriting))
        goTo(ask);
    });
}

/** What was pressed is gone, and the person goes on reading from here. */
export const returnTo = (ask: string) => requestAnimationFrame(() => goTo(ask));

function goTo(ask: string) {
  const place = document.getElementById(askPlace(ask));
  place?.focus({ preventScroll: true });
  place?.scrollIntoView({ block: "nearest" });
}
