#!/usr/bin/env node
// Screenshots of every view with made-up data, light and dark, into ui/.screenshots/.
// Fails on any error in the browser console.
import { mkdirSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";
import { chromium } from "playwright";

const ui = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(ui, ".screenshots");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
process.env.VITE_MOCK = "1";
const server = await createServer({ root: ui, server: { port: 5280 }, logLevel: "error" });
await server.listen();
const browser = await chromium.launch();
const errors = [];

async function tour(scheme) {
  const page = await browser.newPage({ viewport: { width: 1360, height: 860 }, colorScheme: scheme });
  page.on("pageerror", (e) => errors.push(`${scheme}: ${e}`));
  page.on("console", (m) => m.type() === "error" && errors.push(`${scheme}: ${m.text()}`));
  const shot = async (name) => {
    await page.waitForLoadState("networkidle");
    const wide = await page.evaluate(
      () => document.querySelector("main").scrollWidth > document.querySelector("main").clientWidth + 1,
    );
    if (wide) errors.push(`${scheme}: ${name} scrolls sideways`);
    await page.screenshot({ path: join(out, `${name}-${scheme}.png`) });
  };
  const nav = (name) => page.getByRole("navigation").getByRole("button", { name }).click();
  const tab = (name) => page.getByRole("tab", { name, exact: true }).click();
  await page.goto("http://localhost:5280");
  await page.getByText("Local weather sensor").waitFor();
  await shot("overview");
  await page.getByRole("button", { name: "Remove weather-station from vibedeck" }).click();
  await page.getByText("will be stopped").waitFor();
  await shot("project-remove");
  await page.keyboard.press("Escape");
  await nav("Disk usage");
  await page.getByText("in total").waitFor();
  await shot("disk");
  await page.getByRole("button", { name: "Clean all projects" }).click();
  await shot("clean");
  await page.keyboard.press("Escape");
  await nav("Settings");
  await shot("settings");
  await nav("Import projects");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await page.getByText("Already added").waitFor();
  await shot("import");
  await nav("New project");
  await shot("new");
  await nav("weather-station");
  await page.getByRole("button", { name: /R5 Show/ }).click();
  await shot("roadmap");
  await page.getByRole("button", { name: "Edit R5" }).click();
  await shot("roadmap-edit");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Delete R6" }).click();
  await shot("roadmap-delete");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Select unfinished" }).click();
  await page.getByText("2 items selected").waitFor();
  await shot("roadmap-select");
  await page.getByRole("button", { name: "Implement", exact: true }).last().click();
  await page.getByLabel("First prompt").waitFor();
  await shot("implement");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Clear" }).click();
  await page.getByRole("button", { name: "Link with an agent" }).scrollIntoViewIfNeeded();
  await shot("roadmap-unlinked");
  await page.getByRole("button", { name: "Link with an agent" }).click();
  await page.getByLabel("First prompt").waitFor();
  await shot("link-commits");
  await page.keyboard.press("Escape");
  await tab("Build");
  await page.getByText("weather-station_0.3.0").waitFor();
  await shot("build");
  await tab("Instructions");
  await page.getByText("Ask before adding a dependency.").first().waitFor();
  await shot("instructions");
  await tab("Tests");
  await page.getByText("81.7%").waitFor();
  await shot("tests");
  await page.getByRole("button", { name: /client.rs/ }).click();
  await page.getByText("TooManyRequests").waitFor();
  await shot("coverage");
  await page.keyboard.press("Escape");
  await tab("Releases");
  await page.getByText("Raspberry Pi").waitFor();
  await page.getByText("v0.1.0").waitFor();
  await shot("releases");
  await tab("History");
  await page.locator("figure img").first().waitFor();
  await shot("history");
  await page.getByRole("button", { name: "Git history" }).click();
  await page.getByRole("button", { name: /Draw wind direction/ }).click();
  await page.getByText("3 files changed").waitFor();
  await shot("git-history");
  await page.getByRole("button", { name: "Forecast chart with wind direction" }).click();
  await page.locator("figure img").first().waitFor();
  await page.getByRole("button", { name: "Add entry" }).click();
  await page.getByLabel("Title").fill("Forecast chart");
  await page.getByRole("checkbox", { name: /R4/ }).check();
  await page.getByRole("checkbox", { name: /R5/ }).check();
  await page.getByRole("checkbox", { name: /Update dependencies/ }).check();
  await shot("history-add");
  await page.keyboard.press("Escape");
  await page.getByRole("checkbox").nth(0).check();
  await page.getByRole("checkbox").nth(1).check();
  await page.getByRole("button", { name: "Compare marked" }).click();
  await page.locator("dialog .over img").waitFor();
  await shot("compare");
  await page.keyboard.press("Escape");
  await tab("Notes");
  await page.getByText("Which sensor").waitFor();
  await page.locator(".thumb img").waitFor();
  await shot("notes");
  await tab("Secrets");
  await page.getByRole("button", { name: "Scan entire history" }).click();
  await page.getByText("3 findings").waitFor();
  await shot("secrets");
  await page.getByRole("button", { name: "Fix with an agent" }).click();
  await page.getByLabel("First prompt").waitFor();
  await shot("fix-secrets");
  await page.keyboard.press("Escape");
  await tab("Disk");
  await page.getByText("ui/node_modules").waitFor();
  await shot("project-disk");
  await nav("recipe-box");
  await page.getByRole("tab", { name: /Setup/ }).click();
  await page.getByRole("button", { name: /justfile/ }).click();
  await page.getByRole("button", { name: /Write 4/ }).scrollIntoViewIfNeeded();
  await shot("setup");
  await nav("Start agent");
  await page.getByLabel("First prompt").fill("Show the forecast as a chart, like in my sketch.");
  await page.getByRole("button", { name: "Sketch" }).click();
  const box = await page.locator("canvas").boundingBox();
  for (const [tool, a, b] of [
    ["Box", [80, 60], [520, 330]],
    ["Arrow", [600, 120], [530, 180]],
    ["Pen", [110, 280], [480, 120]],
  ]) {
    await page.getByRole("button", { name: tool, exact: true }).click();
    await page.mouse.move(box.x + a[0], box.y + a[1]);
    await page.mouse.down();
    await page.mouse.move(box.x + b[0], box.y + b[1], { steps: 12 });
    await page.mouse.up();
  }
  await page.getByRole("button", { name: "Text", exact: true }).click();
  await page.mouse.click(box.x + 610, box.y + 90);
  await page.keyboard.type("wind arrows here");
  await page.keyboard.press("Enter");
  await shot("sketch");
  await page.getByRole("button", { name: "Attach sketch" }).click();
  await page.getByText("sketch.png").waitFor();
  await shot("start-agent");
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await nav("Agents");
  await page.locator(".xterm-rows").waitFor();
  await shot("agents");
  await page.close();
}

try {
  await Promise.all([tour("light"), tour("dark")]);
} finally {
  await browser.close();
  await server.close();
}
if (errors.length) {
  console.error([...new Set(errors)].join("\n"));
  process.exit(1);
}
console.log(`screenshots are in ${out}`);
