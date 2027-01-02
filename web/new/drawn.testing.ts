import { readFileSync } from "node:fs";
import * as arto from "@arto-app/markdown/wasm";
import { PLAIN } from "./frame/markdown.ts";

arto.initSync({
  module: readFileSync(
    Bun.fileURLToPath(
      import.meta.resolve("@arto-app/markdown/wasm/arto_markdown_wasm_bg.wasm"),
    ),
  ),
});

/** What a text becomes as `src/markdown.rs` draws it. */
export const html = (text: string) => arto.render(text, "/text.md", PLAIN).html;
