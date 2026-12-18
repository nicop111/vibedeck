main(async () => {
  const project = "@WORK@/projects/demo";
  await call("agent_save", { agent: { id: "fake", name: "Fake", command: "@WORK@/fake-agent", prompt: ["{prompt}"], session: [], resume: ["--resume"], custom: true, path: null } });

  await click("Settings");
  await click("Search again");
  await has("Fake");
  await click("New project");
  await fill("Name", "demo");
  await fill("What do you want to build?", "a demo");
  await fill("Create in", "@WORK@/projects");
  (await until("rust", () => [...document.querySelectorAll("label.check")].find((l) => l.innerText.trim() === "Rust"))).click();
  await click("Create project");
  await log("project created");

  await until("start dialog", () => document.querySelector("dialog[open] textarea")?.value.includes("a demo"));
  await fill("Agent", "fake");
  await click("Sketch");
  const c = await until("canvas", () => document.querySelector("canvas"));
  const r = c.getBoundingClientRect();
  c.setPointerCapture = () => {};
  for (const [t, x] of [["pointerdown", 20], ["pointermove", 200], ["pointerup", 200]])
    c.dispatchEvent(new PointerEvent(t, { bubbles: true, pointerId: 1, clientX: r.left + x, clientY: r.top + x }));
  await sleep(200);
  await click("Attach sketch");
  await until("thumbnail", () => document.querySelector("dialog[open] .thumb img"));
  await click("Start");
  await screen("sketch.png");
  await log("agent got prompt and sketch");
  const agent = (await call("activity")).runs.find((x) => x.kind === "agent");
  await type(agent.id, "hello\r");
  await screen("GOT hello");
  await log("input reaches the agent");

  await click("Build", "[role=tab]");
  await click(/^Build Build everything/);
  await has("build: finished (demo)");
  await log("build finished");

  await click("Terminal");
  const shell = await until("shell", async () => (await call("activity")).runs.find((x) => x.kind === "shell"));
  // Shell start-up files may ask something and swallow the first keys.
  await until("shell prompt", async () => {
    await type(shell.id, "echo REA''DY\r");
    await sleep(700);
    return [...document.querySelectorAll(".xterm-rows")].some((r) => visible(r) && r.innerText.includes("READY"));
  });
  await type(shell.id, "git add -A; git commit -q -m 'Build demo' && git log --oneline | wc -l; vibedeck link R1; printf 'SF:src/main.rs\\nDA:1,1\\nDA:2,0\\n' > lcov.info; printf '\\ndeploy:\\n    echo DEPLOYED\\n' >> justfile; echo LIN''KED\r");
  await screen("LINKED");
  const last = (await call("overview"))[0].last_commit.subject;
  if (last !== "Build demo") throw new Error(`commit failed: ${[...document.querySelectorAll(".xterm-rows")].filter(visible).map((r) => r.innerText).join("\n")}`);
  await click("Roadmap", "[role=tab]");
  await until("linked commit", async () => (await call("roadmap_view", { project })).milestones[0].items[0].commits.length === 1);
  await log("commit made through the hooks and linked");
  const state = async (id) => (await call("roadmap_view", { project })).milestones[0].items.find((i) => i.id === id);
  await type(shell.id, "@BIN@ add 'Second thing' --start; @BIN@ add 'Third thing'; @BIN@ add 'Fourth thing'; echo ADD''ED\r");
  await screen("ADDED");
  if ((await state("R2")).state !== "doing") throw new Error("item was not started");
  await until("run knows its item", async () => (await call("activity")).runs.find((x) => x.id === shell.id)?.items.join() === "R2");
  await has("Agent: running");
  await call("roadmap_edit", { project, edit: { op: "set", id: "R1", state: "done" } });
  for (const id of ["R3", "R4"])
    (await until(`${id} to select`, () => document.querySelector(`[aria-label="Select ${id}"]:not(:disabled)`))).click();
  await has("2 items selected");
  await click("Implement");
  await until("implement prompt", () => document.querySelector("dialog[open] textarea")?.value.includes("- R3: Third thing\n- R4: Fourth thing"));
  await fill("Agent", "fake");
  await click("Start");
  const worker = await until("agent with both items", async () => (await call("activity")).runs.find((x) => x.items.join() === "R3,R4"));
  await has("Queued");
  await call("run_stop", { id: worker.id });
  await until("item is free again", () => document.querySelector('[aria-label="Select R3"]:not(:disabled)'));
  await log("roadmap items added, started and sent to an agent together");
  await click("Edit R3");
  await fill("Title", "Better title");
  await fill("Description", "Line one\n\n- point");
  await click("Save");
  await until("edited item", async () => (({ title, notes }) => title === "Better title" && notes === "Line one\n\n- point")(await state("R3")));
  await until("edit dialog closed", () => !document.querySelector("dialog[open]"));
  await click("Delete R3");
  await has("Delete R3?");
  await click("Delete");
  await until("item deleted", async () => !(await state("R3")));
  await log("roadmap item edited and deleted");

  const { unlinked } = await call("roadmap_view", { project });
  await click("Link with an agent");
  await until("link prompt", () =>
    document.querySelector("dialog[open] textarea")?.value.includes(`- ${unlinked[0].short}: ${unlinked[0].subject}`),
  );
  await click("Cancel");
  await log("commits without an item offered to an agent");

  await click("History", "[role=tab]");
  await click("Add entry");
  await fill("Title", "Two things");
  for (const id of ["R1", "R2"])
    (await until(`choice ${id}`, () => [...document.querySelectorAll("dialog[open] label.check")].find((l) => l.innerText.includes(id)))).querySelector("input").click();
  await click("Add");
  const entry = await until("combined entry", async () => (await call("progress_list", { project })).find((e) => e.title === "Two things"));
  if ([...entry.items].sort().join() !== "R1,R2" || entry.commits.length !== 1 || !/ \d\d:\d\d$/.test(entry.date)) throw new Error(`wrong entry: ${JSON.stringify(entry)}`);
  await log("history entry for two items");
  await click("Git history");
  await click(/Build demo$/);
  await has("1 file changed");
  await has("Cargo.lock");
  await click("Two things");
  await until("entry of the commit", () => [...document.querySelectorAll("h3")].some((h) => h.innerText === "Two things"));
  await log("git history shown");

  await click("Tests", "[role=tab]");
  await has("50.0%");
  await click("src/main.rs");
  await has("1 line never ran in a test");
  document.querySelector("dialog[open] [aria-label=Close]").click();
  await log("coverage shown");

  await click("Releases", "[role=tab]");
  await click("Add target");
  await fill("Name", "Server");
  await until("deploy recipe", () => [...document.querySelectorAll("dialog[open] option")].some((o) => o.value === "deploy"));
  await fill("Command that deploys", "deploy");
  await click("Save");
  await click("Deploy");
  await click("Deploy", "dialog button");
  await has("Deploy to Server: finished");
  await has("Up to date");
  await click("Create tag only");
  await click("Create tag");
  await until("tag", async () => (await call("release_list", { project, online: false })).length === 1);
  await log("deployed and tagged");

  await click("Disk", "[role=tab]");
  await click("Clean build artifacts");
  await click(/^Delete /);
  await has("is still running in this project");
  await log("clean refused while an agent runs");
  await call("run_stop", { id: agent.id });
  await call("run_stop", { id: shell.id });
  await until("stopped", async () => !(await call("activity")).runs.length);
  await click("Clean build artifacts");
  await click(/^Delete /);
  await until("target deleted", async () => !(await call("disk_usage", { project })).artifacts.length);
  await log("cleaned");

  await click("Notes", "[role=tab]");
  await click("New note");
  await click("Create");
  const area = await until("editor", () => document.querySelector(".editor textarea"));
  area.value = "private words";
  area.dispatchEvent(new Event("input", { bubbles: true }));
  await until("note saved", async () => (await call("note_list", { project }))[0]?.preview === "private words");
  await log("note saved");

  await click("Instructions", "[role=tab]");
  const rule = await until("instruction field", () => document.querySelector('[aria-label="New instruction"]'));
  rule.value = "Ask before adding a dependency.";
  rule.dispatchEvent(new Event("input", { bubbles: true }));
  await click("Add");
  await until("instruction saved", async () =>
    (await call("instructions", { project })).text.includes("\n- Ask before adding a dependency.\n"),
  );
  await log("instruction saved in AGENTS.md");

  await click("Secrets", "[role=tab]");
  await click("Scan entire history");
  await has("Nothing found");
  await log("history scanned");
  const finding = { id: "vd-1", kind: "secret", rule: "r", place: "file", value: "a…b", file: "x.txt", line: 1, commit: "abc1234", date: "", count: 1, fingerprint: "f" };
  const fix = await call("secrets_fix", { findings: [finding] });
  if (!fix.includes("`vd-1`: `a…b`") || !fix.includes("`x.txt`, line 1")) throw new Error(`wrong prompt: ${fix}`);
  await log("prompt for fixing findings");

  await click("Import projects");
  await fillLabel("Folder", "@WORK@/old");
  await click("Search");
  await click("Add 1 project");
  await has("docs/PLAN.md");
  await click(/^Write \d+ files$/);
  await until("migration prompt", () =>
    document.querySelector("dialog[open] textarea")?.value.includes("`docs/PLAN.md` (plan or roadmap, not in git)"),
  );
  await fill("Agent", "fake");
  await click("Start");
  await until("migration agent", async () =>
    (await call("activity")).runs.some((x) => x.project.endsWith("/old/legacy") && x.kind === "agent"),
  );
  await log("existing project imported and migration started");

  const legacy = (await call("overview")).find((p) => p.name === "legacy").path;
  await click("Overview");
  await click("Remove legacy from vibedeck");
  await has("These are still running and will be stopped");
  await click("Remove");
  await until("project removed", async () => !(await call("overview")).some((p) => p.path === legacy));
  await has("legacy was removed");
  await until("its agent stopped", async () => !Object.keys((await call("activity")).running).length);
  const sessions = async () => (await call("runs", { project: "", kind: "agent" })).filter((r) => r.project === legacy);
  if ((await sessions()).length) throw new Error("sessions of the removed project are still listed");
  // Works only if the folder is still there.
  await call("project_add", { paths: [legacy] });
  if (!(await sessions()).length) throw new Error("sessions are not back");
  await log("project removed and added again");

  await call("run_resume", { id: agent.id });
  await call("selftest", { action: "close", text: "" });
  await has("Stop everything and quit?");
  await log("close warning shown");
});
