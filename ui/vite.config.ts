import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: Number(process.env.PORT ?? 5273), strictPort: true },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  // Desktop app: assets load from disk, chunk size is irrelevant.
  build: { target: "es2022", chunkSizeWarningLimit: 4096 },
});
