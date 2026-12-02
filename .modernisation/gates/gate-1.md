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
