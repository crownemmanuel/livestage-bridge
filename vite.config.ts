import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const host = process.env.TAURI_DEV_HOST;

// Tauri serves the build; in development it loads the dev server on 1437 (LiveStage uses 1430, its test copies 1440).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1437, strictPort: true, host: host || false, watch: { ignored: ["**/src-tauri/**", "**/defaults/**"] } },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
