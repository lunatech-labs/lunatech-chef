# M-01 Authentication and user provisioning

**Purpose.** Verify the Keycloak token on every call, decide admin, and create a user the first time they log in.

**Inventory items:** S-01, S-02, S-03, A-04, I-01.

| | |
|---|---|
| Inputs | Bearer access token (JWKS signature, issuer `jwt.issuer`, audience `jwt.clientId`), claims `email`, `email_verified`, `roles` |
| Outputs | `ChefPrincipal(user?, email, isAdmin)`; `GET /me` returns `{isAdmin, uuid, name, emailAddress, officeUuid ("" if null), optOutLunches}` |
| Side effects | First `GET /me`: inserts a user (name from email local part) and one attendance (NULL) per schedule with `date >= today`, in one transaction |
| Dependencies | Keycloak JWKS, UsersService (by-email cache), schedules table |

**Notable behaviours.**
- `email_verified` must be exactly true, `email` must be present, else 401 "Token is not valid or has expired" (API/auth/KeycloakAuth.kt:53-54, 72-74).
- Admin = `roles` claim contains `admin`; missing claim = not admin (KeycloakAuth.kt:37-43, 55).
- Unknown (not provisioned) user: GETs work, ownership checks fail closed with 403 (AdminAuthorization.kt:25).
- Lookup by email is cached in-process forever and does not filter deleted users (UsersService.kt:30-59). See D-01.
- Concurrent first login: insert fails on the unique email index, the code re-reads (UsersService.kt:136-141).
- SPA: oidc-client-ts, session in sessionStorage, token read on every axios call, 401 dispatches logout (FE/redux/Axios.js:9-38). Logout does not end the Keycloak session (FE/components/Main.jsx:179-184).

**Source.** API/auth/*, API/routes/Me.kt, API/persistence/services/UsersService.kt:20-59,121-172, API/Application.kt:109-113,207-209, FE/index.jsx, FE/redux/Axios.js, FE/components/auth/*, FE/redux/users/UsersActionCreators.js:16-69.

**Size.** Fits one session. Split line if needed: backend verification vs SPA login flow.
