#!/usr/bin/env bash
# End-to-end test of the real app in a headless session: creates a project, runs an agent, builds,
# links a commit, cleans, quits, and resumes after a restart. Needs mutter and a debug build
# (`just selftest` makes one). Your own vibedeck data is not touched.
set -euo pipefail
cd "$(dirname "$0")/.."
bin=$PWD/target/debug/vibedeck
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/projects" "$work/data" "$work/old/legacy/docs"
git init -q "$work/old/legacy"
echo "- [ ] Old plan" > "$work/old/legacy/docs/PLAN.md"

# A stand-in for an agent: shows its arguments and echoes input. Takes {prompt} and --resume.
cat > "$work/fake-agent" <<'A'
#!/usr/bin/env bash
echo "ARGS $*"
sleep 1000 &
while read -r line; do echo "GOT $line"; done
A
chmod +x "$work/fake-agent"

run() { # script
    sed -e "s|@WORK@|$work|g" -e "s|@BIN@|$bin|g" scripts/selftest.lib.js "$1" > "$work/script.js"
    VIBEDECK_DATA_DIR="$work/data" VIBEDECK_SELFTEST="$work/script.js" timeout 240 \
        dbus-run-session -- mutter --headless --wayland --no-x11 --virtual-monitor 1400x900 -- "$bin" 2>&1 |
        tee "$work/log" | grep --line-buffered '^selftest: ' || true
    grep -q '^selftest: DONE$' "$work/log" || { tail -n 30 "$work/log"; echo "FAILED: $1" >&2; exit 1; }
    if pgrep -f "$work/fake-agent" >/dev/null; then echo "FAILED: agent still running after quit" >&2; exit 1; fi
}
run scripts/selftest.1.js
run scripts/selftest.2.js
echo "self-test passed"
