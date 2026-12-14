#!/usr/bin/env python3
"""Modernisation guard: a PreToolUse hook for Claude Code and GitHub Copilot (CLI, cloud agent, VS Code).

Turns three rules of the Lunatech modernisation method from text into enforcement:

1. Legacy code is never modified. Edit, Write, MultiEdit and NotebookEdit calls that
   target a legacy path are denied, unless the path is also in allowPaths.
2. Shared history moves only with a human saying yes. A commit on a protected branch,
   every push, every pull request merge and every destructive command in Bash are sent
   to the user for confirmation.
3. A commit on a work branch is let through without a question, so that work is saved
   and shared early. It is local and can be undone; publishing it (push) still asks.

Active only when .modernisation/guard.json exists in the project. Without it the hook
does nothing. Limit: it sees the file tools and the Bash command text. A shell command
that writes to a legacy path through a redirect is not caught, which is why the
modernise-reviewer agent also diffs the legacy tree against the baseline commit.

Configuration (.modernisation/guard.json):
  legacyPaths        paths, relative to the project, that must not be modified
  allowPaths         paths inside a legacy path that may still be written
                     (.modernisation, .claude and CLAUDE.md by default, plus the new-code
                     location once step 2 has chosen it)
  protectedBranches  branches that move by pull request only: a commit there asks first.
                     Default ["main", "master"]; init adds the base branch. ["*"] asks
                     before every commit on any branch (the behaviour of kit 0.1).
"""
import json
import os
import re
import subprocess
import sys

# "git", then any global options (git -C dir, git -c key=value, git --no-pager ...), then
# the subcommand. Without this, "git -C elsewhere push" would not be recognised as a push.
_ARG = r"""(?:"[^"]*"|'[^']*'|[^\s"'])+"""  # one shell word, quoted parts included
_GLOBAL = (
    r"(?:\s+(?:-[Cc]\s*" + _ARG
    + r"|--(?:git-dir|work-tree|namespace)(?:=|\s+)" + _ARG
    + r"|--[a-zA-Z][\w-]*(?:=" + _ARG + r")?"
    + r"|-[a-zA-Z]\b))*"
)
GIT = r"\bgit" + _GLOBAL + r"\s+"
END = r"(?![\w-])"

ASK_BASH = [
    (GIT + r"push" + END, "git push publishes work"),
    (r"\bgh\s+pr\s+merge\b", "merging a pull request is a person's decision"),
    (GIT + r"reset\s+--hard\b", "git reset --hard discards changes"),
    (GIT + r"clean" + END, "git clean deletes untracked files"),
    (GIT + r"checkout\s+--\s", "git checkout -- discards changes"),
    (GIT + r"restore" + END, "git restore discards changes"),
    (r"\brm\s+-[a-zA-Z]*[rR]", "recursive delete"),
]

COMMIT = GIT + r"commit" + END

# A commit is let through only when the command cannot have moved to another branch or
# another repository first. Anything that could have is treated as "branch unknown",
# and the guard asks: being too broad here only costs a confirmation.
MOVES = (
    r"\bgit\b[^|;&\n]*\b(checkout|switch|worktree)\b"
    r"|(?:^|\s)-C\s*\S|--git-dir|--work-tree|\bGIT_(?:DIR|WORK_TREE)="
    r"|\b(?:cd|pushd)\s"
)

DEFAULT_PROTECTED = ["main", "master"]


def respond(decision, reason):
    # Copilot reads the top-level fields, Claude Code reads hookSpecificOutput.
    print(
        json.dumps(
            {
                "permissionDecision": decision,
                "permissionDecisionReason": reason,
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": decision,
                    "permissionDecisionReason": reason,
                }
            }
        )
    )
    sys.exit(0)


def current_branch(cwd):
    """Name of the branch checked out in cwd, or None (detached HEAD, not a repository, git missing)."""
    try:
        out = subprocess.run(
            ["git", "symbolic-ref", "--short", "-q", "HEAD"],
            cwd=cwd,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            universal_newlines=True,
            timeout=5,
        )
    except Exception:
        return None
    return out.stdout.strip() or None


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
    protected = cfg.get("protectedBranches")
    if not isinstance(protected, list):
        protected = DEFAULT_PROTECTED
    # Claude Code and Copilot PascalCase events: tool_name / tool_input.
    # Copilot camelCase events: toolName / toolArgs (a JSON string or an object).
    tool = data.get("tool_name") or data.get("toolName") or ""
    tin = data.get("tool_input")
    if tin is None:
        tin = data.get("toolArgs")
    if isinstance(tin, str):
        try:
            tin = json.loads(tin)
        except Exception:
            tin = {"command": tin}
    tin = tin or {}
    # Copilot runtime tool names, mapped to the Claude names used below.
    tool = {"edit": "Edit", "create": "Write", "bash": "Bash", "powershell": "Bash"}.get(tool, tool)

    def resolve(p):
        return os.path.realpath(p if os.path.isabs(p) else os.path.join(project, p))

    def inside(target, base):
        b = resolve(base)
        return target == b or target.startswith(b.rstrip(os.sep) + os.sep)

    if tool in ("Edit", "Write", "MultiEdit", "NotebookEdit"):
        p = tin.get("file_path") or tin.get("path") or tin.get("filePath") or tin.get("notebook_path")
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
        if re.search(COMMIT, cmd):
            cwd = data.get("cwd") or project
            branch = None
            if not re.search(MOVES, cmd) and inside(resolve(cwd), project):
                branch = current_branch(cwd)
            if branch is None:
                respond("ask", "Modernisation guard: git commit records work, and the branch could not be told. Confirm that you want this.")
            if "*" in protected or branch in protected:
                respond(
                    "ask",
                    "Modernisation guard: this commits on '%s', which moves by pull request only. "
                    "Confirm only for the set-up commit or if you work alone; otherwise commit on a work branch." % branch,
                )
        for pattern, why in ASK_BASH:
            if re.search(pattern, cmd):
                respond("ask", "Modernisation guard: %s. Confirm that you want this." % why)

    sys.exit(0)


main()
