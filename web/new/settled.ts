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

/** So long what was answered may still stand there, until it is read anew. */
const GOES = 5000;

/** Goes there, or where `to` leads, unless the person went to something else
 * meanwhile. */
export function returning(ask: string, to = () => goTo(ask)) {
  const from = document.activeElement;
  // A press does not move the focus in every browser, and the keys answer from
  // a field. The person may go on in it, as long as it is there.
  const isInField = from?.matches("textarea, input, select") ?? false;
  return () => {
    const until = performance.now() + GOES;
    const look = () => {
      const now = document.activeElement;
      if (!now || now === document.body || (now === from && !isInField)) to();
      else if (now === from && performance.now() < until)
        requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  };
}

/** What was pressed is gone, and the person goes on reading from here. */
export const returnTo = (ask: string) => requestAnimationFrame(() => goTo(ask));

function goTo(ask: string) {
  // The report of today stays in the page while another shows the same.
  const all = document.querySelectorAll<HTMLElement>(
    `[data-ask="${CSS.escape(ask)}"]`,
  );
  const place = [...all].find((one) => one.checkVisibility());
  place?.focus({ preventScroll: true });
  place?.scrollIntoView({ block: "nearest" });
}
