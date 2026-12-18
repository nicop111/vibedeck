//! Rewriting the whole history to remove what the secret scan found.
//!
//! Objects are edited byte by byte instead of being exported and imported again. So a commit changes
//! only where it has to: dates, authors, empty commits and unusual formatting stay, and commits
//! before the first finding keep their hash. References to commits are updated on the way.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

use anyhow::{Context, Result, bail};

use crate::secrets::{Place, Replacer};
use crate::{cmd, git, hashes};

/// What to change.
pub struct Options {
    /// Ids of found values (`secrets::Finding::id`) with the text to put there.
    pub replace: Vec<(String, String)>,
    /// Update references to rewritten commits in files, messages, tags and notes.
    pub references: bool,
    /// Without this, nothing but unreferenced objects is written.
    pub apply: bool,
}

/// What was changed, or would be.
#[derive(Debug, Default)]
pub struct Summary {
    pub commits: usize,
    /// Commits with a new hash.
    pub changed: usize,
    /// Those of them whose content, message or author differs. The others only follow a changed parent.
    pub edited: usize,
    /// Files in which a value was replaced.
    pub files: BTreeSet<String>,
    /// Files in which a reference to a commit was updated.
    pub reference_files: BTreeSet<String>,
    /// Files that refer to a later commit, whose new hash could not be known in time.
    pub pending: BTreeSet<String>,
    /// Binary files that contain a value. They are not changed.
    pub binary: BTreeSet<String>,
    /// Masked values that were not found where the scan reported them.
    pub unused: Vec<String>,
    /// Signatures that were dropped, because they do not fit the changed content.
    pub signatures: usize,
    /// Branches and tags that moved.
    pub refs: Vec<String>,
    /// Old and new hashes of the changed commits.
    pub pairs: Vec<(String, String)>,
    /// A bundle with the old history. Only with `apply`.
    pub backup: Option<PathBuf>,
    /// Lines with old and new hashes, for `vibedeck remap` in other places. Only with `apply`.
    pub map: Option<PathBuf>,
}

/// Local history only. Remote branches change when the user pushes.
const LOCAL: [&str; 3] = ["--exclude=refs/remotes/*", "--exclude=refs/notes/*", "--all"];

/// Replace values in every commit of all local branches and tags.
pub fn run(root: &Path, opts: &Options) -> Result<Summary> {
    let refs = check(root)?;
    let replacer = Replacer::new(root, &opts.replace)?;
    let list = |args: &[&str]| -> Result<Vec<String>> {
        // By date, so that commits on other branches are known before something refers to them.
        let out = git::git(root, &[&["rev-list", "--date-order", "--reverse"], args].concat())?;
        Ok(out.lines().map(Into::into).collect())
    };
    let commits = list(&LOCAL)?;
    // Notes are named after commits, so they come last.
    let notes = if refs.iter().any(|r| r.name.starts_with("refs/notes/")) {
        let known: BTreeSet<&String> = commits.iter().collect();
        list(&["--glob=refs/notes/*"])?.into_iter().filter(|c| !known.contains(c)).collect()
    } else {
        vec![]
    };

    let dir = PathBuf::from(git::git(root, &["rev-parse", "--absolute-git-dir"])?.trim_end()).join("vibedeck");
    create_private(&dir)?;
    let mut h = History {
        store: Store::open(root, &dir)?,
        map: hashes::Map::new(commits.iter().chain(&notes).map(|c| (c.clone(), None))),
        replacer,
        references: opts.references,
        done: HashMap::new(),
        sum: Summary { commits: commits.len(), ..Summary::default() },
    };
    for c in &commits {
        h.commit(c, false)?;
    }
    for c in &notes {
        h.commit(c, true)?;
    }
    let mut moved = vec![];
    for r in &refs {
        let new = h.object(&r.id, &r.kind)?;
        if new != r.id {
            moved.push((r, new));
        }
    }
    let mut sum = h.sum;
    sum.pairs = h.map.changed();
    sum.changed = commits.iter().filter(|c| h.map.get(c).is_some_and(|n| n != c.as_str())).count();
    sum.unused = h.replacer.unused();
    sum.refs = moved.iter().map(|(r, _)| r.name.clone()).collect();
    // Everything is written once these end.
    h.store.close()?;
    if opts.apply && !moved.is_empty() {
        apply(root, &dir, &moved, &mut sum)?;
    }
    Ok(sum)
}

