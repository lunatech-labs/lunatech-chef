# M-02 Users: profile and employee administration

**Purpose.** A user sets their preferred office and opt-out; an admin lists, edits and deletes employees.

**Inventory items:** S-06, S-19, S-20, A-13, A-14, A-15, A-16, A-17.

| | |
|---|---|
| Inputs | `PUT /users/{uuid}` `{officeUuid?, optOutLunches}` (owner or admin); `DELETE /users/{uuid}` (admin) |
| Outputs | `GET /users`: non-deleted users ordered by name (admin) |
| Side effects | Delete = soft delete of the user and of **all** their attendances, past included (UsersService.kt:98-119) |
| Dependencies | M-01 (principal, cache eviction), attendances table |

**Notable behaviours.**
- Update changes only office and opt-out; name and email are never editable (UsersService.kt:73-84).
- `is_inactive` is only written by the Slack sync (M-11); the admin list hides inactive users unless "Show inactive" is ticked (FE/components/admin/users/ListUsers.jsx:58).
- The email of a deleted user can never be reused (unique index V11, lookup returns the deleted row). See D-01.

**Source.** API/routes/Users.kt, API/persistence/services/UsersService.kt:37-119, FE/components/UserProfile.jsx, FE/components/admin/users/*.

**Size.** Small.
