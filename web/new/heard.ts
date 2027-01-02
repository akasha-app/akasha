import type { FrameSays } from "./frame/protocol.ts";

// All that a page hears from the frame of a text that others wrote. None of it
// carries their words, and each can do one thing:
//
//   ready    the frame is handed the text it is to show
//   height   its own box becomes that tall, within bounds
//
// Whoever adds to it lets a stranger's text reach further into the page. Ask
// the person who keeps the project first.

const SHAPES: Record<FrameSays["says"], Record<string, "number">> = {
  ready: {},
  height: { height: "number" },
};

/** What was said, when it has the very shape of one of those above. */
export function heardAs(said: unknown): FrameSays | undefined {
  if (typeof said !== "object" || said === null) return;
  const { says, ...rest } = said as Record<string, unknown>;
  if (typeof says !== "string" || !Object.hasOwn(SHAPES, says)) return;
  const shape = SHAPES[says as FrameSays["says"]];
  if (Object.keys(rest).length !== Object.keys(shape).length) return;
  for (const [name, kind] of Object.entries(shape))
    if (!Object.hasOwn(rest, name) || typeof rest[name] !== kind) return;
  return said as FrameSays;
}
