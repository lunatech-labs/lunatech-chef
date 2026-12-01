---
name: modernise-understand
description: Step 1 of the Lunatech legacy modernisation. Reads the legacy code and produces the functional inventory, module summaries, business rules, golden datasets, parity table, risk register and first context pack, with human checkpoints. Run after /modernise init.
argument-hint: "[focus area, optional]"
disable-model-invocation: true
---

# Step 1: Understand

Goal: a shared, accurate picture of what the system really does. Claude does the reading. People confirm, because the code does not say which features are dead, who depends on what, which workarounds exist, or what correct looks like.

## Operating rules
1. AI proposes, humans decide. At every `HUMAN CHECKPOINT` stop and ask with AskUserQuestion. Never record approval for a person who did not give it in chat.
2. Never invent facts. Cite `file:line`. Mark what the code cannot tell you `UNCONFIRMED` and ask.
3. Write everything in `.modernisation/`. Never modify legacy code.
4. Keep the bugs: log them in `known-defects.md`, do not fix.
5. Never touch production, never send real emails or partner calls, never copy secrets or personal data into the repo. Never commit or push unless asked.
6. If your output degrades (drift, invented dependencies), shrink the unit of work instead of adding instructions.

## Who does what

Claude drafts and reads. People own the judgement; name the person at every checkpoint.

| Who | In this step |
|---|---|
| Client sponsor | Gate 1: is the scope right? |
| Client decision owner | Signs the scope and the parity table |
| Client business experts | Confirm the inventory, choose the golden cases, sign the rules |
| Client tech contact | Gives access to code, schemas and sample data |
| PO | Runs the inventory confirmation with users, keeps the inventory current, sends out-of-scope ideas to `improvement-backlog.md` |
| Senior engineer (tech lead hat, also AI engineer hat and, on the Lunatech side, PO and mentor when the team lead) | Confirms scope, drafts the parity table, verifies Claude's summaries |
| Medior engineer | Directs the analysis of a group of modules |
| Junior engineer | Notes, checks file and line citations, writes rules and capture scripts, logs bugs, always paired with a senior |
| QA (shared across projects) | Reviews the tests the AI wrote and the capture scripts |
| Engineer with the DevOps hat | Sets up the local capture environment |
| Delivery lead | Confirms Discovery scope and estimate; the only one who quotes numbers |
| Scrum master | Cadence, schedules the user sessions |

## Preconditions
`.modernisation/STATE.md` must exist. If not, tell the user to run `/modernise init`. Set step 1 to `in progress`.

## 1. Census
Measure before reading: files and lines per language (use `cloc` if installed, else `find` and `wc`), build system, entry points, database schema or ORM models, schedulers, queues, external calls, config. For anything beyond a small repo, delegate read-only scans in parallel to the `modernise-scanner` agent (one instance per area: web layer, APIs, batch and schedulers, data, integrations and files, emails and reports; name the paths of each area in the prompt) and keep only their conclusions. If the agent is not installed, tell the user to run `/modernise init` again, and fall back to the Explore subagent. Scanner output is a draft: spot-check at least five of its `file:line` citations yourself before using them. Record the census at the top of `inventory.md`.

## 2. Functional inventory
Fill `.modernisation/inventory.md` (template in `.modernisation/templates/inventory.md`): screens and pages, APIs, schedulers and batches, files in and out, integrations, emails and reports. One row per item, with source location, status `UNCONFIRMED`.

**HUMAN CHECKPOINT: confirm the inventory.** Present it grouped, then ask in rounds of up to four questions: which items are dead or out of scope; who or what depends on each batch, file and integration; which manual workarounds exist around the system; what "correct" looks like for the critical interfaces. Update statuses to `CONFIRMED`, `DEAD` or `OUT` only from the user's answers, and write down who answered. Open items go to `STATE.md` open questions.

## 3. Module summaries
For each module (or cluster that runs together) create `.modernisation/modules/<id>.md`: purpose, inputs, outputs, side effects, dependencies, notable behaviours, source paths. These are candidate migration units: the smallest cluster of legacy code whose behaviour can be verified alone against golden datasets and whose brief fits one working session. Note oversized ones and where they could be split (I/O boundaries, batch steps, screen transitions, data access layers).

## 4. Business rules
Write `.modernisation/rules.md`: validations, calculations, branching, workflow transitions, in plain language a business person can read. Each rule has an ID (`R-001`), a source `file:line`, and one worked example. Mark anything you inferred rather than read as `UNCONFIRMED`.

## 5. Golden datasets
One folder per in-scope interface under `.modernisation/golden/<interface-id>/` with `inputs/`, `expected/` and a `README.md` saying how it was captured.
- If the legacy system can run locally: write capture scripts in `.modernisation/golden/capture/` that replay inputs against the legacy and save outputs. Run them only on a local or test instance.
- If it cannot run: ask the user for anonymised samples from production and say exactly what you need per interface. Never ask for or store credentials or real personal data.
- Interfaces with no dataset are a **gap**. List them in the README of `golden/`.
- Suggest which cases the business should add: month end, edge cases, known bugs. The business picks, you do not.
Every bug you notice goes to `known-defects.md` (behaviour, impact, where it lives). Every other thing worth improving later (debt, performance, security, data quality, dead features) goes to `improvement-backlog.md`, never into the migration scope.

## 6. Parity table
Start from `.modernisation/templates/parity.md`, adapt it to the interface types of this project, add project-specific masks.

**HUMAN CHECKPOINT: sign off the comparison rules.** Ask what must be identical and what is free to differ, interface type by interface type. A test nobody signed off proves nothing. Record the signatory only if they confirm in chat.

## 7. Risks and context pack
- `.modernisation/risks.md`: initial risk register (risk, impact, mitigation, owner) and a short cost-of-ownership note for the legacy if the data exists.
- `.modernisation/context/01-system.md`: layer 1 of the context pack, **what the system does**: plain-language overview, users and stakeholders, glossary, census, pointers to inventory, modules, rules, data dictionary, golden datasets. Short, with links, not copies.

## 8. Wrap up
Update `STATE.md` (step 1 `waiting for gate`) and print the three numbers: items in inventory (confirmed, unconfirmed, dead), interfaces with golden datasets over in-scope interfaces, rules written. Tell the user the next command is `/modernise-gate 1`.

**Exit criteria for the gate:** inventory confirmed by a human; every in-scope module documented; rules reviewed by the business; golden datasets for every in-scope interface (or the gaps accepted in writing); parity table signed; risk register present; context pack layer 1 reviewed.
