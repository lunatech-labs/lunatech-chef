# M-12 Platform shell

**Purpose.** Everything the features run inside: server bootstrap, config, database migrations, error handling, CORS, SPA serving, health check, the frontend shell.

**Inventory items:** A-01, A-02, S-22, S-23, census items.

| | |
|---|---|
| Inputs | `application.conf` + env vars + optional `override.conf` |
| Outputs | HTTP server on Netty, SPA from `frontend/build` |
| Side effects | Flyway migrate at boot (Application.kt:118,261); Quartz scheduler start (Application.kt:145,213-216) |

**Notable behaviours.**
- StatusPages answers only IllegalArgumentException and DateTimeParseException (400 with message); any other exception gets no explicit response (Application.kt:183-193). See D-02.
- Jackson with JavaTimeModule and timestamps not disabled: dates on the wire are arrays `[y,m,d]`, the SPA depends on this (FE/components/shared/Functions.js:1-30). Responses pretty-printed.
- CORS any host (Application.kt:170-180).
- Health check checks nothing (routes/HealthCheck.kt:9).
- SPA: routing in FE/components/Main.jsx:408-443, admin guard client-side (FE/components/auth/ProtectedRoutes.jsx), filters persisted in localStorage (FE/redux/LocalStorageKeys.js).

**Source.** API/Application.kt, API/config/*, API/persistence/Database.kt, DBEvolution.kt, RES/*, FE/App.jsx, FE/index.jsx, FE/components/Main.jsx, FE/components/shared/*, FE/redux/ConfigureStore.js.

**Size.** Medium; it is the scaffold, built first in step 3.
