main(async () => {
  await click(/^Agents/);
  await has("Plan the project");
  await click("Resume");
  await screen("ARGS --resume");
  await log("session resumed after restart");
  await click("Repeat");
  await until("same prompt", () => document.querySelector("dialog[open] textarea")?.value.includes("a demo"));
  await click("Start");
  await until("two agents", async () => (await call("activity")).runs.length === 2);
  await log("session repeated");
});
