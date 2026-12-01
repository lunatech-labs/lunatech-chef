#!/usr/bin/env python3
"""Modernisation guard: a PreToolUse hook for Claude Code.

Turns two rules of the Lunatech modernisation method from text into enforcement:

1. Legacy code is never modified. Edit, Write, MultiEdit and NotebookEdit calls that
   target a legacy path are denied, unless the path is also in allowPaths.
2. Nothing is committed, pushed or destroyed without a human saying yes. Risky git and
   rm commands in Bash are sent to the user for confirmation.

Active only when .modernisation/guard.json exists in the project. Without it the hook
does nothing. Limit: it sees the file tools and the Bash command text. A shell command
that writes to a legacy path through a redirect is not caught, which is why the
modernise-reviewer agent also diffs the legacy tree against the baseline commit.

Configuration (.modernisation/guard.json):
  legacyPaths  paths, relative to the project, that must not be modified
  allowPaths   paths inside a legacy path that may still be written
                (.modernisation, .claude and CLAUDE.md by default, plus the new-code
                location once step 2 has chosen it)
"""
import json
import os
import re
import sys

ASK_BASH = [
    (r"\bgit\s+push\b", "git push publishes work"),
    (r"\bgit\s+commit\b", "git commit records work"),
    (r"\bgit\s+reset\s+--hard\b", "git reset --hard discards changes"),
    (r"\bgit\s+clean\b", "git clean deletes untracked files"),
    (r"\bgit\s+checkout\s+--\s", "git checkout -- discards changes"),
    (r"\bgit\s+restore\b", "git restore discards changes"),
    (r"\brm\s+-[a-zA-Z]*[rR]", "recursive delete"),
]


def respond(decision, reason):
    print(
        json.dumps(
            {
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": decision,
                    "permissionDecisionReason": reason,
                }
            }
        )
    )
    sys.exit(0)


def main():
    try:
        data = json.load(sys.stdin)
    except Exception:
        sys.exit(0)

    project = os.environ.get("CLAUDE_PROJECT_DIR") or data.get("cwd") or os.getcwd()
    cfg_path = os.path.join(project, ".modernisation", "guard.json")
    if not os.path.isfile(cfg_path):
        sys.exit(0)
    try:
        with open(cfg_path) as f:
            cfg = json.load(f)
    except Exception:
        respond("ask", "Modernisation guard: .modernisation/guard.json is unreadable. Confirm this action yourself.")

    legacy = cfg.get("legacyPaths") or []
    allow = cfg.get("allowPaths") or []
    tool = data.get("tool_name", "")
    tin = data.get("tool_input") or {}

    def resolve(p):
        return os.path.realpath(p if os.path.isabs(p) else os.path.join(project, p))

    def inside(target, base):
        b = resolve(base)
        return target == b or target.startswith(b.rstrip(os.sep) + os.sep)

    if tool in ("Edit", "Write", "MultiEdit", "NotebookEdit"):
        p = tin.get("file_path") or tin.get("notebook_path")
        if not p:
            sys.exit(0)
        target = resolve(p)
        if any(inside(target, l) for l in legacy) and not any(inside(target, a) for a in allow):
            respond(
                "deny",
                "Modernisation guard: %s is legacy code and must not be modified. "
                "Write new code in the location chosen in step 2, or notes in .modernisation/. "
                "If this really is intended, a human adds the path to allowPaths in .modernisation/guard.json." % p,
            )

    if tool == "Bash":
        cmd = tin.get("command", "")
        for pattern, why in ASK_BASH:
            if re.search(pattern, cmd):
                respond("ask", "Modernisation guard: %s. Confirm that you want this." % why)

    sys.exit(0)


main()
