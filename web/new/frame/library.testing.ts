import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import type { Draws, Sets } from "./figures.ts";

const arto = (name: string) =>
  Bun.fileURLToPath(import.meta.resolve(`@arto-app/markdown/${name}`));

/** The very file a frame loads, which hands what it holds to the page. */
function provided(): Draws {
  let given: Draws | undefined;
  const page = {
    provideMermaid: (library: Draws) => {
      given = library;
    },
  };
  new Function(
    "ArtoRenderer",
    "window",
    readFileSync(arto("bundles/page-mermaid.iife.js"), "utf8"),
  )(page, { ArtoRenderer: page });
  if (!given) throw new Error("Nothing was handed over.");
  return given;
}

export const pele = provided();
/** The file with this one needs a browser for what else is in it. */
export const katex: Sets = createRequire(arto("i18n"))("katex");
