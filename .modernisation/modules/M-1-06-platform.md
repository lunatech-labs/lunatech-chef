# M-1-06 Platform: build, configuration, schema, serving, cross-cutting HTTP

Lane 1 (shared paths, read by the lead). Paths: `api/` = `src/main/com/lunatech/chef/api/`.

## Purpose
Everything the business modules stand on: build and deploy, configuration, schema migrations, the HTTP pipeline (CORS, errors, JSON), Quartz, and serving the React app.

## Inventory items
A-01, A-19, B-04, I-05; the cross-cutting behaviour of every API.

## Build and deploy
- Gradle Kotlin DSL, Kotlin 2.4.20, JVM 25, Ktor plugin 3.6.2, sources in `src/main` (`build.gradle.kts:4-26`).
- `buildAll` = `assemble` + frontend `npm ci` / `npm run build` (`build.gradle.kts:89-119`); `devRun` = `composeUp` + `run` (`:93-108`).
- Clever Cloud: build `buildAll installDist`, fallback run goal `run` (`clevercloud/gradle.json:2-8`); real run command `CC_RUN_COMMAND` (CLAUDE.md; not in the repo).
- Local: Postgres 18 and Keycloak 26.8 with realm import (`docker-compose.yml:1-21`, `dockerdev/keycloak/lunatech-realm.json`).

## Configuration
`application.conf` with env overrides, then `include "override.conf"` last (`application.conf:74`). Notable keys: DB `POSTGRESQL_ADDON_*`, pool 5; JWT `JWK_PROVIDER`, `JWK_ISSUER`, `JWT_CLIENT_ID`; mailer `MAILPACE_SMTP_SERVER`, `MAILPACE_API_KEY` (user and password), `SENDGRID_PORT`; three job flags and crons; Slack token and signing secret. `MailerConfig` is always loaded (`Application.kt:105`).

## HTTP pipeline
- CORS any host, methods POST/PUT/DELETE/OPTIONS + defaults, headers Content-Type and Authorization (`Application.kt:170-180`).
- StatusPages: only `IllegalArgumentException` and `DateTimeParseException` → 400 with the message; other exceptions get no explicit response (`Application.kt:183-194`).
- Routes catch every exception and answer 400 with the message (e.g. `api/routes/Schedules.kt:71-73`), except `POST /offices`, which serialises the exception object (`api/routes/Offices.kt:45`).
- Jackson with `JavaTimeModule`, indented output; dates as arrays (`Application.kt:196-201`).
- SPA: `GET /` reads `frontend/build/index.html` by relative path; `singlePageApplication` fallback (`Application.kt:225-257`).
- `GET /health-check` answers 200 without touching the DB (`api/routes/HealthCheck.kt:9`).

## Quartz
RAMJobStore, 3 threads (`quartz.properties:2-7`); jobs registered only if enabled (`Application.kt:146-168`); started on `ApplicationStarted` (`:213-216`); not shut down on stop (`:217-220`). Each instance fires every job.

## Schema
Flyway V1-V12, default config, at startup (`api/persistence/DBEvolution.kt:8-9`). Hikari pool, max lifetime 5 min (`api/persistence/Database.kt:11-18`). Ktorm mappers turn NULLs into defaults (zero UUID, "", false, `LocalDate.now()`) (`api/persistence/schemas/Utils.kt:5-8`; the date fallback is in `schemas/Schedules.kt:24` and `schemas/RecurrentSchedules.kt:28`). Data dictionary: see the module files M-1-01 to M-1-05 and `mig/`.

## Logging
Console, MDC user, level `LOGLEVEL` (`src/main/resources/logback.xml:1-13`).

## Size
Not a migration unit on its own: becomes the scaffold of the target (step 2/3).
