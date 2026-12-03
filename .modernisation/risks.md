# Risk register

Initial register, step 1 (2026-11-26). Owners are proposals until a human accepts them.

| ID | Risk | Impact | Likelihood | Mitigation | Proposed owner |
|---|---|---|---|---|---|
| RK-01 | Slack outbound (B-03, E-02) cannot be captured as golden data without calling real Slack (base URL hard-coded, SlackApiClient.kt:55). 2026-12-01: mitigated, captured on a test workspace; Slack rate limits make such runs flaky (D-28) | Parity of the reminders unproven | High | Stub Slack in the new system; compare with rules R-060..R-063 and legacy `SlackMessagesTest`; consider a supervised double run on a test Slack workspace in step 4 | Tech lead |
| RK-02 | Production behaviour depends on env vars we have not seen (cron overrides, recipients, JVM timezone/locale, override.conf) (Q-6) | Golden data captured locally may differ from production | Medium | Get the Clever Cloud env (names and non-secret values) from operations before gate 1. 2026-11-27: answer was "keep as legacy" (IB-22) but the values are still unknown, so the risk stays open | Operations |
| RK-03 | Monthly report semantics unclear (D-08, D-09, D-10), consumer unknown (Q-2) | Rebuilding a wrong report faithfully, or "fixing" it without sign-off | Medium | 2026-11-27 (Leonor): consumer is finance, NL only; keep the legacy report, review later (IB-19). Residual: nobody from finance has seen the golden workbook yet **Accepted** by Tanguy Serrand (tech lead and app owner) on 2026-12-01 at gate 1: Leonor's answer (keep the report as in the legacy, review in IB-19) is enough for the migration; finance not consulted. | PO / finance |
| RK-04 | Business answers rest on two people (Tanguy Serrand, tech lead and app owner; Leonor, client who built the legacy); many "don't know" answers in confirmation rounds | Scope and rules unconfirmed by users | High | Short session with an office manager and finance before gate 1 **Accepted** by Tanguy Serrand (tech lead and app owner) on 2026-12-01 at gate 1: the session did not take place; the migration goes ahead on the answers of these two people (inventory, rules, parity), finance not consulted (see RK-03). *Text corrected 2026-12-03: it was copied from RK-03 by mistake (gate 1 finding N-8).* | PO |
| RK-05 | Dates and timezones: SPA uses UTC, jobs use JVM zone, Slack uses Amsterdam (D-12, IB-07) | Off-by-one-day differences between old and new | Medium | Capture golden cases around midnight and at month end; pin zone in the parity suite | Tech lead |
| RK-06 | Golden data are relative to the capture day (legacy reads `LocalDate.now()` everywhere) | Expected outputs cannot be replayed on another day without normalisation | High | Dates masked as `D±n`; the new system must accept an injectable clock; re-capture if needed | Tech lead |
| RK-07 | Data in production may not match migrations or contain orphans hidden by mapper sentinels (IB-06) | Data migration surprises in step 4 | Medium | Ask for an anonymised schema + row counts; run integrity queries in step 4 | Operations |
| RK-08 | D-05 (stuck recurrent rules) and D-11 (Slack pagination) may already be hurting production silently | Users miss lunches; wrong inactive flags | Medium | Query production read-only for rules with past `next_date` and the count of inactive users (operations) | Operations |
| RK-09 | Single person knows the system; no business documentation | Knowledge loss | Medium | Context pack + rules reviewed by the business | PO |

## Cost of ownership (legacy)

Not measurable from the repository. Known facts: one Clever Cloud XS instance plus a PostgreSQL add-on (CLAUDE.md); dependencies are recent (Ktor 3, React 19, JDK 25) and maintained by dependabot (git log). Hosting cost, incident history and maintenance hours: ask operations.
