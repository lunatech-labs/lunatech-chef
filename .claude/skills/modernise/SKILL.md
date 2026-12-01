---
name: modernise
description: Lunatech legacy modernisation with AI. Start here. Initialises the .modernisation/ workspace in the current repo, installs the modernisation agents and the guard that protects legacy code, shows the status of the four steps and their gates, and tells the human which step to run next. Use when the user wants to modernise, migrate or rewrite a legacy system.
argument-hint: "[init | status]"
---

# Lunatech legacy modernisation: entry point

**The AI does most of the typing. Humans make the calls.**

The rule behind everything: **same input, same preconditions, the new system gives the same observable output as the old one.** Every step, test and gate exists to prove this. What "observable" means is decided per project, in step 1.

## The four steps

| Step | Skill | What happens |
|---|---|---|
| 1. Understand | `/modernise-understand` | Inventory, rules, golden datasets, parity table, risks, first context pack |
| 2. Decide | `/modernise-decide` | Four decisions written as decision records, delivery backlog |
| 3. Build and prove | `/modernise-build` | Unit by unit rewrite, parity tests first, bugs kept and logged |
| 4. Switch | `/modernise-switch` | Data, switch, rollback, hardening, handover |

Each step ends with `/modernise-gate N`. Only a human can sign a gate.

## What init sets up

| Piece | Where | What it does |
|---|---|---|
| Workspace | `.modernisation/` | State, inventory, rules, parity table, golden datasets, decisions, gates |
| `modernise-scanner` agent | `.claude/agents/` | Read-only scan of one area of the legacy system, run in parallel in step 1 |
| `modernise-reviewer` agent | `.claude/agents/` | Independent read-only check of a unit or a gate, run before the human reviews |
| `modernise-target-architect` agent | `.claude/agents/` | Read-only guardian of the target architecture decided in step 2. Specialised by `/modernise-decide` |
| `modernise-target-stack` agent | `.claude/agents/` | Read-only specialist of the target technology and its migration traps. Specialised by `/modernise-decide` |
| Guard hook | `.claude/hooks/modernise-guard.py`, registered in `.claude/settings.json` | **Denies** writes to legacy code and **asks** before `git commit`, `git push` and destructive commands |
| Guard config | `.modernisation/guard.json` | Which paths are legacy, which stay writable |
| Baseline | `STATE.md` | The commit the legacy tree is compared against |
| Pointer | `CLAUDE.md` | Tells every session to read the context pack first |

## Operating rules (apply to every modernise-* skill)

1. **AI proposes, humans decide.** At every `HUMAN CHECKPOINT`, stop and ask with AskUserQuestion. Never sign a gate, approve a rule, or record "approved by" for a person unless they said so in chat.
2. **Never invent facts about the system.** Every claim cites `file:line`. What the code cannot tell you is marked `UNCONFIRMED` and put to a human.
3. **Write it down once, apply it everywhere.** Everything lives in `.modernisation/`, versioned with the code. Decisions are taken once and carried by every task brief.
4. **Keep the bugs.** Reproduce them, log them in `known-defects.md`, fix them after go-live. The only exception is a fix the client signed off, recorded as a documented exception.
5. **One variable at a time.** Same shape first, then evolve. Never change behaviour and migrate in the same step.
6. **Stay on the safe side of the world.** Never touch production, never send real emails or partner calls, never copy secrets or personal data into the repo. Never commit or push unless the user asks.
7. **Degraded output is a sizing signal.** If you drift, invent dependencies or forget a rule mid-task, stop and shrink the unit. Do not add more instructions.

Rules 4 and 6 are enforced by the guard hook as well as by these words. If the guard blocks something, do not look for a way around it: tell the user what you wanted to do and why.

## `init`

1. Check `.modernisation/STATE.md`. If it exists, do `status` instead.
2. Ask the user (AskUserQuestion, one round): project name, **path of the legacy code** in this repo (default: the repo root), legacy stack, and whether the legacy system can be run locally (yes, partly, no).
3. **Create the workspace** (templates are in the `templates/` folder next to this SKILL.md; assets are in `assets/`):

