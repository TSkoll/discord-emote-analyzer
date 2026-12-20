import { fileURLToPath, URL } from "node:url";
import react from "@vitejs/plugin-react";
import { visualizer } from "rollup-plugin-visualizer";
import { defineConfig } from "vite";

// https://vite.dev/config/
export default defineConfig({
  plugins: [
    react(),
    // Emit an interactive treemap plus machine-readable stats for every production build.
    // CI uploads frontend/bundle-analysis/ as a build artifact.
    visualizer({
      filename: fileURLToPath(new URL("./bundle-analysis/index.html", import.meta.url)),
      template: "treemap",
      gzipSize: true,
      brotliSize: true,
      title: "Discord Emote Analyzer bundle analysis",
    }),
    visualizer({
      filename: fileURLToPath(new URL("./bundle-analysis/stats.json", import.meta.url)),
      template: "raw-data",
      gzipSize: true,
      brotliSize: true,
    }),
  ],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  server: {
    port: 5173,
    proxy: {
      // Forward API calls to the Rust/Axum backend during development.
      // changeOrigin stays false so the backend sees the browser's Host
      // (keeps OAuth redirect/cookie behaviour consistent with production).
      "/api": {
        target: "http://127.0.0.1:3000",
        changeOrigin: false,
      },
    },
  },
});
