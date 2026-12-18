//! Supported technologies: how to recognise them, their recipes and their build artifacts.

use std::path::Path;

use serde::Serialize;

pub struct Tech {
    pub id: &'static str,
    pub label: &'static str,
    /// Any of these files marks a folder as this technology.
    pub markers: &'static [&'static str],
    /// Standard recipe → shell lines, run inside the technology's folder.
    pub recipes: &'static [(&'static str, &'static [&'static str])],
    pub ignore: &'static [&'static str],
    pub artifacts: &'static [&'static str],
    pub outputs: &'static [&'static str],
}

pub const ALL: &[Tech] = &[
    Tech {
        id: "tauri",
        label: "Tauri",
        markers: &["tauri.conf.json", "src-tauri/tauri.conf.json"],
        recipes: &[
            ("setup", &["npm install", "command -v cargo-tauri >/dev/null || cargo install --locked tauri-cli"]),
            ("build", &["cargo tauri build --debug --no-bundle"]),
            ("release", &["cargo tauri build"]),
            ("run", &["cargo tauri dev"]),
            ("test", &["cargo test --workspace --manifest-path src-tauri/Cargo.toml"]),
            ("lint", &["cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings"]),
            ("clean", &["cargo clean --manifest-path src-tauri/Cargo.toml", "rm -rf dist"]),
        ],
        ignore: &["target/", "node_modules/", "dist/", "src-tauri/gen/"],
        artifacts: &["src-tauri/target", "target", "dist"],
        outputs: &["src-tauri/target/release/bundle", "target/release/bundle"],
    },
    Tech {
        id: "rust",
        label: "Rust",
        markers: &["Cargo.toml"],
        recipes: &[
            ("setup", &["cargo fetch"]),
            ("build", &["cargo build --workspace"]),
            ("release", &["cargo build --workspace --release"]),
            ("run", &["cargo run"]),
            ("test", &["cargo test --workspace"]),
            ("lint", &["cargo fmt --all --check", "cargo clippy --workspace --all-targets -- -D warnings"]),
            ("clean", &["cargo clean"]),
        ],
        ignore: &["target/"],
        artifacts: &["target"],
        outputs: &["target/release"],
    },
    Tech {
        id: "android",
        label: "Android",
        markers: &["settings.gradle.kts", "settings.gradle"],
        recipes: &[
            (
                "setup",
                &["test -f local.properties || echo \"sdk.dir=${ANDROID_HOME:-$HOME/Android/Sdk}\" > local.properties"],
            ),
            ("build", &["./gradlew assembleDebug"]),
            ("release", &["./gradlew assembleRelease"]),
            ("run", &["./gradlew installDebug"]),
            ("test", &["./gradlew testDebugUnitTest"]),
            ("lint", &["./gradlew lintDebug"]),
            ("clean", &["./gradlew clean"]),
        ],
        ignore: &["build/", ".gradle/", ".kotlin/", "local.properties", "*.apk", "*.aab", "*.jks", "*.keystore"],
        artifacts: &["build", "app/build", ".gradle", ".kotlin"],
        outputs: &["app/build/outputs"],
    },
    Tech {
        id: "python",
        label: "Python (uv)",
        markers: &["pyproject.toml", "requirements.txt", "setup.py"],
        recipes: &[
            ("setup", &["uv sync"]),
            ("build", &["uv build"]),
            ("release", &["uv build"]),
            ("run", &["uv run python main.py"]),
            ("test", &["uv run --with pytest pytest"]),
            ("lint", &["uvx ruff check"]),
            (
                "clean",
                &[
                    "rm -rf dist build",
                    "find . -name __pycache__ -type d -not -path './.venv/*' -prune -exec rm -rf {} +",
                ],
            ),
        ],
        ignore: &[".venv/", "__pycache__/", "dist/", "build/", "*.egg-info/"],
        artifacts: &["dist", "build"],
        outputs: &["dist"],
    },
    Tech {
        id: "node",
        label: "Node",
        markers: &["package.json"],
        recipes: &[
            ("setup", &["npm install"]),
            ("build", &["npm run build --if-present"]),
            ("release", &["npm run build --if-present"]),
            ("run", &["npm start"]),
            ("test", &["npm test --if-present"]),
            ("lint", &["npm run lint --if-present"]),
            ("clean", &["rm -rf dist"]),
        ],
        ignore: &["node_modules/", "dist/"],
        artifacts: &["dist"],
        outputs: &["dist"],
    },
    Tech {
        id: "generic",
        label: "Other",
        markers: &[],
        recipes: &[
            ("setup", &["@echo 'TODO: install what this project needs'"]),
            ("build", &["@echo 'TODO: build the project'; exit 1"]),
            ("release", &["@echo 'TODO: build a release'; exit 1"]),
            ("run", &["@echo 'TODO: run the project'; exit 1"]),
            ("test", &["@echo 'TODO: run the tests'; exit 1"]),
            ("lint", &["@echo 'TODO: check the code'; exit 1"]),
            ("clean", &["rm -rf build dist"]),
        ],
        ignore: &["build/", "dist/"],
        artifacts: &["build", "dist"],
        outputs: &["dist"],
    },
];

pub fn get(id: &str) -> &'static Tech {
    ALL.iter().find(|t| t.id == id).unwrap_or_else(|| ALL.last().expect("generic"))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub tech: String,
    /// Folder relative to the project, empty for its root.
    pub dir: String,
}

/// Technologies in the project root and up to two folders deep, the outermost folder of each.
pub fn detect(root: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = vec![];
    let mut level = vec![String::new()];
    for depth in 0..3 {
        let mut next = vec![];
        for dir in &level {
            let abs = root.join(dir);
            for t in ALL {
                if found.iter().any(|f| f.tech == t.id) || !t.markers.iter().any(|m| abs.join(m).is_file()) {
                    continue;
                }
                let dir = if t.id == "tauri" && abs.join("tauri.conf.json").is_file() {
                    dir.rsplit_once('/').map(|(a, _)| a.to_string()).unwrap_or_default()
                } else {
                    dir.clone()
                };
                found.push(Found { tech: t.id.into(), dir });
            }
            if depth < 2 {
                let Ok(rd) = std::fs::read_dir(&abs) else { continue };
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    let skip = n.starts_with('.')
                        || ["target", "node_modules", "build", "dist", "tests", "examples", "vendor", "data"]
                            .contains(&n.as_str());
                    if e.file_type().is_ok_and(|t| t.is_dir()) && !skip {
                        next.push(if dir.is_empty() { n } else { format!("{dir}/{n}") });
                    }
                }
            }
        }
        next.sort();
        level = next;
    }
    // Tauri already covers its Rust and web parts.
    if found.iter().any(|f| f.tech == "tauri") {
        found.retain(|f| f.tech != "rust" && f.tech != "node");
    }
    found
}
