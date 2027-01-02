import type { FrameSays } from "./frame/protocol.ts";

// All that a page hears from the frame of a text that others wrote. None of it
// carries their words, and each can do one thing:
//
//   ready    the frame is handed the text it is to show
//   height   its own box becomes that tall, within bounds
//   open     opens a new tab at an https address that was just pressed, which
//            stands beside the words that lead there; or goes to a document of
//            Archive that was just pressed. That is named as
//            `archive:<reference>`, and the page makes the address itself, only
//            of a reference that it found in that same text, while no dialog is
//            open
//   enlarge  one figure of the same text opens in a frame as closed off as
//            this one, in a dialog the page draws, after a press, while no
//            other dialog is open, and only so often
//   close    the dialog of that figure closes, and no other
//   heading  the page goes to that height of the text, kept within its frame.
//            It is heard once for each time the person chose a heading, of the
//            frame that was asked, by the number of that question, and soon,
//            while no dialog is open
//
// Whoever adds to it lets a stranger's text reach further into the page. Ask
// the person who keeps the project first.

type Kind = "number" | "integer" | "string";
const SHAPES: Record<FrameSays["says"], Record<string, Kind>> = {
  ready: {},
  height: { height: "number" },
  open: { to: "string" },
  enlarge: { figure: "number" },
  close: {},
  heading: { asked: "integer", top: "integer" },
};

/** What was said, when it has the very shape of one of those above. */
export function heardAs(said: unknown): FrameSays | undefined {
  if (typeof said !== "object" || said === null) return;
  const { says, ...rest } = said as Record<string, unknown>;
  if (typeof says !== "string" || !Object.hasOwn(SHAPES, says)) return;
  const shape = SHAPES[says as FrameSays["says"]];
  if (Object.keys(rest).length !== Object.keys(shape).length) return;
  for (const [name, kind] of Object.entries(shape)) {
    const value = Object.hasOwn(rest, name) ? rest[name] : undefined;
    if (kind === "integer") {
      if (!Number.isSafeInteger(value)) return;
    } else if (typeof value !== kind) return;
    else if (kind === "number" && !Number.isFinite(value)) return;
  }
  return said as FrameSays;
}

/** Whether a text with so many figures has one of this number. */
export const isOneOf = (figure: number, figures: number) =>
  Number.isInteger(figure) && figure >= 0 && figure < figures;

/** How many figures may open within `WITHIN`, and how long none does after. One
 * who looks at each for two seconds does not come to it. */
export const MOST = 5;
export const WITHIN = 10_000;

/** Keeps a frame that is no longer ours from opening a figure anew each time
 * the person closes it: the press that closes one counts as a press, too. */
export function pacing() {
  let opened: number[] = [];
  let heldUntil = 0;
  return {
    /** Whether one more may open now. */
    take(now: number): boolean {
      if (now < heldUntil) return false;
      opened = opened.filter((at) => now - at < WITHIN);
      if (opened.length >= MOST) {
        heldUntil = now + WITHIN;
        opened = [];
        return false;
      }
      opened.push(now);
      return true;
    },
  };
}

/** How long a frame may take to say where a heading stands. */
export const SOON = 2_000;

/** Holds the one question that is open. */
export function asking() {
  let last = 0;
  let open: number | undefined;
  return {
    /** The number that the answer has to name. */
    ask(now: number): number {
      open = now;
      last += 1;
      return last;
    },
    /** Lets no answer come any more. */
    drop() {
      open = undefined;
    },
    /** Whether this answers what was asked. */
    take(asked: number, now: number): boolean {
      if (open === undefined || asked !== last || now - open > SOON)
        return false;
      open = undefined;
      return true;
    },
  };
}
