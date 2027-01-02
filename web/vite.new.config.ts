import { copyFileSync } from "node:fs";
import { join } from "node:path";
import { defineConfig, mergeConfig, type Plugin, type UserConfig } from "vite";
import app from "./vite.config.ts";

const ROOT = join(import.meta.dirname, "new");
const OUT = join(import.meta.dirname, "dist-new");

/** A frame is a document of its own, which no build of the page knows of. */
const document = (name: string): Plugin => ({
  name: "akasha-frame-document",
  writeBundle() {
    const page = `${name}.html`;
    copyFileSync(join(ROOT, "frame", page), join(OUT, "frame", page));
  },
});

const frame = (name: string): UserConfig => ({
  root: ROOT,
  plugins: [document(name)],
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
