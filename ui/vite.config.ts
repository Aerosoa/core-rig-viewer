import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Fixed file names, because the exe embeds them by name.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: "./",
  build: {
    outDir: process.env.CORE_DIST ?? "dist",
    emptyOutDir: true,
    target: "chrome120",
    modulePreload: false,
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 900,
    rollupOptions: {
      output: {
        entryFileNames: "app.js",
        chunkFileNames: "[name].js",
        assetFileNames: (a) => (a.names?.[0]?.endsWith(".css") ? "app.css" : a.names?.[0]?.endsWith(".woff2") ? "inter.woff2" : "[name][extname]"),
      },
    },
  },
});
