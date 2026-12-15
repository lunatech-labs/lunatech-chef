# Leonor: monthly report change (2026-12-08)

Message from Leonor (client, built the legacy), relayed in the Claude Code session by Tanguy Serrand on 2026-12-08, verbatim:

> little note: I just pushed a modification to the lunch app. The current monthly report was assuming that each office only organizes a single lunch per week (because this week lunatech has actually organized two lunches the report was not differentiating between those two days.) I guess just make sure your feature parity, for the monthly report, differentiates clearly the lunches per day, each day can have internal and external attendees, and, finally, each week is on a separate sheet.

The change is legacy commit `62686cc` ("Update the report to support more than one lunch, per week, at the same office"), merged to `master` and `production` as `aa5c15a` (PR #980). It was merged into `modernisation-trial` on 2026-12-08, and it is the new legacy baseline.

What it means for the migration (see R-070, R-072, D-08, M-10):
- one sheet per week (unchanged);
- one block per office and day, sorted by city then date, each with internal attendees, external attendees and a total;
- two lunches at the same office on the same day still share one block, with the first lunch's guests (D-08, kept). A golden case covers it (`rotterdam-prev-a2`).

**2026-12-15:** Tanguy Serrand reported that Leonor no longer works at Lunatech and cannot be reached. The reply drafted on 2026-12-08 (two lunches at the same office on the same day still share one block, D-08) was not sent. The decision stands: D-08 is kept (ADR-001) and reviewed after go-live (IB-19).
