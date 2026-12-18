---
name: modernise
description: Lunatech legacy modernisation with AI. Start here. Initialises the .modernisation/ workspace in the current repo for one person or a team of up to four, installs the modernisation agents and the guard that protects legacy code, shows the board (the four steps and their gates, who owns what, what waits for review) and tells the person at the keyboard what to do next. Use when the user wants to modernise, migrate or rewrite a legacy system.
argument-hint: "[init | status | team]"
---

# Lunatech legacy modernisation: entry point

**The AI does most of the typing. Humans make the calls.**

The rule behind everything: **same input, same preconditions, the new system gives the same observable output as the old one.** Every step, test and gate exists to prove this. What "observable" means is decided per project, in step 1.

## The four steps

| Step | Skill | What happens | How a team splits it |
|---|---|---|---|
| 1. Understand | `/modernise-understand` | Inventory, rules, golden datasets, parity table, risks, first context pack | The lead cuts the legacy into lanes, one per person; each person reads their own |
| 2. Decide | `/modernise-decide` | Four decisions written as decision records, delivery backlog | One person prepares each decision; one session decides |
| 3. Build and prove | `/modernise-build` | Unit by unit rewrite, parity tests first, bugs kept and logged | The pilot together, then one unit per person at a time |
| 4. Switch | `/modernise-switch` | Data, switch, rollback, hardening, handover | One part per person |

Every piece of work is checked with `/modernise-review` by someone who did not write it. Each step ends with `/modernise-gate N`. Only a human can sign a gate.

## Working as a team

The kit works for one person and is built for three or four. Everything about people is in `.modernisation/TEAM.md`.

- **Seats.** One **lead** owns the shared files, cuts and assigns the work and prepares the gates. Everyone is an **owner** of their own work and a **reviewer** of someone else's. The client has a **decider**, a **business expert** and **operations**.
- **Lanes.** Each person has a lane number: a set of legacy paths in step 1, units in step 3, a part in step 4. IDs carry it (`D-2-07`) and the shared registers have one section per lane, so two people never write the same lines.
- **Flow.** Branch from the base branch, work, push, pull request, review by someone else, merge. The author never accepts their own work.
- **One person.** Nothing to cut and nobody to review. Everything else is the same, and every gate report says that the work had no independent human review.

**First, who is here.** Every modernise-* skill starts the same way: read `.modernisation/TEAM.md`, run `git config user.email`, and find the person at the keyboard, their lane and their seat. If nobody matches, ask who they are; the lead adds people with `/modernise team`. Record a decision only when the person who holds that seat states it in this chat. A checkpoint that belongs to someone else becomes a row in your lane's section of `questions.md`, addressed to them, and you carry on with what does not depend on it.

## Operating rules (apply to every modernise-* skill)

1. **AI proposes, humans decide.** At every `HUMAN CHECKPOINT`, stop and ask the human. Never sign a gate, approve a rule, accept a unit or record "approved by" for a person unless that person said so in this chat.
2. **Never invent facts about the system.** Every claim cites `file:line`. What the code cannot tell you is marked `UNCONFIRMED` and put to a human.
3. **Write it down once, apply it everywhere.** Everything lives in `.modernisation/`, versioned with the code. Decisions are taken once and carried by every task brief.
4. **Keep the bugs.** Reproduce them, log them in `known-defects.md`, fix them after go-live. The only exception is a fix the client signed off, recorded as a documented exception.
5. **One variable at a time.** Same shape first, then evolve. Never change behaviour and migrate in the same step.
6. **Stay on the safe side of the world.** Never touch production, never send real emails or partner calls, never copy secrets or personal data into the repo.
7. **Degraded output is a sizing signal.** If you drift, invent dependencies or forget a rule mid-task, stop and shrink the unit. Do not add more instructions.
8. **Write only what belongs to the person at the keyboard.** Their units, their modules, their section of the registers. Shared files (`TEAM.md`, "What is yours, what is shared") change only in the lead's session or in a `shared/...` pull request the lead approves. Something wrong in someone else's file is a question for them.
9. **Share early, never on the base branch.** Work on a branch. Propose a commit when a piece of the work is complete and commit when the person says yes. Push and open a pull request only when they ask. Never commit on the base branch after the set-up commit, never approve a pull request, never merge one: those are a person's clicks.

