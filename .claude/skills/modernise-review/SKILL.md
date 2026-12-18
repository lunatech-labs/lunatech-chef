---
name: modernise-review
description: Review of someone else's work in a Lunatech legacy modernisation, a lane of step 1, a unit of step 3, a part of step 4 or a change to a shared file. Run by the reviewer, never by the author. Fetches the work, runs the independent checks and the proof again, walks the reviewer through the checklist and records their verdict, accepted or sent back. Claude prepares; the reviewer decides.
argument-hint: "<unit id | lane N | part | branch>"
disable-model-invocation: true
---

# Review by someone who did not write it

Goal: a second person who can say, with their name on it, that the evidence holds. The reviewer agent is a first read. It never replaces the person, and neither of them replaces the client's signature on a mask, a decision or a gate.

## Operating rules
1. **The author never accepts their own work.** If the person at the keyboard wrote it, run the checks as a self-check and stop before the verdict.
2. Report evidence, not impressions. A finding names a file and a line, or a command and its output.
3. **Do not fix what you review.** A finding goes back to the owner. The only thing the reviewer writes is the "Review" section of the unit file.
4. Never modify legacy code, never touch production or real external systems, never run against real data.
5. **Claude never approves and never merges a pull request.** The verdict is recorded only as the reviewer states it in this chat. The approval on GitHub and the merge are a person's clicks.
6. Do not soften a failure. Say what was not checked, so that an acceptance is not over-read.

## Who does what

| Seat | In a review |
|---|---|
| Reviewer | Runs this skill, looks at the evidence, gives the verdict |
| Owner | Answers the findings on their branch |
| Lead | Approves anything that touches a shared file. Takes a second look where `TEAM.md` says so: high-risk units, each person's first two units, what a junior accepted, one review in three |
| Proof hat | Is the reviewer for any change to `parity.md` |

## 1. Find the work and the people
Find who is here (`.modernisation/TEAM.md`, `git config user.email`). Run `git fetch`. From the argument, find the branch: `unit/<id>-...` for a unit, `understand/lane-N` for a lane, `switch/<part>` for a part, or the branch named. Read who owns it (the unit file on that branch, or the "Lanes" table of `TEAM.md`) and who is meant to review it (`backlog.md`, or the review ring).

If the person at the keyboard is the owner, or the author of the commits on that branch, say so: they may run the checks below on their own work, but the verdict belongs to the named reviewer. If they are not the named reviewer but someone else on the team, go on and write down that the reviewer changed.

## 2. Get the work
If the working tree is not clean, stop: the reviewer commits their own work first, or reviews in a second clone. Otherwise ask, then check out the branch. List what it changes against the base branch (`git diff --stat <base>...HEAD`).

## 3. Independent checks by the agents
Run the `modernise-reviewer` agent on the work (name the unit id or the lane number). For a unit, also run in review mode the target agent that did not build it. Keep their findings as they are.

## 4. Run the proof again
For a unit or a part: run the unit's parity tests and then the verify command from `parity.md`, locally. Report passed over total and compare with the owner's report. A result the reviewer did not see run is the owner's claim, not evidence. For a lane there is nothing to run: go to the checklist.

## 5. Walk the checklist with the reviewer
Show each point with its evidence and ask the reviewer what they see. They look; Claude does not answer for them.

**A unit (step 3)**
1. Every claim about the legacy cites `file:line`. Open five: how many hold?
2. Legacy code is untouched (`git diff --stat <baseline> -- <legacy paths>`).
3. The tests compare old and new at the agreed level, with the signed masks only. No mask added or widened, no change to `parity.md`, no expected golden file changed without a dated reason in its README.
4. The cases: which rule paths of the unit have no case? Is that acceptable?
5. Every difference is classified. Nothing is marked flaky, skipped or ignored.
6. Known defects touched by the unit are reproduced and logged, not fixed.
7. Break-it check, once more: change one thing in the new code, see a test go red, undo it.
8. The code follows the standards on the last file as well as the first. No dependency, method or API that does not exist.
9. Only this unit's files changed: no shared file, nobody else's section of a register.
10. The report says what was not run.

**A lane (step 1)**
1. Open five citations from the modules and the rules: how many hold?
2. Read one module summary end to end next to its code. Would someone who never saw this code understand what it does?
3. Each rule can be read by a business person and has a worked example. What was inferred is marked `UNCONFIRMED`.
4. Every inventory item of the lane has a module. Every interface has a golden dataset or a listed gap, and a README saying how it was captured. No secret, credential or real personal data in the golden files.
5. Bugs are logged, not fixed. Legacy code is untouched.
6. Only the lane's files and its sections of the registers changed.

**A part of step 4, or a change to a shared file**
1. It follows the decision record it implements. Name the ADR.
2. Scripts say in their header that they are for staging or local use. Nothing reaches production or a real external system.
3. Nothing is recorded as rehearsed, timed or signed that a person did not report.
4. A change to `parity.md` carries the decider's signature, and the reviewer is the proof hat.

## 6. Verdict
**HUMAN CHECKPOINT.** Ask the reviewer: **accepted**, or **sent back** with the findings that must be fixed.

- **A unit:** write the "Review" section of the unit file (reviewer and date, whether they ran the proof themselves, the agents' verdict, the findings, the verdict in their words) and set the status to `accepted` or `sent back`. Propose a commit on the unit's branch and a push, so that the verdict travels with the unit.
- **A lane, a part, a shared change:** there is no unit file. Give the reviewer the findings and the verdict as text to put in the pull request.

Then tell the reviewer what is left for people: approve the pull request on GitHub, or request changes; tell the owner. The owner merges once the approval is there and CI is green. If `TEAM.md` asks for a second look by the lead on this work (a high-risk unit, one of the owner's first two, a review by a junior), say so: it comes before the merge.

Go back to the reviewer's own branch when the review is done.
