// The frame of a text tells its height some time after the page is there, and
// what stands below it moves then. A press that was meant for one button must
// not land on the one that took its place, which may send something in the
// person's name. So a press of the pointer below such a frame is dropped for a
// moment after it moved. One before that lands on what the person saw there.
//
// Nothing is made inert or disabled for it: that would take the focus and the
// look away. The keyboard presses what has the focus, wherever that stands.

/** How long a hand that set out before things moved may still come down. */
export const REST = 400;
/** One frame drops presses for no more than `most` within `span`, whatever it
 * does, and all of them together as well, so that no question is ever without
 * an answer. */
const EACH = { most: 1_000, span: 2_000 };
const ALL = { most: 2_000, span: 4_000 };

function budget({ most, span }: typeof EACH) {
  let spent: { from: number; to: number }[] = [];
  return {
    left(now: number) {
      spent = spent.filter(({ to }) => to > now - span);
      let sum = 0;
      let until = now - span;
      for (const { from, to } of spent) {
        const end = Math.min(to, now);
        sum += Math.max(0, end - Math.max(from, until));
        until = Math.max(until, end);
      }
      return Math.max(0, most - sum);
    },
    spend(from: number, to: number) {
      spent.push({ from, to });
    },
  };
}

/** What all frames of a page may hold together. */
export const together = () => budget(ALL);

/** When presses are dropped on behalf of one frame. */
export function holding(all = together()) {
  const own = budget(EACH);
  let held = { from: 0, to: 0 };
  return {
    moved(now: number) {
      const to = now + Math.min(REST, own.left(now), all.left(now));
      held = { from: now, to };
      own.spend(now, to);
      all.spend(now, to);
    },
    isHeld: (now: number) => held.from <= now && now < held.to,
  };
}

const PRESSED =
  "button, a, summary, label, select, input:is([type=radio], [type=checkbox])";
const page = together();
const frames = new Map<Element, ReturnType<typeof holding>>();

const pressedOf = (event: Event) =>
  event.target instanceof Element ? event.target.closest(PRESSED) : null;

/** What is fixed to the window stays where it is when a text grows. */
function fixedAround(of: Element): Element | undefined {
  for (let at: Element | null = of; at; at = at.parentElement)
    if (getComputedStyle(at).position === "fixed") return at;
}

function isBelow(one: Element, frame: Element) {
  if (!(frame.compareDocumentPosition(one) & Node.DOCUMENT_POSITION_FOLLOWING))
    return false;
  const { height, bottom } = frame.getBoundingClientRect();
  // One in a part that is folded moves nothing.
  if (!height || one.getBoundingClientRect().top < bottom) return false;
  const fixed = fixedAround(one);
  return !fixed || fixed.contains(frame);
}

const isHeld = (one: Element) =>
  [...frames].some(
    ([frame, hold]) => hold.isHeld(performance.now()) && isBelow(one, frame),
  );

/** So long, what comes in the place of something settled takes no press: a
 * second one was meant for what stood there before. */
const PAUSE = 500;
/** Around what is asked. */
const ASKED = "[data-asks]";
let pausedUntil = 0;
export const isPaused = () => performance.now() < pausedUntil;
/** Lets no press land on what is asked, be it of the keyboard. */
export function pause() {
  listen();
  pausedUntil = performance.now() + PAUSE;
}

let down: { on: Element | null; isDropped: boolean } | undefined;

function drop(event: Event) {
  event.stopImmediatePropagation();
  // The press of a finger that goes on to scroll is left alone.
  if (event.type !== "pointerdown") event.preventDefault();
}

function heard(event: Event) {
  const on = pressedOf(event);
  if (on?.closest(ASKED) && isPaused()) {
    down = undefined;
    drop(event);
    return;
  }
  if (event.type === "pointerdown") {
    down = { on, isDropped: !!on && isHeld(on) };
    if (down.isDropped) drop(event);
    return;
  }
  // The keyboard and what reads the page aloud press without a pointer.
  if (!down || (event.type === "click" && !(event as MouseEvent).detail))
    return;
  const { isDropped, on: meant } = down;
  if (event.type === "click") {
    down = undefined;
    // A finger can come down on one and go up from another.
    if (isDropped || (on && on !== meant && isHeld(on))) drop(event);
  } else if (isDropped) drop(event);
}

let isListening = false;
function listen() {
  if (isListening) return;
  isListening = true;
  for (const type of ["pointerdown", "mousedown", "pointerup", "click"])
    addEventListener(type, heard, true);
}

/** Lets no press land below `frame` just after it moved what stands there. */
export function keepStill(frame: Element) {
  listen();
  const hold = holding(page);
  frames.set(frame, hold);
  return {
    /** Runs what may change the height of the frame. */
    change(by: () => void) {
      const before = frame.getBoundingClientRect().height;
      by();
      if (frame.getBoundingClientRect().height !== before)
        hold.moved(performance.now());
    },
    /** Something else came to stand below the frame. */
    moved: () => hold.moved(performance.now()),
    end: () => frames.delete(frame),
  };
}
