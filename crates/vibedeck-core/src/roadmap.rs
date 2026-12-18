//! `ROADMAP.md`: parsing and line-based editing that leaves all other text untouched.
//!
//! ```text
//! ## M1: First release (target: 2027-01-31)
//! - [x] R1: Import projects (commits: abc1234, def5678)
//! - [~] R2: Build button
//! - [ ] R3: Disk overview
//! ```

use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{cmd, git};

pub const FILE: &str = "ROADMAP.md";
/// The rule in AGENTS.md that makes agents keep the roadmap current.
pub const RULE: &str = include_str!("../../../templates/roadmap-rule.md");
const IMPLEMENT: &str = include_str!("../../../templates/implement-prompt.md");
const LINK: &str = include_str!("../../../templates/link-prompt.md");

/// What the section with vibedeck's rules in AGENTS.md was called at first.
pub const OLD_HEADING: &str = "## Working with vibedeck";

/// Whether a project's AGENTS.md already has the current rules, in whatever wording.
/// Add a marker for each new rule, otherwise older projects are not offered it.
pub fn has_rule(agents: &str) -> bool {
    ["vibedeck start", "- **Commit often:**", "- **Rewriting history:**"].iter().all(|m| agents.contains(m))
        // The old name of the rule below.
        && !agents.contains("- **Document progress:**")
        // Only projects that document their history have this rule.
        && (!agents.contains("- **Document history:**") || ["`Date: ", "-<HHMM>-", "`Roadmap: R1, R2`"].iter().all(|m| agents.contains(m)))
        && !agents.contains(OLD_HEADING)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Open,
    Doing,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// Missing for hand-written checkboxes until ids are assigned.
    pub id: Option<String>,
    pub title: String,
    pub state: State,
    pub commits: Vec<String>,
    pub depth: usize,
    /// Indented text below the item, without the indentation.
    pub notes: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Milestone {
    pub title: String,
    pub target: Option<String>,
    pub items: Vec<Item>,
    pub line: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Roadmap {
    pub milestones: Vec<Milestone>,
    /// Ids of deleted items, which must not be used again.
    pub deleted: Vec<String>,
}

static HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^##\s+(.+?)(?:\s+\(target:\s*(\d{4}-\d{2}-\d{2})\))?\s*$").unwrap());
static ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(\s*)([-*+]) \[([ xX~])\] (?:(R\d+): )?(.*?)(?:\s+\(commits: ([0-9a-f]{7,40}(?:, ?[0-9a-f]{7,40})*)\))?\s*$",
    )
    .unwrap()
});
/// The line that keeps the ids of deleted items. It explains itself to agents that edit the file by hand.
static DELETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^<!-- Deleted items, never reuse their ids: (R\d+(?:, R\d+)*) -->\s*$").unwrap());

