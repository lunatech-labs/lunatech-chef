# B-01

Recurrent job, one run after setup: R1 (due D+4) creates a lunch and moves to D+11; R2 (due today) is not picked (D-1-09); R3 (D+20) untouched; R4 on Menu C, deleted before the run, still creates a lunch on D+5 (D-1-19).

- **Captured:** 2026-12-14 against the legacy at baseline `aa5c15a`, local isolated stack, by `capture/run-legacy.sh` (see `../README.md`).
- **inputs/**: the request of each step (actor, method, path, body). **expected/**: the observed response (status, content type, body), normalised.
- Steps belong to ONE stateful scenario: replay all interfaces together in step order (`capture/last-capture.json`).
- **Cases the business should consider adding** (they pick, not us): see Q-1-10 and `../README.md`.
