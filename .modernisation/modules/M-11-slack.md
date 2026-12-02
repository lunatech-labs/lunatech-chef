# M-11 Slack lunch reminders and button answers

**Purpose.** Remind users who have not answered, let them answer with a button, and keep `is_inactive` in line with Slack membership.

**Inventory items:** B-03, E-02, E-03, A-03, I-02, I-03.

| | |
|---|---|
| Inputs | Cron (default Mon+Tue 10:00 Europe/Amsterdam); Slack `users.list`; signed POST `/slack` with `payload` |
| Outputs | One DM per unanswered attendance in today..today+4 (legacy attachment with two buttons, value `{attendanceUuid}_{true|false}`); acknowledgement text replacing the DM |
| Side effects | Writes `users.is_inactive` (not in Slack = inactive, only when changed, skipped if Slack returns no emails, if `users.list` fails, and if no active user has an unanswered lunch in today..today+4: LunchReminderService.kt:30-34, D-29); updates `attendances.is_attending` on click |
| Dependencies | Slack Web API, M-08, M-02 |

**Notable behaviours.**
- Eligible: answer NULL, schedule not deleted, user active, not deleted, not opted out; no office filter (AttendancesForSlackbotService.kt:44-52).
- Sync only runs when at least one reminder is due (LunchReminderService.kt:30-34).
- `users.list` without pagination (SlackApiClient.kt:59-66). See D-11.
- Signature: HMAC-SHA256 `v0:{ts}:{body}`, 300 s window, constant-time compare, 401 on failure (SlackInteraction.kt:70-92). Other failures answer 200 with the error text.

**Source.** API/slackbot/*, API/routes/SlackInteraction.kt, API/persistence/services/AttendancesForSlackbotService.kt, API/schedulers/slackbot/*, API/config/SlackBotConfig.kt.

**Size.** Medium. Split line: reminder job vs interaction endpoint.
