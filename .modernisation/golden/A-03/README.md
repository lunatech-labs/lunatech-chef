# A-03

`GET /me`: no token, first login (provisioning and enrolment), second call, deleted user logging in again (D-1-17), a dev-realm user with an unverified email (token issued, API answers 401), and anonymous calls to five endpoints (401).

- **Captured:** 2026-12-14 against the legacy at baseline `aa5c15a`, local isolated stack, by `capture/run-legacy.sh` (see `../README.md`).
- **inputs/**: the request of each step (actor, method, path, body). **expected/**: the observed response (status, content type, body), normalised.
- Steps belong to ONE stateful scenario: replay all interfaces together in step order (`capture/last-capture.json`).
- **Cases the business should consider adding** (they pick, not us): see Q-1-10 and `../README.md`.