```
.modernisation/
  STATE.md            from templates/STATE.md
  guard.json          from assets/guard.json, with legacyPaths set to the answer above
  templates/          copy of the templates/ folder
  inventory.md        (step 1)
  modules/            one file per module or migration unit (step 1)
  rules.md            business rules (step 1)
  parity.md           what must be the same, what is free to differ (step 1)
  golden/             golden datasets, one folder per interface (step 1)
  known-defects.md    bugs kept on purpose (steps 1 and 3)
  risks.md            risk register (step 1)
  improvement-backlog.md  what to do after go-live, fed in every step (not in this migration)
  context/            the context pack: 01-system.md, 02-build.md, decisions/
  backlog.md          ordered migration units (step 2)
  briefs/             task briefs (step 3)
  runbook.md          switch and rollback runbook (step 4)
  retro.md            retrospective on the method and project, drafted at the end of step 4
  gates/              gate reports (all steps)
  dashboard.md        generated by status
```

4. **Install the agents.** Copy `assets/agents/modernise-scanner.md`, `modernise-reviewer.md`, `modernise-target-architect.md` and `modernise-target-stack.md` into `.claude/agents/`. The two target agents start generic and are specialised in step 2. If a file of that name exists and differs, show the difference and ask before overwriting.
5. **Install the guard.** Copy `assets/hooks/modernise-guard.py` to `.claude/hooks/modernise-guard.py`. Then register it in `.claude/settings.json`:
   - Read the existing file if there is one and keep everything in it.
   - Add this entry under `hooks.PreToolUse` (append to the array, do not replace it):
     `{"matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash", "hooks": [{"type": "command", "command": "python3 \"$CLAUDE_PROJECT_DIR/.claude/hooks/modernise-guard.py\""}]}`
   - Show the user the exact result and **ask before writing it**: it changes project settings.
   - Tell the user the hook takes effect in a new session: restart Claude Code in this repo, then run `/modernise status`, which checks that the guard works.
6. **Record the baseline.** If the repo is a git repository, put the output of `git rev-parse HEAD` in `STATE.md` under "Baseline commit" and note whether the working tree was clean (if not, say so: the reviewer cannot tell old changes from new ones). If it is not a git repository, write `none` and tell the user that the legacy-untouched check will be weaker.
7. Fill the rest of the `STATE.md` header with the answers. Set all four steps to `not started`.
8. Offer to append a short pointer to `CLAUDE.md` (create it if missing): "Modernisation project: read `.modernisation/context/` before any task; never modify legacy code; see `.modernisation/STATE.md` for the current step." Do it only if the user agrees.
9. Tell the user: restart Claude Code, then run `/modernise status`, then `/modernise-understand`.

## `status` (default when STATE.md exists)

1. Read `STATE.md` and the gate reports.
2. **Check the setup** and report each line as ok or missing:
   - the four agents exist in `.claude/agents/`; and, once gate 2 is signed, that the target agents are specialised (their profile blocks no longer say "Not specialised yet");
   - `.claude/hooks/modernise-guard.py` exists and `.claude/settings.json` registers it;
   - `.modernisation/guard.json` is valid JSON;
   - **self-test the guard:** pipe `{"tool_name":"Write","tool_input":{"file_path":"<a path inside legacyPaths and outside allowPaths>"}}` into the hook with `CLAUDE_PROJECT_DIR` set to the project and check that it answers `deny`. If the legacy path is the whole repo, use `zz-guard-selftest.txt` at the root. This writes nothing.
   If the guard is installed but not active in this session (restart needed), say so.
3. Compute, from the files, only what can be measured; say "not measurable yet" otherwise:
   - **Golden dataset coverage**: interfaces in `inventory.md` that have a folder in `golden/` with inputs and expected outputs, over all in-scope interfaces.
   - **Equivalence test pass rate**: run the parity test command recorded in `parity.md` (if any) and report passed over total. Do not run anything that touches external systems.
   - **Reconciliation variance**: latest figure from the variance report during a double run, if there is one.
4. Write `dashboard.md` with the three numbers, the setup check, the step table, open questions, top risks and the known-defects count.
5. Tell the user, in three lines: where the project is, what is blocking, and the exact next command to run.