Rules 4, 6 and 9 are enforced by the guard hook as well as by these words. If the guard blocks something, do not look for a way around it: tell the user what you wanted to do and why.

## `init`

Run once, by the lead.

1. Check `.modernisation/STATE.md`. If it exists, do `status` instead.
2. Ask the user in chat, one subject at a time:
   - **The project:** name, **path of the legacy code** in this repo (default: the repo root), legacy stack, and whether the legacy system can be run locally (yes, partly, no).
   - **The team:** name and git email of each person, up to four (the person at the keyboard is the lead unless they say otherwise), and the client's decider, business expert and operations contact if known. More than four people is more than one team: say so and ask how they split.
   - **The base branch:** the branch every pull request targets. If the legacy code is the repo root, this is the legacy's own repository: propose a new branch `modernisation`, so that the legacy's default branch never receives our commits (a push there may build or deploy the legacy). If the repo was made for the modernisation, propose its default branch.
3. **Create the workspace** (templates are in the `templates/` folder next to this SKILL.md; assets are in `assets/`):

```
.modernisation/
  TEAM.md             from templates/TEAM.md: people, seats, review ring, who can say yes, lanes
  STATE.md            from templates/STATE.md
  guard.json          from assets/guard.json, with legacyPaths set to the answer above and the base branch added to protectedBranches
  .gitignore          one line: dashboard.md
  templates/          copy of the templates/ folder
  inventory.md        scope, kept by the lead (step 1)
  parity.md           what must be the same, what is free to differ, kept by the lead (step 1)
  risks.md            risk register, kept by the lead (step 1)
  rules.md            business rules, one section per lane (step 1)
  known-defects.md    bugs kept on purpose, one section per lane (steps 1 and 3)
  questions.md        open questions, one section per lane (all steps)
  improvement-backlog.md  what to do after go-live, one section per lane (all steps)
  modules/            one file per module (step 1)
  golden/             golden datasets, one folder per interface (step 1)
  context/            the context pack: 01-system.md, 02-build.md, decisions/
  backlog.md          units, order, owners and reviewers, kept by the lead (step 2)
  briefs/             one file per unit: brief, report, review (step 3)
  runbook.md          order of the day and go/no-go checklist, kept by the lead (step 4)
  runbook/            switch.md and rollback.md, one per part (step 4)
  retro.md            retrospective on the method and project, drafted at the end of step 4
  gates/              gate reports (all steps)
  dashboard.md        the board, generated by status, never committed
```

   Create `rules.md`, `known-defects.md`, `questions.md` and `improvement-backlog.md` from their templates now, with one `## Lane N` section per person in `TEAM.md`.
4. **Install the agents.** (On GitHub Copilot, `install-copilot.sh` already put the agents in `.github/agents/` and the guard in `.github/hooks/`: skip steps 4 and 5, and check them in `status`.) Copy `assets/agents/modernise-scanner.md`, `modernise-reviewer.md`, `modernise-target-architect.md` and `modernise-target-stack.md` into `.claude/agents/`. The two target agents start generic and are specialised in step 2. If a file of that name exists and differs, show the difference and ask before overwriting.
5. **Install the guard.** Copy `assets/hooks/modernise-guard.py` to `.claude/hooks/modernise-guard.py`. Then register it in `.claude/settings.json`:
   - Read the existing file if there is one and keep everything in it.
   - Add this entry under `hooks.PreToolUse` (append to the array, do not replace it):
     `{"matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash", "hooks": [{"type": "command", "command": "python3 \"$CLAUDE_PROJECT_DIR/.claude/hooks/modernise-guard.py\""}]}`
   - Show the user the exact result and **ask before writing it**: it changes project settings.
