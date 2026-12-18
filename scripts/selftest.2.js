main(async () => {
  await click(/^Agents/);
  await has("Plan the project");
  // Part 1 also left a session of the imported project in the list.
  const row = (text) =>
    until(`${text} in the first session`, () =>
      [...document.querySelectorAll("tr")]
        .find((r) => r.innerText.includes("Plan the project"))
        ?.querySelectorAll("button")
        .values()
        .find((b) => label(b) === text),
    );
  (await row("Resume")).click();
  await screen("ARGS --resume");
  await log("session resumed after restart");
  (await row("Repeat")).click();
  await until("same prompt", () => document.querySelector("dialog[open] textarea")?.value.includes("a demo"));
  await click("Start");
  await until("two agents", async () => (await call("activity")).runs.length === 2);
  await log("session repeated");
});