impl Roadmap {
    pub fn parse(text: &str) -> Self {
        let mut r = Roadmap::default();
        let mut fenced = false;
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if fenced {
                continue;
            }
            if let Some(c) = HEADING.captures(line) {
                r.milestones.push(Milestone {
                    title: c[1].into(),
                    target: c.get(2).map(|m| m.as_str().into()),
                    items: vec![],
                    line: n,
                });
            } else if let Some(item) = parse_item(line, n) {
                if r.milestones.is_empty() {
                    r.milestones.push(Milestone { title: "Roadmap".into(), target: None, items: vec![], line: n });
                }
                r.milestones.last_mut().unwrap().items.push(item);
            } else if let Some(c) = DELETED.captures(line) {
                r.deleted.extend(c[1].split(", ").map(String::from));
            }
        }
        let lines: Vec<&str> = text.lines().collect();
        let starts: Vec<(usize, usize)> = r.items().map(|i| (i.line, i.depth)).collect();
        for i in r.milestones.iter_mut().flat_map(|m| &mut m.items) {
            i.notes = dedent(&lines[i.line + 1..block_end(&lines, &starts, i.line, None)]);
        }
        // Headings without checkboxes are ordinary text sections, unless they are planned milestones.
        static MILESTONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^M\d+\b").unwrap());
        r.milestones.retain(|m| !m.items.is_empty() || m.target.is_some() || MILESTONE.is_match(&m.title));
        r
    }

    pub fn load(root: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(root.join(FILE)) {
            Ok(s) => Ok(Some(Self::parse(&s))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.milestones.iter().flat_map(|m| &m.items)
    }

    pub fn counts(&self) -> (usize, usize) {
        (self.items().filter(|i| i.state == State::Done).count(), self.items().count())
    }

    fn next_id(&self) -> usize {
        let ids = self.items().filter_map(|i| i.id.as_ref()).chain(&self.deleted);
        ids.filter_map(|id| id[1..].parse::<usize>().ok()).max().unwrap_or(0) + 1
    }
}

/// The line after the indented text that belongs to the item at `line`. `starts` has the line and depth of
/// all items. With the depth of the item, items nested below it belong to it too.
fn block_end(lines: &[&str], starts: &[(usize, usize)], line: usize, depth: Option<usize>) -> usize {
    let (mut end, mut fenced) = (line + 1, false);
    for (n, l) in lines.iter().enumerate().skip(line + 1) {
        let item = starts.iter().find(|s| s.0 == n);
        if item.is_some_and(|(_, d)| depth.is_none_or(|own| *d <= own)) {
            break;
        }
        // Blank lines count only if more of the block follows.
        if l.trim().is_empty() {
            continue;
        }
        if !fenced && !l.starts_with([' ', '\t']) {
            break;
        }
        if l.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        end = n + 1;
    }
    end
}

fn dedent(lines: &[&str]) -> String {
    let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let min = lines.iter().filter(|l| !l.trim().is_empty()).map(|l| indent(l)).min().unwrap_or(0);
    let text: Vec<_> = lines.iter().map(|l| l.get(min..).unwrap_or("").trim_end()).collect();
    text.join("\n").trim_matches('\n').to_string()
}

fn parse_item(line: &str, n: usize) -> Option<Item> {
    let c = ITEM.captures(line)?;
    Some(Item {
        id: c.get(4).map(|m| m.as_str().into()),
        title: c[5].into(),
        state: match &c[3] {
            " " => State::Open,
            "~" => State::Doing,
            _ => State::Done,
        },
        commits: c.get(6).map(|m| m.as_str().split(',').map(|h| h.trim().into()).collect()).unwrap_or_default(),
        depth: c[1].replace('\t', "  ").len() / 2,
        notes: String::new(),
        line: n,
    })
}

fn format_item(i: &Item, old: &str) -> String {
    let c = ITEM.captures(old).expect("item line");
    let mark = match i.state {
        State::Open => ' ',
        State::Doing => '~',
        State::Done => 'x',
    };
    let id = i.id.as_ref().map(|id| format!("{id}: ")).unwrap_or_default();
    let commits = if i.commits.is_empty() { String::new() } else { format!(" (commits: {})", i.commits.join(", ")) };
    format!("{}{} [{mark}] {id}{}{commits}", &c[1], &c[2], i.title)
}

/// Change item lines in place. `f` returns true when it changed the item.
fn edit(text: &str, mut f: impl FnMut(&mut Item) -> bool) -> String {
    let lines: std::collections::HashSet<usize> = Roadmap::parse(text).items().map(|i| i.line).collect();
    text.split_inclusive('\n')
        .enumerate()
        .map(|(n, raw)| {
            let line = raw.trim_end_matches(['\n', '\r']);
            if lines.contains(&n)
                && let Some(mut item) = parse_item(line, n)
                && f(&mut item)
            {
                return format!("{}{}", format_item(&item, line), &raw[line.len()..]);
            }
            raw.to_string()
        })
        .collect()
}

fn edit_one(text: &str, id: &str, mut f: impl FnMut(&mut Item)) -> Result<String> {
    find(&Roadmap::parse(text), id)?;
    let mut first = true;
    Ok(edit(text, |i| {
        let hit = i.id.as_deref() == Some(id) && std::mem::take(&mut first);
        if hit {
            f(i);
        }
        hit
    }))
}

pub fn set_item(text: &str, id: &str, state: Option<State>, title: Option<&str>) -> Result<String> {
    let title = title.map(one_line).transpose()?;
    edit_one(text, id, |i| {
        if let Some(s) = state {
            i.state = s;
        }
        if let Some(t) = &title {
            i.title = t.clone();
        }
    })
}

/// Replace the text below an item. Nested items stay.
pub fn set_notes(text: &str, id: &str, notes: &str) -> Result<String> {
    let map = Roadmap::parse(text);
    let item = find(&map, id)?;
    let notes = dedent(&notes.lines().collect::<Vec<_>>());
    if notes == item.notes {
        return Ok(text.into());
    }
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<_> = map.items().map(|i| (i.line, i.depth)).collect();
    let end = block_end(&lines, &starts, item.line, None);
    let raw: Vec<&str> = text.split_inclusive('\n').collect();
    let eol = if raw[item.line].ends_with("\r\n") { "\r\n" } else { "\n" };
    let own = lines[item.line];
    let indent = format!("{}  ", &own[..own.len() - own.trim_start().len()]);

    let mut new = raw[..=item.line].concat();
    if !notes.is_empty() && !new.ends_with('\n') {
        new.push_str(eol);
    }
    for l in notes.lines() {
        if !l.is_empty() {
            new.push_str(&indent);
            new.push_str(l);
        }
        new.push_str(eol);
    }
    new.push_str(&raw[end..].concat());
    // Checkboxes would become items, and an open code block would swallow the items after it.
    let after = Roadmap::parse(&new);
    let same = |a: &Item, b: &Item| (&a.id, &a.title, a.depth) == (&b.id, &b.title, b.depth);
    if after.items().count() != map.items().count()
        || !after.items().zip(map.items()).all(|(a, b)| same(a, b))
        || find(&after, id)?.notes != notes
    {
        bail!("the description cannot contain checkboxes or an unfinished code block");
    }
    Ok(new)
}

/// Delete an item with its text and the items nested below it. Their ids are kept in a comment at the end of
/// the file, because commits and history entries may still refer to them.
pub fn delete_item(text: &str, id: &str) -> Result<String> {
    let map = Roadmap::parse(text);
    let item = find(&map, id)?;
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<_> = map.items().map(|i| (i.line, i.depth)).collect();
    let end = block_end(&lines, &starts, item.line, Some(item.depth));
    let gone = map.items().filter(|i| (item.line..end).contains(&i.line)).filter_map(|i| i.id.clone());
    let mut ids: Vec<String> = map.deleted.iter().cloned().chain(gone).collect();
    ids.sort_by_key(|id| id[1..].parse::<usize>().unwrap_or(usize::MAX));
    ids.dedup();
    let note = format!("<!-- Deleted items, never reuse their ids: {} -->", ids.join(", "));

    let (mut out, mut noted) = (String::new(), false);
    for (n, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\n', '\r']);
        if (item.line..end).contains(&n) {
            continue;
        }
        if !map.deleted.is_empty() && DELETED.is_match(line) {
            if !std::mem::replace(&mut noted, true) {
                out.push_str(&note);
                out.push_str(&raw[line.len()..]);
            }
            continue;
        }
        out.push_str(raw);
    }
    if !noted {
        out.truncate(out.trim_end().len());
        out.push_str(&format!("\n\n{note}\n"));
    }
    Ok(out)
}

fn find<'a>(map: &'a Roadmap, id: &str) -> Result<&'a Item> {
    map.items().find(|i| i.id.as_deref() == Some(id)).with_context(|| format!("{FILE} has no item {id}"))
}

