# Gate 1 review: Understand

- **Date prepared:** 2026-12-01
- **Prepared by:** Claude (evidence only), with an independent check by the `modernise-reviewer` agent. Claude does not sign gates.

## Exit criteria

| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | Inventory confirmed by a human; no in-scope item UNCONFIRMED | pass | `inventory.md`: 81/81 items CONFIRMED, each with a person and date (57 Tanguy Serrand questionnaire 2026-12-01; 21 Leonor walkthrough 2026-11-27; B-01..B-03 Tanguy Serrand 2026-11-26). The questionnaire and walkthrough records are not in the repo (finding 10) |
| 2 | Every in-scope module documented | pass | `modules/M-01..M-12`; every inventory item maps to a module (reviewer check 3) |
| 3 | Business rules reviewed by the business | pass, with caveat | `rules.md`: 34/34 CONFIRMED (27 Tanguy Serrand, app owner; 7 Leonor, role not recorded). Finance has not reviewed the report rules R-070..R-074 (RK-03); the planned session with an office manager and finance (RK-04) did not take place |
| 4 | Golden datasets for every in-scope interface, or gaps accepted in writing | **fail** | 80/81 covered. S-02 has no dataset, and the gaps in `golden/README.md` (S-02; B-03 edge cases D-11, D-28, deleted member; D-02, D-12, D-18) are proposals, accepted by nobody |
| 5 | Parity table signed | pass, with findings | `parity.md` signed by Tanguy Serrand, 2026-12-01. But the capture does not match it in five places (findings 3-6, 12): a signed comparison the data cannot support |
| 6 | Risk register present | pass | `risks.md` RK-01..RK-09 |
| 7 | Context pack layer 1 reviewed by the architect, the AI engineer and a client expert | **fail** | No review recorded for `context/01-system.md` |

Legacy untouched since baseline `098abd8`: yes (reviewer check 7: empty diff outside `.modernisation`, `.claude`, `CLAUDE.md`, `.gitignore`). Citations: 27 of 28 spot-checked correct, 1 imprecise.

## Findings from the independent review

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | blocking | Context pack layer 1 not reviewed | criterion 7 |
| 2 | blocking | Golden gaps not accepted in writing | `golden/README.md` Gaps table |
| 3 | important | Workbook bold header cells are required by the signed parity, but the capture never records bold | `capture.py:260` (`bold` never filled), `:273`; `parity.md:13` |
| 4 | important | Only `Content-Type` response headers are kept; parity only lets header order differ | `capture.py:178`; `parity.md:10` |
| 5 | important | Screens mask every weekday as `<weekday>`; parity allows only date and UUID masks, and this would hide a wrong-day bug like D-12 | `capture-screens.mjs:69`; `parity.md:17,33` |
| 6 | important | Slack normalisation drops more fields than "Slack IDs, timestamps", rewrites weekdays and masks the member email; documented in `golden/README.md`, not in `parity.md` | `capture.py:101-102,678-687`; `parity.md:16` |
| 7 | important | The Slack activity sync runs only if some active user has an unanswered lunch in D..D+4 and `users.list` succeeds; a returning user alone is never reactivated. Not in R-012, D-29 or M-11 | `LunchReminderService.kt:30-34` early return before `:49` |
| 8 | important | S-19 "show inactive" proves nothing: no user was inactive at screen capture, both texts are identical | `S-19/expected/admin-employees*.txt` |
| 9 | important | The test member's real email and Slack user id are in local, git-ignored logs (never committed) | `golden/capture/out/app-slack-runs.log`, `out/state.json` |
| 10 | important | Questionnaire and walkthrough records not in the repo; Leonor's role not stated | `improvement-backlog.md:36-40` cites Q12, Q16, Q22 |
| 11 | important | RK-04 "session with an office manager and finance before gate 1" not done; RK-03 finance has not seen the workbook; RK-04 text says "one person", dashboard says two | `risks.md:9-10`; `dashboard.md` |
| 12 | important | Signed parity table still holds an undecided item: week-number locale `en_NL` "or be decided" | `parity.md:41` |
| 13 | minor | A-02 `/health-check` is in no parity row | `parity.md:10,15,42` |
| 14 | minor | A-01 fully masked, so D-26 (reproduced in A-01) is not checked by parity | `parity.md:42`; `known-defects.md:34` |
| 15 | minor | Flyway citation should be `Application.kt:118`, not `:261` | `inventory.md:19` |
| 16 | minor | `known-defects.md` header says "none reproduced yet"; 7 are | `known-defects.md:5` |
| 17 | minor | The D-28 log line is no longer in the workspace (that log was overwritten) | `capture/out/` |
| 18 | minor | Stale texts: README capture date 2026-11-26 vs MANIFEST 2026-12-01; STATE log rule counts | `golden/README.md:3`; `STATE.md:48` |
| 19 | minor | Attendance snapshots sorted by random UUIDs, not business keys as `parity.md:11` says | `capture.py` `TABLES` |
| 20 | minor | R-003 example uses `jane.doe@lunatech.nl` (real company domain) | `rules.md:13` |
| 21 | minor | Untracked `.DS_Store` at repo root | `git status` |