struct Ref {
    name: String,
    id: String,
    kind: String,
}

/// Refuse states in which a rewrite would lose or mix up something. Returns the local references.
fn check(root: &Path) -> Result<Vec<Ref>> {
    if git::git(root, &["symbolic-ref", "-q", "HEAD"]).is_err() {
        bail!("no branch is checked out. Finish the rebase or check out a branch first");
    }
    if !git::has_commits(root) {
        bail!("the repository has no commits");
    }
    if !git::git(root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        bail!("there are uncommitted changes. Commit them first");
    }
    if git::git(root, &["rev-parse", "--is-shallow-repository"])?.trim() == "true" {
        bail!("the clone is shallow. Run `git fetch --unshallow` first");
    }
    if git::git(root, &["worktree", "list", "--porcelain"])?.lines().filter(|l| l.starts_with("worktree ")).count() > 1
    {
        bail!("the repository has other worktrees (`git worktree list`). Remove them first");
    }
    let mut refs = vec![];
    let out = git::git(root, &["for-each-ref", "--format=%(objectname) %(objecttype) %(refname) %(symref)"])?;
    for line in out.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let [id, kind, name, symref] = f[..] else { bail!("unexpected git output") };
        if name == "refs/stash" {
            bail!("there are stashed changes, which would keep the old history. Commit or drop them first");
        }
        if name.starts_with("refs/replace/") {
            bail!("the repository has replacement objects (`git replace -l`). Remove them first");
        }
        if symref.is_empty() && !name.starts_with("refs/remotes/") {
            refs.push(Ref { name: name.into(), id: id.into(), kind: kind.into() });
        }
    }
    Ok(refs)
}

