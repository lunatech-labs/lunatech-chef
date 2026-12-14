# A-08

Schedules: forbidden for normal users, two lunches same office and day (R-1-10), a lunch last month, move a date, delete, list after the cascades.

- **Captured:** 2026-12-14 against the legacy at baseline `aa5c15a`, local isolated stack, by `capture/run-legacy.sh` (see `../README.md`).
- **inputs/**: the request of each step (actor, method, path, body). **expected/**: the observed response (status, content type, body), normalised.
- Steps belong to ONE stateful scenario: replay all interfaces together in step order (`capture/last-capture.json`).
- **Cases the business should consider adding** (they pick, not us): see Q-1-10 and `../README.md`.
