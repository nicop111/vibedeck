const call = (c, a = {}) => window.__TAURI_INTERNALS__.invoke(c, a);
const log = (text) => call("selftest", { action: "log", text: String(text) });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, f, seconds = 20) {
  for (let i = 0; i < seconds * 10; i++) {
    const v = await f();
    if (v) return v;
    await sleep(100);
  }
  throw new Error(`timeout: ${what}\nMessages: ${document.querySelector("[role=status]")?.innerText}\nDialog: ${[...document.querySelectorAll("dialog[open]")].map((d) => d.innerText).join("\n")}\nPage: ${document.querySelector("main")?.innerText.slice(0, 3000)}`);
}
const visible = (e) => e.getClientRects().length > 0;
const label = (e) => e.getAttribute("aria-label") || e.innerText.trim().replace(/\s+/g, " ");
const scope = () => [...document.querySelectorAll("dialog[open]")].at(-1) ?? document;
const find = (text, sel = "button") => [...scope().querySelectorAll(sel)].find((e) => visible(e) && !e.disabled && (text instanceof RegExp ? text.test(label(e)) : label(e) === text));
const click = async (text, sel) => (await until(`button ${text}`, () => find(text, sel))).click();
const has = (text) => until(`text ${text}`, () => document.body.innerText.includes(text), 60);
async function fill(name, value) {
  const el = await until(`field ${name}`, () => [...scope().querySelectorAll("label")].find((l) => l.innerText.trim().startsWith(name))?.querySelector("input,textarea,select"));
  el.value = value;
  el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
}
async function fillLabel(name, value) {
  const el = await until(`input ${name}`, () => scope().querySelector(`input[aria-label="${name}"]`));
  el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}
const screen = (text) => until(`terminal ${text}`, () => [...document.querySelectorAll(".xterm-rows")].some((r) => visible(r) && r.innerText.replaceAll("\u00a0", " ").replaceAll("\n", "").includes(text)));
const type = (id, data) => call("run_write", { id, data });
const main = (f) => f().then(() => log("DONE")).catch((e) => log(`ERROR ${e}`)).then(() => sleep(200)).then(() => call("quit"));
