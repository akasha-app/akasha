import { copyFileSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { defineConfig, mergeConfig, type Plugin, type UserConfig } from "vite";
import app from "./vite.config.ts";

const ROOT = join(import.meta.dirname, "new");
const OUT = join(import.meta.dirname, "dist-new");

const { resolve } = createRequire(import.meta.url);
const arto = (name: string) => resolve(`@arto-app/markdown/bundles/${name}`);

/** What draws a text, by the name it is served under. What only few texts need
 * is loaded by those. */
const LIBRARIES = {
  "embed.iife.js": "arto.js",
  "page-hljs-common.iife.js": "hljs-common.js",
  "page-mermaid.iife.js": "mermaid.js",
  "page-math.iife.js": "math.js",
};

/** A frame is a document of its own, which no build of the page knows of. */
const parts = (name: string): Plugin => ({
  name: "akasha-frame-parts",
  enforce: "pre",
  // A bundle would carry each in itself as an address of its own, which the
  // policy of a frame refuses.
  resolveId(id, by) {
    const reads = join(ROOT, "frame", "markdown.ts");
    if (id === "@arto-app/markdown/wasm" && by !== reads) return reads;
    const from = /@arto-app\/markdown\/bundles\/(.*)\?url$/.exec(id)?.[1];
    return from && `\0akasha-library:${from}`;
  },
  load(id) {
    const from = /^\0akasha-library:(.*)/.exec(id)?.[1];
    if (from) {
      const as = new Map(Object.entries(LIBRARIES)).get(from) ?? "none.js";
      return `export default ${JSON.stringify(`/frame/${as}`)}`;
    }
    // The letters of formulas are most of it. They are set in those the
    // browser has for MathML.
    if (/markdown\/.*\/embed\.css(\?|$)/.test(id))
      return readFileSync(arto("embed.css"), "utf8").replace(
        /@font-face\s*\{[^}]*\}/g,
        "",
      );
  },
  transform(code, id) {
    // The chat hands over the program itself, which would be there twice.
    if (id.endsWith("/arto_markdown_wasm.js"))
      return code.replace(/new URL\('[^']*\.wasm', import\.meta\.url\)/, '""');
  },
  writeBundle() {
    for (const [from, to] of Object.entries(LIBRARIES))
      copyFileSync(arto(from), join(OUT, "frame", to));
    const page = `${name}.html`;
    copyFileSync(join(ROOT, "frame", page), join(OUT, "frame", page));
  },
});

const frame = (name: string): UserConfig => ({
  root: ROOT,
  plugins: [parts(name)],
  build: {
    outDir: join(OUT, "frame"),
    emptyOutDir: false,
    cssCodeSplit: false,
    lib: {
      entry: join(ROOT, "frame", `${name}.ts`),
      formats: ["iife"],
      name: "AkashaFrame",
      fileName: () => `${name}.js`,
      cssFileName: name,
    },
  },
});

// `akasha` holds what comes out under these very names (build.rs).
export default defineConfig(({ mode }) =>
  mode === "reader" || mode === "chat"
    ? frame(mode)
    : mergeConfig(app, {
        root: ROOT,
        build: { outDir: OUT, emptyOutDir: true },
      }),
);