Not checked by the reviewer: golden values against a live run, screenshot PNGs, the questionnaire and walkthrough sheet, module files beyond their inventory lines, the full backlog, all citations in `modules/`.

## Gaps and risks

- Two criteria fail (4 and 7). Both can be closed by people in a short session: accept the golden gaps in writing, and review `context/01-system.md` with the architect, the AI engineer and a client expert.
- Findings 3 to 6 and 12 mean the signed parity table and the capture disagree. Either the capture is fixed and re-run, or `parity.md` is changed and signed again. Left as is, the step 3 parity tests would compare less than what was signed.
- Findings 7 and 8 are gaps in the understanding of the Slack inactive flag (R-012).
- RK-03/RK-04: the business view rests on two people; finance has not seen the report.

## Decision

- **Options offered:** continue / adjust / stop
- **Chosen by:** Tanguy Serrand (tech lead and app owner), in the Claude Code session: **adjust**
- **Date:** 2026-12-01
- **Conditions or adjustments:** step 1 stays open. Before the gate is held again:
  1. Claude: make the capture match the signed parity table (workbook bold, response headers, weekday mask as `D+n` on screens, Slack fields and email mask listed in `parity.md`, week-number locale decided) or propose `parity.md` changes for re-signature; re-run the captures.
  2. Claude: correct R-012, D-29 and M-11 for the skipped-sync path; add a golden case with an inactive user on S-19.
  3. Claude: clean the local logs of the test member's email and Slack id; fix the minor findings 13-21.
  4. Tanguy Serrand: store or point to the walkthrough and questionnaire records, state Leonor's role.
  5. People: review `context/01-system.md` (architect, AI engineer, client expert) and record it; accept the remaining golden gaps in writing; decide on RK-03/RK-04 (finance review of the report).

## Answers given after the decision (Tanguy Serrand, 2026-12-01)

- Leonor's role: client; she built the legacy app. Recorded next to her answers.
- Answer records copied into the repo: `records/2026-11-27-walkthrough-leonor.md`, `records/2026-12-01-questionnaire-tanguy.md`.
- Parity changes (to be signed again): API headers all but `Date`, `Content-Length`, `Connection`, `Transfer-Encoding`; week numbers as legacy `en_NL`; Slack masks added; screens weekday as `<weekday D±n>`.
- Golden gaps: all accepted in writing, covered in step 3 by targeted tests (`golden/README.md`).
- RK-03 / RK-04: accepted, finance not consulted (`risks.md`).
- Context pack layer 1 reviewer: Tanguy Serrand alone. The criterion names the architect, the AI engineer and a client expert. Tanguy holds the first two hats; the client expert (Leonor) is not named as reviewer, so at the next gate this part is either done or stated as an accepted gap.

---

# Gate 1 review, second session

- **Date prepared:** 2026-12-02
- **Prepared by:** Claude (evidence only), with an independent check by the `modernise-reviewer` agent. Claude does not sign gates.
- **Evidence state:** commits 9461464, 1966aac, 687a9c7 (pushed to `modernisation-trial`).

## Exit criteria

| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | Inventory confirmed by a human; no in-scope item UNCONFIRMED | pass | `inventory.md`: 81/81 CONFIRMED, each against a record in `records/` (B-01..B-03 only in the `STATE.md` log) |
| 2 | Every in-scope module documented | pass | `modules/M-01..M-12` |
| 3 | Business rules reviewed by the business | pass, with caveat | `rules.md` 34/34 CONFIRMED (27 Tanguy Serrand, 7 Leonor). Finance has not seen R-070..R-074: accepted (`risks.md` RK-03) |
| 4 | Golden datasets, or gaps accepted in writing | pass, with caveat | 80/81; `golden/README.md:40` accepted in writing by Tanguy Serrand 2026-12-01. The D-29 case (returning user alone not reactivated) is planned as a step 3 test in `known-defects.md:37` but is not in the accepted gaps table |
| 5 | Parity table signed | pass, with findings | `parity.md:6,64-67`, signed again 2026-12-01. Capture now matches it (bold, headers, masks, sort, S-19), except N-2 and N-6 below |
| 6 | Risk register present | pass | `risks.md` RK-01..RK-09 |
| 7 | Context pack layer 1 reviewed by the architect, the AI engineer and a client expert | **fail** | `context/01-system.md:62`: reviewed by Tanguy Serrand (architect and AI engineer hats); client expert review not done and not accepted in writing |

