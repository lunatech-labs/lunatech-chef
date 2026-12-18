# M-1-03 Users and authentication

Lane 1. Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`.

## Purpose
Know who is calling, whether they are admin, create the user on first login, and let users and admins manage a user's office and lunch opt-out.

## Inventory items
S-01, S-02, S-05, S-10, S-12, A-03, A-17, I-01.

## Inputs
- Bearer token on every call (`fe/redux/Axios.js:9-23`, read from sessionStorage `oidc.user:{REALMS_URL}:{CLIENT_ID}`).
- `GET /me`, `/users` CRUD (`api/routes/Me.kt:47`, `api/routes/Users.kt:37-86`).

## Outputs
- `GET /me`: `{isAdmin, uuid, name, emailAddress, officeUuid, optOutLunches}` (`api/routes/Me.kt:47-60`).
- 401 "Token is not valid or has expired" (`api/auth/KeycloakAuth.kt:72-74`), 403 "Administrator rights required" (`api/auth/AdminAuthorization.kt:27`).

## Side effects
- First `GET /me` for an unknown email: inserts the user and an unanswered attendance for every schedule dated today or later, in one transaction (`api/persistence/services/UsersService.kt:136-165`).
- `DELETE /users/{uuid}`: soft-deletes the user and all their attendances (`UsersService.kt:98-118`).
- In-memory cache of users by email, no expiry (`UsersService.kt:34-35`).

## Data
`users` (`name`, `email_address` unique case-sensitive V11, `office_uuid` nullable, `is_inactive`, `is_deleted`, `opt_out_lunches` V10). V12 dropped the dietary columns.

## Dependencies
Keycloak (I-01), M-1-01 and M-1-02 (enrolment), M-1-05 (sets `is_inactive`).

## Notable behaviours
- Token accepted when signature (JWKS, cached 10 keys / 24 h), issuer and audience match and `email_verified` is true and `email` present (`Application.kt:109-113,207-209`, `api/auth/KeycloakAuth.kt:53-57`).
- Admin = `"admin"` in the flat `roles` claim; a missing or malformed claim means not admin (`api/auth/KeycloakAuth.kt:37-43,55`).
- The user is found by email; until `/me` has run once, ownership checks fail (`api/auth/AdminAuthorization.kt:25`).
- Name is derived from the email: `john.doe@...` → "John Doe" (`UsersService.kt:168-173`).
- First-login enrolment covers all offices and ignores whether the schedule is deleted (`UsersService.kt:150-162`).
- A deleted user who logs in again is found by email and stays deleted; no new row (`UsersService.kt:52-59,136-141`).
- `PUT /users/{uuid}` changes only office and opt-out; a body without `optOutLunches` resets it to false (`api/routes/Users.kt:27-30`, `UsersService.kt:73-84`).
- Frontend: admin screens hidden unless `/me` said admin (`fe/components/auth/ProtectedRoutes.jsx:5`); a 401 logs out the Redux state but keeps the OIDC session (`fe/redux/Axios.js:32-38`); logout has no Keycloak end-session call (`fe/components/Main.jsx:179-184`).
- Users list hides inactive users unless toggled, sorted by name (`fe/components/admin/users/ListUsers.jsx:58-60`).

## Size
Backend ~450 lines, frontend ~600 lines. One unit.
