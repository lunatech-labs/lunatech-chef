-- Read-only sanity checks of the shared database (step 4, `data-migration.md`). Run BEFORE the
-- switch, right AFTER it and after a rollback, with the same `psql` and compare the three outputs:
--   psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f .modernisation/smoke/db-sanity.sql
-- It never writes. STAGING COPY first; on production only by the person who owns the go-live.
\echo '== schema version (the Rust service refuses to start unless it is 12)'
SELECT max(version::int) AS latest_version, count(*) FILTER (WHERE NOT success) AS failed_migrations
FROM flyway_schema_history WHERE version IS NOT NULL;

\echo '== row counts (they must not drop between two runs)'
SELECT 'offices' AS tbl, count(*) AS n FROM offices
UNION ALL SELECT 'dishes', count(*) FROM dishes
UNION ALL SELECT 'menus', count(*) FROM menus
UNION ALL SELECT 'schedules', count(*) FROM schedules
UNION ALL SELECT 'recurrent_schedules', count(*) FROM recurrent_schedules
UNION ALL SELECT 'users', count(*) FROM users
UNION ALL SELECT 'attendances', count(*) FROM attendances
UNION ALL SELECT 'external_attendances', count(*) FROM external_attendances
ORDER BY 1;

\echo '== live rows (not soft-deleted)'
SELECT 'schedules' AS tbl, count(*) FILTER (WHERE NOT is_deleted) AS live, count(*) FILTER (WHERE is_deleted) AS deleted FROM schedules
UNION ALL SELECT 'users', count(*) FILTER (WHERE NOT is_deleted), count(*) FILTER (WHERE is_deleted) FROM users
UNION ALL SELECT 'attendances', count(*) FILTER (WHERE NOT is_deleted), count(*) FILTER (WHERE is_deleted) FROM attendances;

\echo '== answers (NULL is "not answered", R-1-02)'
SELECT count(*) FILTER (WHERE is_attending IS NULL) AS not_answered,
       count(*) FILTER (WHERE is_attending) AS yes,
       count(*) FILTER (WHERE is_attending = false) AS no
FROM attendances WHERE NOT is_deleted;

\echo '== invariants: each of these must return 0 rows'
\echo '-- an attendance whose lunch or user does not exist'
SELECT a.uuid FROM attendances a LEFT JOIN schedules s ON s.uuid = a.schedule_uuid LEFT JOIN users u ON u.uuid = a.user_uuid
WHERE s.uuid IS NULL OR u.uuid IS NULL;
\echo '-- a guest count that is negative (a smallint cannot overflow; negative is accepted by the legacy but never written by the application)'
SELECT uuid, attendances_count FROM external_attendances WHERE attendances_count < 0;
\echo '-- two users with the same email (the unique index of V11 forbids it)'
SELECT email_address, count(*) FROM users GROUP BY email_address HAVING count(*) > 1;

\echo '== information (may return rows): a lunch with more than one guest row (no unique key, D-1-07)'
SELECT schedule_uuid, count(*) FROM external_attendances GROUP BY schedule_uuid HAVING count(*) > 1;