pub fn link(text: &str, id: &str, hash: &str) -> Result<String> {
    edit_one(text, id, |i| {
        if !i.commits.iter().any(|c| c.starts_with(hash) || hash.starts_with(c.as_str())) {
            i.commits.push(hash.into());
        }
        if i.state == State::Open {
            i.state = State::Doing;
        }
    })
}

pub fn unlink(text: &str, id: &str, hash: &str) -> Result<String> {
    edit_one(text, id, |i| i.commits.retain(|c| !c.starts_with(hash) && !hash.starts_with(c.as_str())))
}

/// Replace rewritten commits: pairs of full old and new hashes.
pub fn remap(text: &str, pairs: &[(String, String)]) -> String {
    edit(text, |i| {
        let mut new: Vec<String> = vec![];
        for c in &i.commits {
            let h = match pairs.iter().find(|(old, _)| old.starts_with(c.as_str())) {
                Some((_, n)) => n[..c.len().min(n.len())].to_string(),
                None => c.clone(),
            };
            if !new.contains(&h) {
                new.push(h);
            }
        }
        let changed = new != i.commits;
        i.commits = new;
        changed
    })
}

/// Give every checkbox without an id the next free one.
pub fn assign_ids(text: &str) -> String {
    let mut next = Roadmap::parse(text).next_id();
    edit(text, |i| {
        if i.id.is_some() {
            return false;
        }
        i.id = Some(format!("R{next}"));
        next += 1;
        true
    })
}

