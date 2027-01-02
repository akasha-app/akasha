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
  load(id) {
    // The letters of formulas are most of it. They are set in those the
    // browser has for MathML.
    if (/markdown\/.*\/embed\.css$/.test(id))
      return readFileSync(id, "utf8").replace(/@font-face\s*\{[^}]*\}/g, "");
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
  mode === "reader"
    ? frame(mode)
    : mergeConfig(app, {
        root: ROOT,
        build: { outDir: OUT, emptyOutDir: true },
      }),
);
