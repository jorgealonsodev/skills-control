#!/usr/bin/env bash
# Creates a fake home directory with a group of test skills, so Skills Control
# can be tried without touching the real skills:
#
#   scripts/sandbox.sh [dir]          # default: /tmp/skills-control-sandbox
#   SKILLS_CONTROL_HOME=<dir> skills-control
#
# Re-running it on an existing sandbox recreates it from scratch.
set -euo pipefail

DIR=${1:-/tmp/skills-control-sandbox}
case "$DIR" in
  "$HOME" | "$HOME/" | / ) echo "refusing to use $DIR as a sandbox" >&2; exit 1 ;;
esac
if [ -e "$DIR" ] && [ ! -f "$DIR/.skills-control-sandbox" ]; then
  echo "$DIR exists and is not a sandbox; choose another path" >&2
  exit 1
fi
rm -rf "$DIR"
mkdir -p "$DIR"
touch "$DIR/.skills-control-sandbox"

skill() { # skill <dir> <name> <description>
  mkdir -p "$1/$2"
  printf -- '---\nname: %s\ndescription: %s\n---\n\n# %s\n\nTest skill created by scripts/sandbox.sh.\n' "$2" "$3" "$2" > "$1/$2/SKILL.md"
}

CLAUDE=$DIR/.claude/skills
GENTLE=$DIR/.gentle-shell/agent/skills
AGENTS=$DIR/.agents/skills
OPENCODE=$DIR/.config/opencode/skills
CODEX=$DIR/.codex/skills

# Own skills, some present in several harnesses.
skill "$CLAUDE" skills-control-test-alpha "Alpha test skill. Present in Claude and Gentle Shell."
skill "$GENTLE" skills-control-test-alpha "Alpha test skill. Present in Claude and Gentle Shell."
skill "$CLAUDE" skills-control-test-beta "Beta test skill. Only in Claude."
skill "$GENTLE" skills-control-test-gamma "Gamma test skill. Only in Gentle Shell."
skill "$OPENCODE" skills-control-test-delta "Delta test skill. Only in OpenCode."

# A symlinked skill (RS-02).
skill "$DIR/linked-source" skills-control-test-linked "Linked test skill. Lives elsewhere and is symlinked."
ln -s "$DIR/linked-source/skills-control-test-linked" "$CLAUDE/skills-control-test-linked"

# Shared folder read by Gentle Shell, OpenCode, Codex, Gemini...
skill "$AGENTS" skills-control-test-shared "Shared test skill. Lives in ~/.agents/skills."
cat > "$DIR/.agents/.skill-lock.json" <<'EOF'
{
  "dismissed": {},
  "skills": {
    "Skills Control Test Shared": {
      "skillPath": "skills-control-test-shared/SKILL.md",
      "source": "example/skills-control-test",
      "sourceType": "github"
    }
  }
}
EOF

# A skill named like a gentle-ai one, in two harnesses with different content.
skill "$CODEX" go-testing "Gentle AI go-testing copy. Reference content."
skill "$CLAUDE" go-testing "Own go-testing with different content. Should be flagged."

# Gentle Shell built-ins (gentle-pi package): locked.
BUILTIN=$DIR/.gentle-shell/versions/0.0.0-test/node_modules/.pnpm/gentle-pi@0.0.0/node_modules/gentle-pi/skills
skill "$BUILTIN" skills-control-test-builtin "Built-in test skill. Cannot be disabled."

# Codex system skills: locked.
skill "$CODEX/.system" skills-control-test-system "Codex system test skill."

# A Claude Code plugin with two skills.
PLUGIN=$DIR/.claude/plugins/cache/test-market/skills-control-test-plugin/1.0.0
skill "$PLUGIN/skills" skills-control-test-plugin-one "First plugin test skill."
skill "$PLUGIN/skills" skills-control-test-plugin-two "Second plugin test skill."
cat > "$DIR/.claude/plugins/installed_plugins.json" <<EOF
{
  "version": 2,
  "plugins": {
    "skills-control-test-plugin@test-market": [
      { "scope": "user", "installPath": "$PLUGIN", "version": "1.0.0" }
    ]
  }
}
EOF

# Settings files with foreign keys and comments that must survive edits.
cat > "$DIR/.claude/settings.json" <<'EOF'
{
  "model": "sandbox",
  "enabledPlugins": {
    "skills-control-test-plugin@test-market": true
  }
}
EOF
cat > "$DIR/.gentle-shell/agent/settings.json" <<'EOF'
{
  // Foreign keys: must stay untouched.
  "theme": "dark",
  "skills": []
}
EOF
mkdir -p "$DIR/.config/opencode"
printf '{\n  "$schema": "https://opencode.ai/config.json"\n}\n' > "$DIR/.config/opencode/opencode.json"

echo "Sandbox ready: $DIR"
echo "Run: SKILLS_CONTROL_HOME=$DIR skills-control"
