#!/usr/bin/env python3
"""PreToolUse hook: changes to the quality gate need the user's approval.

Protects the files that define what "good code" means here, so Claude can't loosen a rule
to get code through. Cargo.toml only counts when its [lints] tables change, so adding
dependencies stays frictionless.

File tools (Write/Edit) are checked exactly. Shell commands are only checked for switching the
gate off (hooksPath, --no-verify, disableAllHooks); a shell edit of a guarded file is not caught
here. CI running scripts/check.sh is the backstop.
"""
import json
import os
import re
import sys
from pathlib import Path

GUARDED = (
    "clippy.toml", ".clippy.toml", "deny.toml", "rust-toolchain", ".cargo/",
    "CLAUDE.md", "docs/rust-guidelines.md",
    ".claude/settings.json", ".claude/settings.local.json", ".claude/agents/",
    ".claude/hooks/", ".claude/commands/", ".githooks/", ".github/workflows/", "scripts/check",
)
DISABLES_GATE = re.compile(r"\bhooksPath\b|--no-verify\b|\bdisableAllHooks\b")


def lints_section(text):
    match = re.search(r"^\[lints[.\]].*?(?=^\[(?!lints)|\Z)", text, re.S | re.M)
    return match.group(0).strip() if match else ""


def proposed_cargo_toml(path, tool_input):
    current = path.read_text() if path.exists() else ""
    if "content" in tool_input:
        return current, tool_input["content"]
    new = current
    for e in tool_input.get("edits") or [tool_input]:
        old, rep = e.get("old_string", ""), e.get("new_string", "")
        new = new.replace(old, rep) if e.get("replace_all") else new.replace(old, rep, 1)
    return current, new


def ask(reason):
    print(json.dumps({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "ask",
        "permissionDecisionReason": reason,
    }}))
    sys.exit(0)


def check_bash(cmd):
    # Only commands that switch the gate off. Everyday commands are not checked: CI is the backstop.
    if DISABLES_GATE.search(cmd):
        ask("This command may disable the git pre-commit gate or Claude hooks. Approve only if intended.")


def check_file(root, tool_input):
    file_path = Path(tool_input.get("file_path", ""))
    if not file_path.is_absolute():
        file_path = Path(os.getcwd()) / file_path
    try:
        rel = file_path.resolve().relative_to(root.resolve()).as_posix()
    except ValueError:
        return
    if any(rel == g or rel.startswith(g) for g in GUARDED):
        ask(f"{rel} is part of the quality gate. Approve only if changing the rules is intended.")
    if rel == "Cargo.toml":
        current, new = proposed_cargo_toml(root / rel, tool_input)
        if lints_section(current) != lints_section(new):
            ask("This edit changes Cargo.toml [lints]. Approve only if changing the lint rules is intended.")


def main():
    data = json.load(sys.stdin)
    root = Path(os.environ.get("CLAUDE_PROJECT_DIR") or data.get("cwd") or ".")
    tool_input = data.get("tool_input", {})
    if data.get("tool_name") == "Bash":
        check_bash(tool_input.get("command", ""))
    else:
        check_file(root, tool_input)


if __name__ == "__main__":
    main()
