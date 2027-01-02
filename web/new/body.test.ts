import { expect, test } from "bun:test";
import { isMarked } from "./body.ts";

test("only a text with marks in it is drawn", () => {
  for (const html of [
    "<p>At 14:00, please.</p>\n",
    "<p>One<br>\ntwo</p>\n<p>three</p>\n",
    "<p>1 &lt; 2</p>\n",
    "",
    null,
  ])
    expect(isMarked(html)).toBe(false);
  for (const html of [
    "<p><strong>Two</strong> boxes</p>\n",
    "<ul>\n<li>one</li>\n</ul>\n",
    '<p dir="auto">See <a href="https://example.com/">this</a></p>\n',
    "<pre><code>x</code></pre>\n",
  ])
    expect(isMarked(html)).toBe(true);
});