fn one_line(s: &str) -> Result<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        bail!("the title is empty");
    }
    Ok(s)
}

fn insert_after(text: &str, line: usize, new: &str) -> String {
    let mut out = String::new();
    for (n, raw) in text.split_inclusive('\n').enumerate() {
        out.push_str(raw);
        if n == line {
            if !raw.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(new);
            out.push('\n');
        }
    }
    out
}

/// Add an item at the end of a milestone (by position) and return the new text and id.
pub fn add_item(text: &str, milestone: usize, title: &str) -> Result<(String, String)> {
    let title = one_line(title)?;
    let r = Roadmap::parse(text);
    let m = r.milestones.get(milestone).context("no such milestone")?;
    let id = format!("R{}", r.next_id());
    let new = format!("- [ ] {id}: {title}");
    let lines: Vec<&str> = text.lines().collect();
    let text = match m.items.last() {
        Some(last) => {
            // After the notes of the last item.
            insert_after(text, block_end(&lines, &[], last.line, None) - 1, &new)
        }
        None => insert_after(text, m.line, &format!("\n{new}")),
    };
    Ok((text, id))
}

/// Position of a milestone by its number (`M2`) or title. Without a name, the first unfinished one,
/// or else the last.
pub fn find_milestone(text: &str, name: Option<&str>) -> Result<usize> {
    let all = Roadmap::parse(text).milestones;
    let Some(name) = name else {
        let unfinished = |m: &Milestone| m.items.is_empty() || m.items.iter().any(|i| i.state != State::Done);
        return all.iter().position(unfinished).or(all.len().checked_sub(1)).context("the roadmap has no milestone");
    };
    let name = name.trim().to_lowercase();
    let hit = |m: &Milestone| {
        let title = m.title.to_lowercase();
        title == name || title.split_once(':').is_some_and(|(n, rest)| n.trim() == name || rest.trim() == name)
    };
    all.iter().position(hit).with_context(|| {
        let titles: Vec<_> = all.iter().map(|m| m.title.as_str()).collect();
        format!("no milestone {name}, there are: {}", titles.join(", "))
    })
}

/// The prompt for an agent that implements these items, in the order of the roadmap.
pub fn implement_prompt(text: &str, ids: &[String]) -> Result<String> {
    let map = Roadmap::parse(text);
    if let Some(id) = ids.iter().find(|id| !map.items().any(|i| i.id.as_ref() == Some(id))) {
        bail!("{FILE} has no item {id}");
    }
    let mut list = vec![];
    for i in map.items() {
        let Some(id) = i.id.as_ref().filter(|id| ids.contains(id)) else { continue };
        list.push(format!("- {id}: {}", i.title));
        list.extend(i.notes.lines().map(|l| format!("  {l}")));
    }
    if list.is_empty() {
        bail!("no items are selected");
    }
    Ok(IMPLEMENT.trim_end().replacen("{{items}}", &list.join("\n"), 1))
}

