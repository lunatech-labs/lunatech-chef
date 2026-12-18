# CORS

The legacy's CORS answers (Ktor CORS plugin, `Application.kt:170-180`). Added 2026-12-14 at the decider's request (ADR-002 amendment 2), so the Rust service's custom CORS middleware has a reference.

- **Steps 122-129**, appended at the end of the scenario so that earlier step numbers do not move. Steps 001-121 were byte-identical before and after this re-capture.
- **Expected outputs:** the status, the body and the CORS-related response headers (`access-control-*`, `vary`, `allow`; names in lower case).
- **Cases:**
  - allowed preflights for PUT (with the `authorization` and `content-type` headers) and for DELETE: 200, with sorted allow lists and `max-age 86400`;
  - refused preflights for PATCH and for an unknown header: 403, no CORS headers;
  - a simple GET with an `Origin`: `allow-origin *`, also on a 401;
  - a PATCH with an `Origin`: 403;
  - a GET without an `Origin`: no CORS headers.
- **Captured:** 2026-12-14 against the legacy at baseline `aa5c15a`, by `capture/run-legacy.sh`.
- **Owner unit:** U-00a.
