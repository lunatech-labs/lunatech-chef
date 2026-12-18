---
name: modernise-understand
description: Step 1 of the Lunatech legacy modernisation. Reads the legacy code and produces the functional inventory, module summaries, business rules, golden datasets, parity table, risk register and first context pack, with human checkpoints. For a team, the lead first cuts the legacy into lanes (split), each person reads their own lane in parallel (lane), and the lead puts it together (consolidate). Run after /modernise init.
argument-hint: "[split | lane | consolidate]"
disable-model-invocation: true
---

# Step 1: Understand

Goal: a shared, accurate picture of what the system really does. Claude does the reading. People confirm, because the code does not say which features are dead, who depends on what, which workarounds exist, or what correct looks like.

## Operating rules
1. AI proposes, humans decide. At every `HUMAN CHECKPOINT` stop and ask the human. Never record approval for a person who did not give it in chat.
2. Never invent facts. Cite `file:line`. Mark what the code cannot tell you `UNCONFIRMED` and ask.
3. Write everything in `.modernisation/`. Never modify legacy code.
4. Keep the bugs: log them in `known-defects.md`, do not fix.
5. Never touch production, never send real emails or partner calls, never copy secrets or personal data into the repo.
6. If your output degrades (drift, invented dependencies), shrink the unit of work instead of adding instructions.
7. Write only what belongs to the person at the keyboard: their lane's modules and golden datasets, their `## Lane N` section of the registers. The inventory, the parity table and the risks are the lead's.
8. Work on a branch, never on the base branch. Propose a commit when a part is complete, push and open a pull request only when asked. Never approve or merge.

## Who does what

| Seat | In this step |
|---|---|
| Lead | Runs the census, drafts the inventory, cuts the lanes, confirms the inventory with the business, drafts the parity table and the risks, consolidates, prepares gate 1. Also reads a lane, the smallest |
| Owner (each person) | Reads the legacy paths of their lane: module summaries, rules, golden datasets, defects, questions |
| Reviewer (the next lane) | Checks a lane's pull request with `/modernise-review lane N` |
| Client | The business expert confirms the inventory, the rules and the golden cases. The decider signs the parity table and gate 1 |

Names, lanes and the review ring are in `.modernisation/TEAM.md`.

## Preconditions and which part to run
`.modernisation/STATE.md` must exist. If not, tell the user to run `/modernise init`. Find who is here: read `TEAM.md`, run `git config user.email`. Then, unless an argument says otherwise:

- No legacy paths in the "Lanes" table of `TEAM.md` yet: **split**. Only the lead runs it.
- The lanes exist and this person's lane is not merged into the base branch: **lane**.
- Every lane is merged and this person is the lead: **consolidate**.
- One person in `TEAM.md`: run split, lane and consolidate one after the other, on one branch.

## Split (the lead, with the whole team watching if possible)

Branch `understand/split`. Set step 1 to `in progress` in `STATE.md`.

### 1. Census
Measure before reading: files and lines per language (use `cloc` if installed, else `find` and `wc`), build system, entry points, database schema or ORM models, schedulers, queues, external calls, config. For anything beyond a small repo, delegate read-only scans in parallel to the `modernise-scanner` agent (one instance per area: web layer, APIs, batch and schedulers, data, integrations and files, emails and reports; name the paths of each area in the prompt) and keep only their conclusions. If the agent is not installed, tell the user to run `/modernise init` again, and fall back to the Explore subagent. Scanner output is a draft: spot-check at least five of its `file:line` citations yourself before using them. Record the census at the top of `inventory.md`.

### 2. Functional inventory, first draft
Fill `.modernisation/inventory.md` (template in `.modernisation/templates/inventory.md`): screens and pages, APIs, schedulers and batches, files in and out, integrations, emails and reports. One row per item, with source location, status `UNCONFIRMED`.

### 3. Cut the lanes
One lane per person. A lane is a set of legacy paths that can be read alone, with the inventory items whose source is in those paths.
- Cut by **business area**, not by technical layer, so that each person follows a behaviour from the screen or the file down to the data.
- Balance by size (lines from the census) and by risk. Give the lead the smallest lane: the lead also runs the sessions with the business and reviews.
- What several areas use (build files, configuration, schema, shared utilities) is listed as shared and read by the lead.
- Every legacy path is in exactly one lane, or in the shared list. Show what is left over, if anything.

**HUMAN CHECKPOINT: the lead confirms the cut.** Then write the "Lanes" table of `TEAM.md`, and check that each register has its `## Lane N` sections.

### 4. Share the split
Propose a commit and a pull request "Step 1: census, inventory draft and lanes". The lanes start when it is merged: everyone branches from it.

## Lane (each person, at the same time)