6. **Record the baseline.** If the repo is a git repository, put the output of `git rev-parse HEAD` in `STATE.md` under "Baseline commit" and note whether the working tree was clean (if not, say so: the reviewer cannot tell old changes from new ones). If it is not a git repository, write `none`, tell the user that the legacy-untouched check will be weaker, and that a team needs a repository to work together.
7. Fill the rest of the `STATE.md` header with the answers, the base branch and the kit version (first line of `.claude/skills/modernise/VERSION`, or `unknown`). Set all four steps to `not started`.
8. Offer to append a short pointer to `CLAUDE.md` (create it if missing): "Modernisation project: read `.modernisation/TEAM.md` and `.modernisation/context/` before any task; never modify legacy code; see `.modernisation/STATE.md` for the current step." Do it only if the user agrees.
9. **Share it. HUMAN CHECKPOINT.** A workspace that is not committed cannot be used by a second person. Propose the set-up commit: create the base branch if needed, add `.modernisation/`, `.claude/` (skills, agents, hook, `settings.json`; never `settings.local.json`) and `CLAUDE.md`, commit as "Modernisation workspace: set-up", then push. It is the only commit ever made directly on the base branch. If the lead says no, say plainly that nobody else can start until it is shared.
10. Tell the lead what comes next: restart Claude Code so the hook is active, then `/modernise status`; each teammate fetches the base branch, starts Claude Code in the repo and runs `/modernise status`; a repository administrator protects the base branch (snippet at the end of `TEAM.md`); then `/modernise-understand`.

## `team`

For the lead, on a branch `shared/team`, ending with a proposed pull request: add or remove a person, change a seat, a hat or the review ring, move a lane, a unit or a part to someone else. A new person gets the next free lane number and their `## Lane N` section in the four registers. A lane number is never reused: the IDs it produced stay.

A workspace made with kit 0.1 has no `TEAM.md`, no `questions.md` and no base branch. `team` moves it to this layout without rewriting anything: create `TEAM.md` and `questions.md` (the open questions of `STATE.md` go there, under lane 1, with their numbers), record the base branch and `protectedBranches`, and add the lane sections below what the registers already hold. Existing IDs keep their form.

## `status` (default when STATE.md exists)

1. Find who is here (above). Read `STATE.md`, `TEAM.md`, `backlog.md`, the unit files and the gate reports.
2. **Check the setup** and report each line as ok or missing:
   - the four agents exist in `.claude/agents/`; and, once gate 2 is signed, that the target agents are specialised (their profile blocks no longer say "Not specialised yet");
   - `.claude/hooks/modernise-guard.py` exists and `.claude/settings.json` registers it;
   - `.modernisation/guard.json` is valid JSON and protects the base branch;
   - **self-test the guard:** pipe `{"tool_name":"Write","tool_input":{"file_path":"<a path inside legacyPaths and outside allowPaths>"}}` into the hook with `CLAUDE_PROJECT_DIR` set to the project and check that it answers `deny`. If the legacy path is the whole repo, use `zz-guard-selftest.txt` at the root. This writes nothing;
   - the workspace is committed and the current branch is not the base branch with uncommitted work on it.
   If the guard is installed but not active in this session (restart needed), say so.
3. **See everyone's work.** Run `git fetch` (it only reads; if it fails, say that the board shows this checkout only). List the remote branches named `understand/`, `decide/`, `unit/`, `switch/` or `shared/` that are not merged into the base branch, with the author and date of their last commit. For each `unit/` branch read the status table of its unit file on that branch (`git show <branch>:.modernisation/briefs/<unit>.md`).
4. Compute, from the files, only what can be measured; say "not measurable yet" otherwise:
   - **Golden dataset coverage**: interfaces in `inventory.md` that have a folder in `golden/` with inputs and expected outputs, over all in-scope interfaces.
   - **Equivalence test pass rate**: run the verify command recorded in `parity.md` (if any) and report passed over total. Do not run anything that touches external systems.
   - **Reconciliation variance**: latest figure from the variance report during a double run, if there is one.
   - **Review queue**: the work that is `in review`, with its reviewer and how long it has waited since its last commit.
5. **Check the team rules** and report each breach by name: a review waiting more than one working day; a person with more than one unit `in progress`; a unit started before its dependencies were accepted on the base branch; an owner who is also the reviewer; the same ID twice in a register; an in-scope inventory item that belongs to no unit (once the backlog exists).
6. Write `dashboard.md`: the four numbers, the setup check, the step table, one line per person (lane, what they own, its status, what waits for their review), the breaches, open questions by the person they are for, top risks and the known-defects count. It is generated: never commit it.
7. Tell the person at the keyboard, in three lines: where the project is, what is blocking, and the one thing to do next, chosen in this order: a review that waits for them (`/modernise-review ...`); their own work that was sent back; their work in progress; the next unit or lane assigned to them whose dependencies are accepted; otherwise, ask the lead for work.
