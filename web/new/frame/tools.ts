import type { Rendering, ToolRenderer } from "@adroit-app/chat-ui";

/** What the chat makes of a text beside showing it. A picture comes with buttons
 * of its own. */
const isMade = ({ as }: Rendering) => as === "markdown" || as === "images";

function asWritten(one: Rendering): Rendering {
  switch (one.as) {
    case "images":
      return { as: "plain" };
    case "markdown":
      return { as: "plain", text: one.text };
    case "group":
      return { ...one, parts: one.parts.map(asWritten) };
    case "views": {
      // The chat offers the source beside what it draws of it.
      const others = one.views.filter(({ rendering }) => !isMade(rendering));
      const views = (others.length ? others : one.views).map((view) => ({
        ...view,
        rendering: asWritten(view.rendering),
      }));
      return { ...one, views };
    }
    default:
      return one;
  }
}

/** Shows what a tool was given and gave as it was written. The page looks only
 * at what was said for what drawing would hide. */
export const unmarked =
  (by: ToolRenderer): ToolRenderer =>
  (view) => {
    const drawn = by(view);
    return (
      drawn && {
        ...drawn,
        ...(drawn.input && { input: asWritten(drawn.input) }),
        ...(drawn.output && { output: asWritten(drawn.output) }),
      }
    );
  };