Legacy untouched since baseline `098abd8`: yes (empty diff outside `.modernisation`, `.claude`, `CLAUDE.md`, `.gitignore`; clean tree). Citations: 27 spot-checked, 26 correct, 1 imprecise (R-050 cites `Attendances.kt:23`, which maps NULL to false; the three-state claim rests on migration V8).

Old findings: 15 of 21 closed, 4 partly (1 client review; 11 RK-04 text; 17 D-28 log lost, test planned; 18 stale texts), 2 closed with a remaining gap (4 headers, 19 sort tie). Conditions 1-4 closed; condition 5 partly (client expert review).

## New findings from the independent review

| # | Severity | Finding | Evidence |
|---|---|---|---|
| N-1 | blocking | Criterion 7: client expert review missing, no written acceptance | `context/01-system.md:62` |
| N-2 | important | A-47 `empty-month` captured without response headers, so the signed header rule cannot be checked there | `capture.py:529-532`; `A-47/expected/empty-month.json` |
| N-6 | important | As signed, every API response must carry `Server: Ktor/3.6.0`: a different stack or a Ktor upgrade fails about 130 cases on this alone | `parity.md:10,39`; golden `A-*` files |
| N-8 | minor | RK-04 acceptance text was copied from RK-03 (Claude's error) and does not address the two-person risk | `risks.md:10` |
| N-3 | minor | Stale texts: README `<weekday>` and "to be signed"; MANIFEST "baselineCommit" is HEAD; D-08 evidence says week 41 (now Week 45); dashboard still "waiting for gate" | `golden/README.md`, `MANIFEST.txt`, `known-defects.md:16`, `dashboard.md` |
| N-4 | minor | `en_NL` locale not pinned by the capture scripts (relies on the machine default) | `golden/capture/env.sh` |
| N-5 | minor | One attendance sort tie (same schedule and user twice); B-03 users sorted on the tester's real email before masking | `capture.py:221,225` |
| N-7 | minor | A-01 golden stores the local absolute path with the OS username | `golden/A-01/expected/root.json:2` |
| N-9 | minor | Signatures and fixes are in commits by the same author; the files cannot show which lines the human typed. Confirm in person | `git log` |

Not checked by the reviewer: a live run against the golden files; screenshot PNGs; the records against the original artifact; who typed the signatures; module files beyond M-11; the full backlog; year-boundary week numbers (only November 2026 captured).

## Gaps and risks

- Criterion 7 fails until Leonor reviews `context/01-system.md` or the signer accepts that gap in writing.
- N-6 is a decision, not a bug: keeping `Server` in the comparison ties the target to Ktor 3.6.0 before step 2 has chosen the stack.
- The business view rests on two people (RK-03, RK-04), accepted.

## Decision

- **Options offered:** continue / adjust / stop
- **Chosen by:** Tanguy Serrand (tech lead and app owner), in the Claude Code session: **adjust**
- **Date:** 2026-12-03
- **Answers given with the decision:**
  - Criterion 7: **gap accepted in writing** by Tanguy Serrand: no client expert reviewed `context/01-system.md` (layer 1); the review by Tanguy Serrand (architect and AI engineer hats) is the only one.
  - N-6: mask the `Server` response header (add it to the volatile headers). This changes `parity.md`, which must be signed again.
- **Conditions or adjustments:** step 1 stays open. Before the gate is held again:
  1. Claude: add `Server` to the volatile headers in `parity.md` and `capture.py` (N-6); write A-47 `empty-month` with its headers (N-2); pin the `en_NL` locale in the capture (N-4); break the attendance sort tie and sort users after masking (N-5); mask the local path in A-01 (N-7); recapture.
  2. Claude: fix the RK-04 text (N-8), the stale texts (N-3), the R-050 citation, and add the D-29 case to the accepted gaps table for Tanguy Serrand to confirm.
  3. Tanguy Serrand: sign `parity.md` again after the `Server` change.

---

# Gate 1 review, third session

- **Date prepared:** 2026-12-03
- **Prepared by:** Claude (evidence only), with an independent check by the `modernise-reviewer` agent. Claude does not sign gates.
- **Evidence state:** HEAD `9837433` (commits bc6c888, 45b5fdc, 9837433, pushed).

## Exit criteria

| # | Criterion | Result | Evidence |
|---|---|---|---|
| 1 | Inventory confirmed by a human; no in-scope item UNCONFIRMED | pass | `inventory.md`: all items CONFIRMED with person and record (B-01..B-03 only in the `STATE.md` log) |
| 2 | Every in-scope module documented | pass | `modules/M-01..M-12` |
| 3 | Business rules reviewed by the business | pass, with caveat | `rules.md` 34/34 CONFIRMED; two people only, finance not consulted (accepted, RK-03/RK-04) |
| 4 | Golden datasets, or gaps accepted in writing | pass | 80/81; gaps accepted in writing (`golden/README.md:40`); D-29 now captured (B-03 run 4) instead of left as a gap |
| 5 | Parity table signed | pass, with caveat | `parity.md:6,69-70`, third signature by Tanguy Serrand 2026-12-03; capture matches the signed masks. Text inconsistencies F-2, F-4 |
| 6 | Risk register present | pass | `risks.md` RK-01..RK-09, RK-04 text corrected |
| 7 | Context pack layer 1 reviewed by architect, AI engineer, client expert | pass, by accepted gap | Reviewed by Tanguy Serrand (architect, AI engineer hats); client expert review not done, **accepted in writing** by Tanguy Serrand 2026-12-03 (`context/01-system.md:62`, second session decision) |

Legacy untouched since baseline `098abd8`: yes. Earlier findings: N-1, N-2, N-6, N-8 and R-050 closed; N-4, N-5 closed with caveats; N-3, N-7 partly closed; N-9 open (cannot be closed from files). D-29 run 4 verified against `LunchReminderService.kt:31-34` and `AttendancesForSlackbotService.kt:50-52`: preconditions valid, member stays inactive, no `users.list` abort. 8/8 citations spot-checked correct.

## New findings from the independent review

| # | Severity | Finding | Evidence |
|---|---|---|---|
| F-1 | important | A compiled Python file (`capture.cpython-314.pyc`, created by a Claude smoke test) was committed and pushed; it contains the local absolute path with the OS user name. The old A-01 path also stays in the pushed history (`1966aac`) | `git ls-files`; commit `bc6c888` |
| F-2 | minor | The `<repo>` path mask and the tester-email mask apply to every interface in the code; `parity.md` lists them for A-01 and B-03 only | `capture.py:98-106`; `parity.md:46-55` |
| F-3 | minor | Stale dates and states: README "last capture 2026-12-01", parity "Captured 2026-12-01", known-defects header range, dashboard | `golden/README.md:34`; `parity.md:16-17`; `known-defects.md:5`; `dashboard.md` |
| F-4 | minor | `parity.md:39` lists the volatile headers without `Server` (lines 10 and 43 include it) | `parity.md:39` |
| F-5 | minor | Sort ties broken by `ctid` (physical order), not a business key; four tie groups remain, so step 3 must compare tied rows as a multiset | `capture.py:215-231`; `B-01/expected/after.db.json`, D-25 duplicate |
| F-6 | minor | MANIFEST records HEAD `687a9c7`, but the capture code that ran was committed afterwards in `bc6c888` | `MANIFEST.txt:4` |
| F-7 | minor | D-29 text says "5 open lunches"; 3 are inside D..D+4. The log line is local only | `known-defects.md:37` |
| N-9 | minor | Signature lines are in commits that also hold AI-written edits; confirm in person | `git log` |

Not checked: a live replay against the legacy (no parity suite yet); screenshot PNGs and the screen texts beyond a search; the app process locale (indirect evidence only) and the production locale (Q-6, RK-02); who typed the signatures; the records against the original artifact; modules other than M-11.

## Gaps and risks

- No criterion fails. Criterion 7 passes only by a written acceptance: no client expert reviewed the context pack.
- F-1 is a personal-data leak (OS user name in a local path) in the pushed branch. Removing the file is easy; removing it from history needs a history rewrite of a shared branch, which is the owner's call.
- The business view rests on two people; finance has not seen the report (accepted).

## Decision

- **Options offered:** continue / adjust / stop
- **Chosen by:** Tanguy Serrand (tech lead and app owner, signing for both sides), in the Claude Code session: **continue**. Gate 1 signed.
- **Date:** 2026-12-03
- **Accepted gaps:** criterion 7, no client expert review of `context/01-system.md` (accepted in writing 2026-12-03, second session); caveats of criteria 3 and 5 as listed above.
- **Conditions or adjustments:**
  - F-1: Tanguy Serrand chose to **rewrite the history** of `modernisation-trial` (drop the `.pyc`, mask the local path in every version of A-01) and force-push.
  - F-2..F-4, F-6, F-7: housekeeping by Claude, done with the gate record (editorial corrections to `parity.md`, no change in what is compared).
  - F-5: carried to step 3 (tied rows compared as a multiset).
- **After the decision:** history of `modernisation-trial` rewritten and force-pushed on 2026-12-03 (F-1). Commit hashes in this file, in `records/` and in `golden/MANIFEST.txt` were updated to the rewritten ones; contents are unchanged.
