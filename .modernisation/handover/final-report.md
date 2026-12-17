# Final report: Lunatech Chef, Kotlin/Ktor to Rust (one page)

*2026-12-17. Written from the files; the figures are the ones of the gate reports.*

**Scope delivered.** The whole backend of Lunatech Chef rewritten in Rust (`chef-rs/`): all the API interfaces (A-01 to A-18) and the single-page-application fallback, the three scheduled jobs (recurrent lunches, monthly report mail, Slack reminders), the signed Slack callback, the report workbook, Keycloak authentication, CORS and the single-page-application serving, on the **same PostgreSQL database** (Flyway V1 to V12, no migration) and the same environment variables. The React frontend is unchanged. 18 delivery units, all merged. **Not switched yet:** the system has not run on Clever Cloud (step 4 is in progress: the runbook and the smoke tests are written, not rehearsed).

**Parity result.** The whole golden scenario, **202 steps, runs in one test through the real application**: **191 identical, 9 identical under signed masks, 2 accepted differences** (non-ASCII parameter names, steps 177 and 178), **0 differing**. 453 tests, 0 failed. Where a Java library's behaviour could not be read from the code, **the legacy's own code was run** (8 JVM oracle scripts, run on the legacy's own build: the Jackson decoders, the user-name rule, Quartz's fire times, POI's workbook, the mailer's recipients and session, the Slack signature, form and client): the Rust code is tested against what the legacy answers. Break-it checks (a deliberate change in the code, a test must fail) were run on every unit: several hundred changes in all, each caught by a test or shown equivalent in its unit report. CI (`chef-rs verify`) ran on pull request #982: success.

**Known defects.** **21 legacy defects kept on purpose** (ADR-001: reproduced, not fixed, so that parity stays provable), none added in step 3. Four are security-relevant and are the first thing to fix after go-live: D-1-14 (anyone signed in reads another person's attendances and sets any guest count), D-1-17 (a deleted user can still sign in), D-1-11 (database messages in error bodies), D-1-18 (logout does not end the Keycloak session). The improvement backlog has 28 items (`handover/improvement-release.md`).

**Hardening.** 0 known vulnerabilities after one fix (`lettre` patched, 5 advisories), the frontend's production dependencies 0; every route has the legacy's guard; secrets cannot be printed by a `Debug`; two unmaintained crates (`chrono`, `chrono-tz`) are accepted for go-live.

**Risks left open.**
1. **Nobody but the author reviewed any unit** (solo run, accepted at gates 2 and 3): the agents and the tests are the review. The decider who signs also built the work and is the business expert.
2. **Q-1-05 and Q-1-11 are unanswered**: which jobs are enabled in production, with which crons and recipients (the Rust service must start with the same flags), and the Slack token's type and scopes. They block the go/no-go.
3. **Nothing has run in staging or on Clever Cloud**: the image, the domain move, the real mail relay over TLS (never run), Slack over the real API, the rollback and its timing. `runbook.md` lists what must be rehearsed.
4. **No production baseline for performance**; the JWKS client has no timeout (F-4, a decision for the decider); the mail relay is reached with opportunistic STARTTLS, as the legacy does.
5. A handful of small behaviour differences outside the golden are accepted and listed (`gates/gate-3.md`, point 6).

**Estimate against actual.** The backlog estimated 25 to 42 working days for step 3 (marked "for delivery to confirm", no delivery lead named). The work took **4 calendar days** (2026-12-14 to 2026-12-17, 230 commits), done by one person directing Claude. The figures are not comparable: the estimate assumed a team of several people without an AI doing the typing.
