import solid from "@solidjs/vite-plugin";
import { defineConfig } from "vite";

// `akasha` holds what comes out under these very names (build.rs).
export default defineConfig({
  plugins: [solid()],
  build: {
    modulePreload: false,
    cssCodeSplit: false,
    rolldownOptions: {
      output: {
        entryFileNames: "app.js",
        assetFileNames: "app[extname]",
        codeSplitting: false,
      },
    },
  },
});