Branch `understand/lane-N`, cut from the base branch after the split is merged. Work only on the legacy paths of this lane. For a large lane, delegate read-only scans to the `modernise-scanner` agent, one instance per group of paths, and spot-check its citations.

### 5. Module summaries
For each module (or cluster that runs together) create `.modernisation/modules/M-<lane>-<nn>-<name>.md`: purpose, inputs, outputs, side effects, dependencies, notable behaviours, source paths. These are candidate migration units: the smallest cluster of legacy code whose behaviour can be verified alone against golden datasets and whose brief fits one working session. Note oversized ones and where they could be split (I/O boundaries, batch steps, screen transitions, data access layers).

### 6. Business rules
In your `## Lane N` section of `.modernisation/rules.md`: validations, calculations, branching, workflow transitions, in plain language a business person can read. Each rule has an ID (`R-<lane>-<nn>`), a source `file:line`, and one worked example. Mark anything you inferred rather than read as `UNCONFIRMED`.

### 7. Golden datasets
One folder per in-scope interface of this lane under `.modernisation/golden/<interface-id>/` with `inputs/`, `expected/` and a `README.md` saying how it was captured.
- If the legacy system can run locally: write capture scripts in `.modernisation/golden/capture/`, one file per interface, that replay inputs against the legacy and save outputs. Run them only on a local or test instance.
- If it cannot run: say exactly which anonymised samples are needed per interface, as questions for the client. Never ask for or store credentials or real personal data.
- Interfaces with no dataset are a **gap**. List them in the README of the interface folder.
- Suggest which cases the business should add: month end, edge cases, known bugs. The business picks, you do not.

### 8. What you find on the way
- A bug: your section of `known-defects.md` (`D-<lane>-<nn>`: behaviour, impact, where it lives). Never fixed.
- Something worth improving later (debt, performance, security, data quality, dead features): your section of `improvement-backlog.md` (`IMP-<lane>-<nn>`), never into the migration scope.
- What the code cannot tell and a person can: your section of `questions.md` (`Q-<lane>-<nn>`), addressed to that person.
- Something that belongs to another lane, a missing inventory row, a doubt about the parity table: a question addressed to that lane's owner or to the lead. Never an edit of their file.

### 9. Hand the lane to its reviewer
Print the numbers of the lane: modules written, rules written (and how many `UNCONFIRMED`), interfaces with a golden dataset over interfaces of the lane, defects and questions logged, and what was not read. Run the `modernise-reviewer` agent on the lane (name the lane number) and fix what it finds. Propose a commit, then a push and a pull request "Lane N: <areas>". Name the reviewer from the review ring of `TEAM.md` and tell them the command: `/modernise-review lane N`.

## Meanwhile, the lead with the client

On the lead's own branch (`understand/lane-1` or `shared/...`), while the lanes are being read:

**HUMAN CHECKPOINT: confirm the inventory.** Present it grouped, then ask in rounds of up to four questions: which items are dead or out of scope; who or what depends on each batch, file and integration; which manual workarounds exist around the system; what "correct" looks like for the critical interfaces. Update statuses to `CONFIRMED`, `DEAD` or `OUT` only from the answers of the business expert, and write down who answered. If the business expert is not at the keyboard, the questions go to `questions.md` addressed to them, and the lead records their answers when they come.

**Parity table.** Start from `.modernisation/templates/parity.md`, adapt it to the interface types of this project, add project-specific masks.

**HUMAN CHECKPOINT: sign off the comparison rules.** Ask what must be identical and what is free to differ, interface type by interface type. A test nobody signed off proves nothing. Record the signatory only if they confirm in chat. Ask the person with the proof hat to review the table before it is signed.

**Risks.** `.modernisation/risks.md`: initial risk register (risk, impact, mitigation, owner) and a short cost-of-ownership note for the legacy if the data exists.

## Consolidate (the lead, when every lane is merged)

1. Read the four registers across the lanes. Route every open question to the person it is for and list the ones that block gate 1. Check that no ID appears twice and that every in-scope inventory item has a module and either a golden dataset or a listed gap.
2. `.modernisation/context/01-system.md`: layer 1 of the context pack, **what the system does**: plain-language overview, users and stakeholders, glossary, census, pointers to inventory, modules, rules, data dictionary, golden datasets. Short, with links, not copies.
3. Update `STATE.md` (step 1 `waiting for gate`, one milestone line) and print the three numbers: items in inventory (confirmed, unconfirmed, dead), interfaces with golden datasets over in-scope interfaces, rules written. Propose a commit and a pull request. Tell the lead the next command is `/modernise-gate 1`.

**Exit criteria for the gate:** inventory confirmed by a human; every in-scope module documented; every lane reviewed by someone who is not its owner; rules reviewed by the business; golden datasets for every in-scope interface (or the gaps accepted in writing); parity table signed; risk register present; context pack layer 1 reviewed.
