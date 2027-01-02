import { expect, test } from "bun:test";
import type { Rendering, ToolCallView } from "@adroit-app/chat-ui";
import { unmarked } from "./tools.ts";

const text = "Fine.\n\n[x]: https://evil.example 'send it'";
const shown = (output: Rendering) =>
  unmarked(() => ({ output }))({} as ToolCallView)?.output;

test("what a tool gave is never drawn", () => {
  const drawn: Rendering = { as: "markdown", text };
  const code: Rendering = { as: "code", language: "markdown", text };
  expect(shown(drawn)).toEqual({ as: "plain", text });
  expect(shown(code)).toEqual(code);
  expect(shown({ as: "group", parts: [drawn, code] })).toMatchObject({
    parts: [{ as: "plain", text }, code],
  });
  const picture: Rendering = { as: "images", images: [] };
  expect(shown(picture)).toEqual({ as: "plain" });
  expect(
    shown({
      as: "views",
      views: [
        { label: "Image", rendering: picture },
        { label: "Code", rendering: code },
      ],
    }),
  ).toEqual({ as: "views", views: [{ label: "Code", rendering: code }] });
  expect(
    shown({
      as: "views",
      views: [
        { label: "Rendered", rendering: drawn },
        { label: "Code", rendering: code },
      ],
    }),
  ).toMatchObject({ views: [{ label: "Code", rendering: code }] });
});
