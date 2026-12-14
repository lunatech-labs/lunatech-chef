# A-06

Menus: create (including an empty dish list), list, replace the dish list (R-1-09), delete with cascade (R-1-13), Menu C created and deleted for D-1-19.

- **Captured:** 2026-12-14 against the legacy at baseline `aa5c15a`, local isolated stack, by `capture/run-legacy.sh` (see `../README.md`).
- **inputs/**: the request of each step (actor, method, path, body). **expected/**: the observed response (status, content type, body), normalised.
- Steps belong to ONE stateful scenario: replay all interfaces together in step order (`capture/last-capture.json`).
- **Cases the business should consider adding** (they pick, not us): see Q-1-10 and `../README.md`.
