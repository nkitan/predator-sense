#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

BUMP_PART="patch"
AGAINST_REF=""
STAGE_CHANGES=0
CHECK_ONLY=0
INSTALL_HOOKS=0

usage() {
    cat <<'EOF'
Usage: bash scripts/bump-version.sh [OPTIONS]

Automatically bumps the patch version in Cargo.toml (and Cargo.lock) if it has
not already been bumped relative to a base git ref.

Options:
  --patch           Bump patch version X.Y.Z -> X.Y.(Z+1) (default)
  --minor           Bump minor version X.Y.Z -> X.(Y+1).0
  --major           Bump major version X.Y.Z -> (X+1).0.0
  --against <REF>   Compare Cargo.toml version against git <REF> (default: auto: HEAD or @{u})
  --stage           Stage updated Cargo.toml and Cargo.lock with git add
  --check           Only check whether version needs bumping (exit 1 if unbumped)
  --install-hooks   Install .git/hooks/pre-commit to auto-bump on every commit
  -h, --help        Show this help
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --patch) BUMP_PART="patch" ;;
        --minor) BUMP_PART="minor" ;;
        --major) BUMP_PART="major" ;;
        --against)
            shift
            AGAINST_REF="${1:-}"
            ;;
        --stage) STAGE_CHANGES=1 ;;
        --check) CHECK_ONLY=1 ;;
        --install-hooks) INSTALL_HOOKS=1 ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "[!] Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
    shift
done

if [ "$INSTALL_HOOKS" -eq 1 ]; then
    HOOK_PATH="$REPO_ROOT/.git/hooks/pre-commit"
    cat > "$HOOK_PATH" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
# Auto-bump patch version if not already bumped vs upstream (or HEAD)
if git diff --cached --quiet; then
    exit 0
fi
bash scripts/bump-version.sh --patch --stage
EOF
    chmod +x "$HOOK_PATH"
    echo "[+] Installed pre-commit auto-bump hook at .git/hooks/pre-commit"
    exit 0
fi

extract_toml_version() {
    awk -F'"' '/^version *= *"[0-9]+\.[0-9]+\.[0-9]+"/ { print $2; exit }'
}

CURRENT_VER="$(extract_toml_version < "$REPO_ROOT/Cargo.toml")"
if [ -z "$CURRENT_VER" ]; then
    echo "[!] Could not parse version from Cargo.toml" >&2
    exit 1
fi

# Determine base ref: explicit --against, else upstream (@{u} / origin/master) if ahead, else HEAD
if [ -z "$AGAINST_REF" ]; then
    if git rev-parse --abbrev-ref '@{u}' &>/dev/null; then
        AGAINST_REF="@{u}"
    elif git rev-parse --verify origin/master &>/dev/null; then
        AGAINST_REF="origin/master"
    else
        AGAINST_REF="HEAD"
    fi
fi

BASE_VER=""
if git rev-parse --verify "$AGAINST_REF" &>/dev/null; then
    BASE_VER="$(git show "${AGAINST_REF}:Cargo.toml" 2>/dev/null | extract_toml_version || true)"
fi

if [ -n "$BASE_VER" ] && [ "$CURRENT_VER" != "$BASE_VER" ]; then
    echo "[+] Version already bumped ($BASE_VER -> $CURRENT_VER vs $AGAINST_REF); skipping."
    exit 0
fi

# Also check against HEAD in case Cargo.toml was already edited in working tree
HEAD_VER="$(git show "HEAD:Cargo.toml" 2>/dev/null | extract_toml_version || true)"
if [ -n "$HEAD_VER" ] && [ "$CURRENT_VER" != "$HEAD_VER" ]; then
    echo "[+] Version already bumped in working tree ($HEAD_VER -> $CURRENT_VER); skipping."
    exit 0
fi

if [ "$CHECK_ONLY" -eq 1 ]; then
    echo "[!] Version $CURRENT_VER has not been bumped yet (matches $AGAINST_REF)."
    exit 1
fi

IFS='.' read -r MAJOR MINOR PATCH <<< "$CURRENT_VER"
case "$BUMP_PART" in
    patch) PATCH=$((PATCH + 1)) ;;
    minor)
        MINOR=$((MINOR + 1))
        PATCH=0
        ;;
    major)
        MAJOR=$((MAJOR + 1))
        MINOR=0
        PATCH=0
        ;;
esac
NEW_VER="${MAJOR}.${MINOR}.${PATCH}"

# Update Cargo.toml
sed -i -E "0,/^version *= *\"[0-9]+\.[0-9]+\.[0-9]+\"/s//version = \"${NEW_VER}\"/" "$REPO_ROOT/Cargo.toml"

# Sync Cargo.lock offline if cargo is available, otherwise update predator-sense entry directly
CARGO_BIN="$(command -v cargo || echo "$HOME/.local/share/cargo/bin/cargo")"
if [ -x "$CARGO_BIN" ]; then
    "$CARGO_BIN" update -p predator-sense --offline --manifest-path "$REPO_ROOT/Cargo.toml" >/dev/null 2>&1 || true
fi

if grep -q -A1 'name = "predator-sense"' "$REPO_ROOT/Cargo.lock"; then
    python3 -c '
import pathlib, re
p = pathlib.Path("Cargo.lock")
txt = p.read_text()
txt = re.sub(
    r"(name = \"predator-sense\"\nversion = \")([0-9]+\.[0-9]+\.[0-9]+)(\")",
    rf"\g<1>'"${NEW_VER}"'\g<3>",
    txt,
    count=1,
)
p.write_text(txt)
'
fi

echo "[+] Bumped version: $CURRENT_VER -> $NEW_VER"

if [ "$STAGE_CHANGES" -eq 1 ]; then
    git add "$REPO_ROOT/Cargo.toml" "$REPO_ROOT/Cargo.lock"
fi