fn create_private(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Back up, then move the files and all references to the new history.
fn apply(root: &Path, dir: &Path, moved: &[(&Ref, String)], sum: &mut Summary) -> Result<()> {
    // Never point a branch to something incomplete.
    let mut c = git::command(root);
    c.args(["rev-list", "--objects", "--quiet", "--stdin"]);
    let tips: String = moved.iter().map(|(_, new)| format!("{new}\n")).collect();
    let out = cmd::capture(c, Some(tips.as_bytes()))?;
    if out.code != 0 {
        bail!("the new history is incomplete, nothing was changed: {}", out.stderr.trim());
    }

    let name = format!("{}-{}", cmd::today(), &uuid::Uuid::new_v4().to_string()[..8]);
    let backup = dir.join(format!("backup-{name}.bundle"));
    git::git(root, &["bundle", "create", "--quiet", &backup.to_string_lossy(), "--all"]).context("backup failed")?;
    sum.backup = Some(backup);
    let map = dir.join(format!("commit-map-{name}.txt"));
    std::fs::write(&map, sum.pairs.iter().map(|(old, new)| format!("{old} {new}\n")).collect::<String>())?;
    sum.map = Some(map);

    let head = git::git(root, &["symbolic-ref", "HEAD"])?.trim().to_string();
    let head = moved.iter().find(|(r, _)| r.name == head);
    // Both steps refuse to continue when something has changed in the meantime.
    let files = |from: &str, to: &str| git::git(root, &["read-tree", "-m", "-u", from, to]);
    if let Some((r, new)) = head {
        let _ = git::git(root, &["update-index", "-q", "--refresh"]);
        files(&r.id, new).context("the files could not be updated, nothing was changed")?;
    }
    let mut c = git::command(root);
    c.args(["update-ref", "-m", "vibedeck rewrite", "--stdin"]);
    let input: String = moved.iter().map(|(r, new)| format!("update {} {new} {}\n", r.name, r.id)).collect();
    let out = cmd::capture(c, Some(input.as_bytes()))?;
    if out.code != 0 {
        if let Some((r, new)) = head {
            files(new, &r.id)?;
        }
        bail!("the branches could not be updated, nothing was changed: {}", out.stderr.trim());
    }
    Ok(())
}

struct History {
    store: Store,
    map: hashes::Map,
    replacer: Replacer,
    references: bool,
    /// New ids of files and folders that need no second look.
    done: HashMap<String, String>,
    sum: Summary,
}

impl History {
    /// Replace values and references in a message. Returns whether it changed.
    fn text(&mut self, text: &mut Vec<u8>, place: Place) -> bool {
        let mut changed = false;
        if let Some(new) = self.replacer.apply(text, place) {
            (*text, changed) = (new, true);
        }
        if self.references
            && let Some(new) = self.map.replace(text).0
        {
            (*text, changed) = (new, true);
        }
        changed
    }

    fn commit(&mut self, id: &str, notes: bool) -> Result<()> {
        let raw = self.store.read(id, "commit")?;
        let (head, mut body) = split(&raw);
        let mut fields: Vec<(bool, Vec<u8>)> = vec![];
        let (mut changed, mut edited, mut signature) = (false, false, false);
        for line in head.split_inclusive(|b| *b == b'\n') {
            // Continues the field above.
            if line.starts_with(b" ") && !fields.is_empty() {
                fields.last_mut().expect("not empty").1.extend_from_slice(line);
                continue;
            }
            let key = line.split(|b| *b == b' ').next().unwrap_or_default();
            let value =
                || String::from_utf8_lossy(line.get(key.len() + 1..).unwrap_or_default()).trim_end().to_string();
            let mut signed = false;
            let mut new = line.to_vec();
            match key {
                b"tree" => {
                    let old = value();
                    let tree = if notes { self.notes_tree(&old)? } else { self.tree(&old, "")?.0 };
                    edited |= tree != old;
                    new = format!("tree {tree}\n").into_bytes();
                }
                b"parent" => {
                    let old = value();
                    let parent = self.map.get(&old).with_context(|| format!("parent {old} is missing"))?;
                    changed |= parent != old;
                    new = format!("parent {parent}\n").into_bytes();
                }
                b"author" | b"committer" => {
                    if let Some(n) = self.replacer.apply(line, Place::Author) {
                        (new, edited) = (n, true);
                    }
                }
                // A merged tag contains the old hash of its commit and is signed as well.
                b"gpgsig" | b"gpgsig-sha256" | b"mergetag" => signed = true,
                _ => {}
            }
            signature |= signed;
            fields.push((signed, new));
        }
        edited |= self.text(&mut body, Place::Message);
        let new = if changed || edited {
            self.sum.signatures += usize::from(signature);
            let mut out: Vec<u8> = fields.into_iter().filter(|(signed, _)| !signed).flat_map(|(_, l)| l).collect();
            out.extend(body);
            self.store.write(&out, "commit")?
        } else {
            id.to_string()
        };
        self.sum.edited += usize::from(edited && !notes);
        self.map.set(id, new);
        Ok(())
    }

    /// The new id of whatever a branch or tag points to.
    fn object(&mut self, id: &str, kind: &str) -> Result<String> {
        match kind {
            "commit" => Ok(self.map.get(id).with_context(|| format!("commit {id} is missing"))?.into()),
            "tree" => Ok(self.tree(id, "")?.0),
            "blob" => Ok(self.file(id, "")?.0),
            "tag" => self.tag(id),
            _ => bail!("unknown object type {kind}"),
        }
    }

    fn tag(&mut self, id: &str) -> Result<String> {
        let raw = self.store.read(id, "tag")?;
        let (head, mut body) = split(&raw);
        let text = String::from_utf8_lossy(head);
        let field = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')).unwrap_or_default();
        let (old, kind) = (field("object").to_string(), field("type").to_string());
        let target = self.object(&old, &kind)?;
        let mut changed = target != old;
        let mut out = vec![];
        for line in head.split_inclusive(|b| *b == b'\n') {
            if line.starts_with(b"object ") {
                out.extend(format!("object {target}\n").into_bytes());
            } else if line.starts_with(b"tagger ")
                && let Some(new) = self.replacer.apply(line, Place::Tag)
            {
                out.extend(new);
                changed = true;
            } else {
                out.extend_from_slice(line);
            }
        }
        changed |= self.text(&mut body, Place::Tag);
        if !changed {
            return Ok(id.into());
        }
        // The signature is the end of the message.
        let starts = [&b"\n-----BEGIN PGP SIGNATURE-----"[..], b"\n-----BEGIN SSH SIGNATURE-----"];
        if let Some(at) = starts.iter().find_map(|s| body.windows(s.len()).rposition(|w| w == *s)) {
            body.truncate(at + 1);
            self.sum.signatures += 1;
        }
        out.extend(body);
        self.store.write(&out, "tag")
    }

    /// Returns the new id, and whether a reference could not be updated yet.
    fn file(&mut self, id: &str, path: &str) -> Result<(String, bool)> {
        if let Some(new) = self.done.get(id) {
            return Ok((new.clone(), false));
        }
        let mut data = self.store.read(id, "blob")?;
        let (mut changed, mut pending) = (false, false);
        if hashes::is_binary(&data) {
            if self.replacer.finds(&data, Place::File) {
                self.sum.binary.insert(path.into());
            }
        } else {
            if let Some(new) = self.replacer.apply(&data, Place::File) {
                (data, changed) = (new, true);
                self.sum.files.insert(path.into());
            }
            if self.references {
                let (new, wait) = self.map.replace(&data);
                pending = wait;
                if let Some(new) = new {
                    (data, changed) = (new, true);
                    self.sum.reference_files.insert(path.into());
                }
            }
        }
        let new = if changed { self.store.write(&data, "blob")? } else { id.into() };
        if pending {
            self.sum.pending.insert(path.into());
        } else {
            self.done.insert(id.into(), new.clone());
        }
        Ok((new, pending))
    }

    fn tree(&mut self, id: &str, path: &str) -> Result<(String, bool)> {
        if let Some(new) = self.done.get(id) {
            return Ok((new.clone(), false));
        }
        let raw = self.store.read(id, "tree")?;
        let (mut out, mut rest, mut pending) = (Vec::with_capacity(raw.len()), &raw[..], false);
        while !rest.is_empty() {
            let end = rest.iter().position(|b| *b == 0).context("damaged folder object")? + 1;
            let (entry, tail) = rest.split_at(end);
            let (old, tail) = tail.split_at_checked(id.len() / 2).context("damaged folder object")?;
            rest = tail;
            out.extend_from_slice(entry);
            let space = entry.iter().position(|b| *b == b' ').context("damaged folder object")?;
            let (mode, name) = (&entry[..space], String::from_utf8_lossy(&entry[space + 1..end - 1]));
            // The commit of a submodule belongs to another repository.
            if mode == b"160000" {
                out.extend_from_slice(old);
                continue;
            }
            let full = if path.is_empty() { name.into_owned() } else { format!("{path}/{name}") };
            let folder = matches!(mode, b"40000" | b"040000");
            let (new, wait) = if folder { self.tree(&to_hex(old), &full)? } else { self.file(&to_hex(old), &full)? };
            pending |= wait;
            out.extend(from_hex(&new)?);
        }
        let new = if out == raw { id.into() } else { self.store.write(&out, "tree")? };
        if !pending {
            self.done.insert(id.into(), new.clone());
        }
        Ok((new, pending))
    }

    /// Notes are files named after the commit they belong to, possibly split into folders.
    fn notes_tree(&mut self, id: &str) -> Result<String> {
        let mut files = vec![];
        self.notes_files(id, "", &mut files)?;
        let mut entries = vec![];
        let mut changed = false;
        for (mode, path, old) in files {
            let name = path.replace('/', "");
            let target = self.map.get(&name).map(str::to_string);
            let (new, _) = self.file(&old, &format!("note of {}", name.get(..7).unwrap_or(&name)))?;
            changed |= new != old || target.as_ref().is_some_and(|t| *t != name);
            let is_note = name.len() == id.len() && name.bytes().all(|b| b.is_ascii_hexdigit());
            if !is_note && path.contains('/') {
                bail!("{path} in refs/notes is not a note, so the notes cannot be rewritten");
            }
            entries.push((target.unwrap_or(name), mode, new));
        }
        if !changed {
            return Ok(id.into());
        }
        entries.sort();
        let mut out = vec![];
        for (name, mode, file) in entries {
            out.extend_from_slice(format!("{mode} {name}\0").as_bytes());
            out.extend(from_hex(&file)?);
        }
        self.store.write(&out, "tree")
    }

    /// All files below a folder as mode, path and id.
    fn notes_files(&mut self, id: &str, path: &str, out: &mut Vec<(String, String, String)>) -> Result<()> {
        let raw = self.store.read(id, "tree")?;
        let mut rest = &raw[..];
        while !rest.is_empty() {
            let end = rest.iter().position(|b| *b == 0).context("damaged folder object")?;
            let entry = std::str::from_utf8(&rest[..end])?;
            let (mode, name) = entry.split_once(' ').context("damaged folder object")?;
            let (old, tail) = rest[end + 1..].split_at_checked(id.len() / 2).context("damaged folder object")?;
            rest = tail;
            let full = if path.is_empty() { name.to_string() } else { format!("{path}/{name}") };
            if mode == "40000" {
                self.notes_files(&to_hex(old), &full, out)?;
            } else {
                out.push((mode.into(), full, to_hex(old)));
            }
        }
        Ok(())
    }
}

/// Fields, and the message with the empty line before it.
fn split(raw: &[u8]) -> (&[u8], Vec<u8>) {
    let at = raw.windows(2).position(|w| w == b"\n\n").map_or(raw.len(), |i| i + 1);
    (&raw[..at], raw[at..].to_vec())
}

fn to_hex(id: &[u8]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(id: &str) -> Result<Vec<u8>> {
    (0..id.len()).step_by(2).map(|i| Ok(u8::from_str_radix(id.get(i..i + 2).context("bad hash")?, 16)?)).collect()
}

/// Reads and writes objects with a few long-running git processes, because histories are large.
struct Store {
    root: PathBuf,
    /// Holds the object that is being written.
    tmp: PathBuf,
    reader: Pipe,
    writers: HashMap<&'static str, Pipe>,
}

struct Pipe {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Pipe {
    fn open(root: &Path, args: &[&str]) -> Result<Self> {
        let mut c = git::command(root);
        c.args(args).env("GIT_NO_REPLACE_OBJECTS", "1");
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()?;
        let (input, output) = (child.stdin.take(), BufReader::new(child.stdout.take().expect("piped")));
        Ok(Self { child, input, output })
    }

    /// Send a line and read the line that answers it.
    fn ask(&mut self, line: &str) -> Result<String> {
        let input = self.input.as_mut().context("git has ended")?;
        writeln!(input, "{line}")?;
        input.flush()?;
        let mut answer = String::new();
        self.output.read_line(&mut answer)?;
        Ok(answer.trim_end().into())
    }

    fn close(&mut self) -> Result<bool> {
        self.input = None;
        Ok(self.child.wait()?.success())
    }
}

impl Store {
    fn open(root: &Path, dir: &Path) -> Result<Self> {
        Ok(Self {
            root: root.into(),
            tmp: dir.join(format!("object-{}", uuid::Uuid::new_v4())),
            reader: Pipe::open(root, &["cat-file", "--batch"])?,
            writers: HashMap::new(),
        })
    }

    fn read(&mut self, id: &str, kind: &str) -> Result<Vec<u8>> {
        let head = self.reader.ask(id)?;
        let f: Vec<&str> = head.split(' ').collect();
        let [_, found, size] = f[..] else { bail!("object {id} cannot be read: {head}") };
        let mut data = vec![0; size.parse::<usize>()? + 1];
        self.reader.output.read_exact(&mut data)?;
        data.pop();
        if found != kind {
            bail!("object {id} is a {found}, not a {kind}");
        }
        Ok(data)
    }

    fn write(&mut self, data: &[u8], kind: &'static str) -> Result<String> {
        std::fs::write(&self.tmp, data)?;
        if !self.writers.contains_key(kind) {
            // `--literally` also accepts the slightly wrong objects that old tools have made.
            let args = ["hash-object", "-t", kind, "-w", "--literally", "--no-filters", "--stdin-paths"];
            self.writers.insert(kind, Pipe::open(&self.root, &args)?);
        }
        let id = self.writers.get_mut(kind).expect("just added").ask(&self.tmp.to_string_lossy())?;
        if id.len() < 40 {
            bail!("git could not write a {kind}");
        }
        Ok(id)
    }

    fn close(&mut self) -> Result<()> {
        for p in self.writers.values_mut().chain([&mut self.reader]) {
            if !p.close()? {
                bail!("git failed to read or write objects");
            }
        }
        Ok(())
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.tmp);
        for p in self.writers.values_mut().chain([&mut self.reader]) {
            let _ = p.close();
        }
    }
}
