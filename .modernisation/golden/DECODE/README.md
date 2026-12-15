# DECODE

How the legacy reads request input end to end: the Ktor receive gate (Content-Type, charset, empty and `null` bodies), Netty query decoding (case-insensitive names, empty values, the first value wins, `+`, `;`, bad `%` escapes), query parameters overriding path parameters, and Kotlin `toInt` on query values. Added 2026-12-15 for U-00d, with the lead's agreement, next to the JShell oracle of pure library rules (`chef-rs/crates/chef/tests/fixtures/jvm/`).

- **Steps 130-178**, appended after step 129 (165-178 added later the same day: a bad `%` in the query answers **400 before authentication on every call that matches a route**, the SPA's GET catch-all included (165, 169-171, 173, 176); a call that matches no route keeps its 404 or 405 (172, 174, 175); query names `uuıd` and `uuİd` are found by `parameters["uuid"]` (177, 178), through Ktor's open-addressing case-insensitive map; a Content-Type list keeps its last item; a quoted charset is accepted). They were **captured on 2026-12-15**, after the scenario of steps 001-129 had been replayed that day (`manifest.json`). The signed files of steps 001-129, captured 2026-12-14, were **not** replaced: the re-run's versions of them were discarded, because 16 of them are date-dependent (for example the lunch on the 10th of last month).
- **Cases are day-independent.** Lists are filtered from today, and the report is for January 2023. So `D±n` here is relative to the capture day and replays on any day.
- **Masks.** The 400 texts are framework texts (Ktor, Jackson, JDK): only the status is compared (`parity.md`, framework and JVM-parse masks). The statuses, the 200 bodies and the effects (read-backs 143 and 145) are compared exactly.
- **Step 159** sends the UUID with its dashes percent-encoded (`pathEncoding` in the input).
- **Reports (160, 164):** the workbook is compared by its cells, as for A-18.
- **Captured** against the legacy at baseline `aa5c15a`, by `capture/run-legacy.sh`, on the isolated local stack.
- **Owner unit:** U-00d.
