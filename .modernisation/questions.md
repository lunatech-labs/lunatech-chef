# Open questions

What the code cannot tell us and a person can. Also what one lane needs from another.

One section per lane. Write only in your own section, so that two people never edit the same lines. IDs carry the lane number: `Q-2-03` is the third question of lane 2. A question is answered by the person it is for (see `TEAM.md`, "Who can say yes"): whoever records the answer writes that person's name and the date, in the row, and changes nothing else.

## Lane 1

| ID | Question | For whom | Blocks | Answer (who, date) |
|---|---|---|---|---|
| Q-1-01 | Who holds the client seats for Lunatech Chef: decider, business expert, operations? | Matheo Brise (lead), to ask the app owner | Every rule confirmation, the parity table, every gate | Partly: decider = Matheo Brise (Matheo Brise, 2026-12-14). Business expert and operations still open |
| Q-1-02 | Which parts of the legacy cannot run locally (candidates: Slack lunch reminders, monthly report emails, Clever Cloud runtime and `JAVA_OPTS`), and which credentials would they use? | Operations / app owner | Golden dataset capture in step 1 (RK-1-03) | |
| Q-1-03 | How does this modernisation relate to the one on `origin/modernisation-trial` (Tanguy Serrand, gates 1–2 signed, Rust target)? Does it replace it, run alongside it, or reuse its step 1 findings? | Tanguy Serrand and the client's decider | Scope and step 2 decisions (RK-1-01) | |
| Q-1-04 | Inventory: which items are dead or out of scope? Candidates: `POST /attendances` (no frontend caller), `/loginUser` screen, the raw `GET /offices`, `/dishes`, `/menus`, `/schedules`, `/recurrentschedules` lists for non-admins, `GET /health-check`. Who depends on each batch and email (B-01, B-02, B-03, E-01)? Which manual workarounds exist? (`inventory.md`) | Business expert (Q-1-01) | Inventory confirmation, gate 1 | |
| Q-1-05 | Which of the three jobs are enabled in production, with which crons, time zone, locale and `EMAIL_RECIPIENTS`? Is production a single instance? | Operations (Q-1-01) | Parity of B-01..B-03, E-01; D-1-08, D-1-09 | |
| Q-1-06 | Review rules R-1-01 to R-1-26 (`rules.md`, lane 1): which are right, which are wrong? | Business expert (Q-1-01) | Rule sign-off, gate 1 | |
| Q-1-07 | Is there meant to be a deadline for changing an attendance (R-1-03)? Is "not answered" meant to look like "not joining" (R-1-02)? | Business expert (Q-1-01) | R-1-02, R-1-03 | |
| Q-1-08 | Should a new user be enrolled in lunches of every office, before they choose one (R-1-17, D-1-10)? Should opted-out users still get attendance rows (M-1-02)? | Business expert (Q-1-01) | R-1-17 | |
| Q-1-09 | D-1-14 lets any user read others' attendances and change guest counts through the API. Keep it as is until go-live, or fix it as a signed exception? | Decider (Q-1-01) | Disposition of D-1-14 | Keep D-1-14 until after go-live (Matheo Brise, decider, 2026-12-14) |
| Q-1-10 | Has the monthly report ever been sent with merged or missing lunches (D-1-07)? Does finance rely on the exact layout (sheet names, cell texts)? Which months should be golden cases (a month with two lunches a day, December/January)? | Business expert / finance (Q-1-01) | Golden dataset for F-01 / E-01 | |
| Q-1-11 | Is the Slack token a bot or a user token, which scopes, and roughly how many members does the workspace have (D-1-15)? | Operations / Slack admin (Q-1-01) | M-1-05 parity | |
| Q-1-12 | Why is Lunatech Chef being modernised, and what must the new system do better? The code shows a recent stack (Kotlin 2.4, JVM 25, React 19). | Decider (Q-1-01) | Step 2 decisions; cost-of-ownership note in `risks.md` | Target stack change, and a pilot of the modernisation method (Matheo Brise, decider, 2026-12-14) |
| Q-1-13 | Sign the parity table (`parity.md`), including the three PROPOSAL masks. Accept in writing the gap for outbound Slack (RK-1-05)? | Decider (Q-1-01) | Gate 1 | Parity table signed as is, all five masks accepted; outbound Slack gap accepted, with SlackMessagesTest and LunchReminderServiceTest as the reference and a configurable Slack URL in the new system (Matheo Brise, decider, 2026-12-14) |