pub fn add_milestone(text: &str, title: &str, target: Option<&str>) -> Result<String> {
    let title = one_line(title)?;
    let n = Roadmap::parse(text)
        .milestones
        .iter()
        .filter_map(|m| m.title.strip_prefix('M')?.split(':').next()?.parse::<usize>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let target = match target.filter(|t| !t.is_empty()) {
        Some(t) => format!(" (target: {})", t.parse::<jiff::civil::Date>().context("the date is not valid")?),
        None => String::new(),
    };
    let gap = if text.is_empty() || text.ends_with("\n\n") {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    Ok(format!("{text}{gap}## M{n}: {title}{target}\n"))
}

/// Read, change and write ROADMAP.md of a project.
pub fn update(root: &Path, f: impl FnOnce(&str) -> Result<String>) -> Result<()> {
    let path = cmd::inside(root, FILE)?;
    let old = std::fs::read_to_string(&path).with_context(|| format!("{FILE} is missing"))?;
    let new = f(&old)?;
    if new != old {
        cmd::write_atomic(&path, &new)?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct View {
    pub exists: bool,
    pub milestones: Vec<Milestone>,
    /// Linked commits that exist, by the hash used in the file.
    pub commits: std::collections::HashMap<String, git::Commit>,
    /// Linked hashes that no longer exist on this branch.
    pub missing: Vec<String>,
    /// Recent commits that no item mentions.
    pub unlinked: Vec<git::Commit>,
    pub activity: Vec<i64>,
}

pub fn view(root: &Path) -> Result<View> {
    let loaded = Roadmap::load(root)?;
    let exists = loaded.is_some();
    let map = loaded.unwrap_or_default();
    let log = git::log(root, 100_000).unwrap_or_default();
    let hashes: Vec<String> = map.items().flat_map(|i| i.commits.clone()).collect();
    let mut commits = std::collections::HashMap::new();
    let mut missing = vec![];
    for h in &hashes {
        match log.iter().find(|c| c.hash.starts_with(h.as_str())) {
            Some(c) => {
                commits.insert(h.clone(), c.clone());
            }
            None => missing.push(h.clone()),
        }
    }
    let unlinked =
        log.iter().filter(|c| !hashes.iter().any(|h| c.hash.starts_with(h.as_str()))).take(100).cloned().collect();
    let since = cmd::now() - 182 * 86400;
    let activity = log.iter().map(|c| c.time).filter(|t| *t > since).collect();
    Ok(View { exists, milestones: map.milestones, commits, missing, unlinked, activity })
}

/// The prompt for an agent that links the commits without an item to the items they belong to.
pub fn link_prompt(view: &View) -> Result<String> {
    if !view.milestones.iter().flat_map(|m| &m.items).any(|i| i.id.is_some()) {
        bail!("{FILE} has no items to link commits to");
    }
    if view.unlinked.is_empty() {
        bail!("every commit is linked already");
    }
    let list: Vec<_> = view.unlinked.iter().map(|c| format!("- {}: {}", c.short, c.subject)).collect();
    Ok(LINK.trim_end().replacen("{{commits}}", &list.join("\n"), 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "# Plan\r\n\r\nIntro [x]\n\n## M1: First (target: 2027-01-31)\n\n- [x] R1: Import (commits: abc1234, def5678)\n  a note\n- [~] R2: Build (fast)  \n  - [ ] plain\n\n```\n- [ ] R9: not an item\n```\n\n## Notes\n\ntext\n\n## M2: Later\nend";

    #[test]
    fn parses() {
        let r = Roadmap::parse(T);
        assert_eq!(r.milestones.len(), 2);
        assert_eq!(r.milestones[0].target.as_deref(), Some("2027-01-31"));
        let i = &r.milestones[0].items;
        assert_eq!(i[0].commits, ["abc1234", "def5678"]);
        assert_eq!(i[0].notes, "a note");
        assert_eq!((i[1].title.as_str(), i[1].state), ("Build (fast)", State::Doing));
        assert_eq!((i[2].id.clone(), i[2].depth), (None, 1));
        assert_eq!(r.counts(), (1, 3));
    }

    #[test]
    fn edits_touch_only_their_line() {
        let new = link(T, "R2", "0123abc").unwrap();
        let diff: Vec<_> = T.split('\n').zip(new.split('\n')).filter(|(a, b)| a != b).collect();
        assert_eq!(diff, [("- [~] R2: Build (fast)  ", "- [~] R2: Build (fast) (commits: 0123abc)")]);
        assert_eq!(link(&new, "R2", "0123abc").unwrap(), new);
        assert_eq!(unlink(&new, "R2", "0123abc").unwrap(), T.replace("(fast)  ", "(fast)"));
        assert!(link(T, "R9", "0123abc").is_err());
        assert_eq!(remap(T, &[]), T);
        assert!(assign_ids(T).contains("  - [ ] R3: plain"));
    }

    #[test]
    fn edits_notes() {
        assert_eq!(set_notes(T, "R1", "a note").unwrap(), T);
        let new = set_notes(T, "R1", "  one\n\n    - two\n").unwrap();
        assert_eq!(new, T.replace("  a note\n", "  one\n\n    - two\n"));
        assert_eq!(Roadmap::parse(&new).milestones[0].items[0].notes, "one\n\n  - two");
        assert_eq!(set_notes(T, "R1", "").unwrap(), T.replace("  a note\n", ""));
        // The nested item and the code block below R2 are not its text.
        let new = set_notes(T, "R2", "x\n```\n- [ ] code\n```").unwrap();
        assert!(new.contains("(fast)  \n  x\n  ```\n  - [ ] code\n  ```\n  - [ ] plain\n\n```"), "{new}");
        for bad in ["- [ ] item", "```\nopen"] {
            assert!(set_notes(T, "R1", bad).is_err(), "{bad}");
        }
        assert_eq!(set_notes("- [ ] R1: a", "R1", "b").unwrap(), "- [ ] R1: a\n  b\n");
    }

    #[test]
    fn deletes_and_never_reuses_ids() {
        let new = delete_item(T, "R2").unwrap();
        let gone = "- [~] R2: Build (fast)  \n  - [ ] plain\n";
        let end = "\n\n<!-- Deleted items, never reuse their ids: R2 -->\n";
        assert_eq!(new, T.replace(gone, "") + end);
        assert_eq!(add_item(&new, 0, "x").unwrap().1, "R3");
        let new = delete_item(&new, "R1").unwrap();
        assert!(!new.contains("a note") && new.ends_with("ids: R1, R2 -->\n"), "{new}");
        assert_eq!(new.matches("<!--").count(), 1);
        assert!(delete_item(T, "R9").is_err());
        // Siblings with the same indentation stay.
        let nested = "- [ ] R1: a\n  - [ ] R2: b\n    text\n  - [ ] R3: c\n";
        assert!(delete_item(nested, "R2").unwrap().starts_with("- [ ] R1: a\n  - [ ] R3: c\n\n<!--"));
    }

    #[test]
    fn milestones_by_name() {
        for (name, at) in [(None, 0), (Some("M2"), 1), (Some("later"), 1), (Some("m1: first"), 0)] {
            assert_eq!(find_milestone(T, name).unwrap(), at, "{name:?}");
        }
        assert!(find_milestone(T, Some("M3")).unwrap_err().to_string().contains("M2: Later"));
        assert_eq!(find_milestone("## M1: A\n- [x] R1: a\n", None).unwrap(), 0);
        assert!(find_milestone("", None).is_err());
    }

    #[test]
    fn prompt_lists_the_chosen_items() {
        let p = implement_prompt(T, &["R2".into(), "R1".into()]).unwrap();
        assert!(p.contains("\n- R1: Import\n  a note\n- R2: Build (fast)\n") && !p.contains("{{"), "{p}");
        assert!(implement_prompt(T, &["R9".into()]).is_err());
        assert!(implement_prompt(T, &[]).is_err());
    }

    #[test]
    fn squashed_commits_collapse() {
        let full = |s: &str| format!("{s}{}", "0".repeat(40 - s.len()));
        let new = remap(T, &[(full("abc1234"), full("7777777")), (full("def5678"), full("7777777"))]);
        assert!(new.contains("(commits: 7777777)"), "{new}");
    }

    #[test]
    fn adds() {
        let (t, id) = add_item(T, 0, " New\n thing ").unwrap();
        assert_eq!(id, "R3");
        assert!(t.contains("  - [ ] plain\n- [ ] R3: New thing\n\n```"), "{t}");
        let (t, _) = add_item("- [ ] R1: a\n  b\n\n  c\n\nend", 0, "x").unwrap();
        assert_eq!(t, "- [ ] R1: a\n  b\n\n  c\n- [ ] R2: x\n\nend");
        let (t, _) = add_item(T, 1, "x").unwrap();
        assert!(t.contains("## M2: Later\n\n- [ ] R3: x\nend"), "{t}");
        assert!(add_milestone(T, "Z", Some("2027-02-30")).is_err());
        assert!(add_milestone(T, "Z", None).unwrap().ends_with("end\n\n## M3: Z\n"));
    }
}
