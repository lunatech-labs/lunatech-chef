# A-18

Report download, decoded from base64 (D-1-05) and dumped cell by cell: forbidden for normal users, the month of D+1 (S5 has 4 guests and nobody joining, so it is absent: D-1-20), the previous month, an empty month (`No attendants`), missing parameters, the previous month again after the normal user was deleted (one attendee fewer: D-1-21), and after a duplicate attendance (no change: `selectDistinct` collapses it). Covers F-01 and E-04.

- **Captured:** 2026-12-14 against the legacy at baseline `aa5c15a`, local isolated stack, by `capture/run-legacy.sh` (see `../README.md`).
- **inputs/**: the request of each step (actor, method, path, body). **expected/**: the observed response (status, content type, body), normalised.
- Steps belong to ONE stateful scenario: replay all interfaces together in step order (`capture/last-capture.json`).
- **Cases the business should consider adding** (they pick, not us): see Q-1-10 and `../README.md`.
