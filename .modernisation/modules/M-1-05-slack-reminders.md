# M-1-05 Slack lunch reminders

Lane 1. Paths: `api/` = `src/main/com/lunatech/chef/api/`.

## Purpose
Reminds people by Slack DM to answer for lunches in the coming days, lets them answer with a button, and keeps the "inactive" flag of users in line with Slack membership.

## Inventory items
B-03, A-02, I-02, I-03, E-02, E-03.

## Inputs
- Job `0 0 10 ? * MON,TUE` Europe/Amsterdam when `SLACKBOT_ENABLED` (`api/schedulers/slackbot/SBSchedulerTrigger.kt:12-30`, `application.conf:48-58`).
- Slack button callbacks on `POST /slack` (`api/routes/SlackInteraction.kt:118-170`).

## Outputs
- DM per unanswered attendance: salutation `Hello, LunchBot here. :robot_face: ...` and an attachment (Day, Where, Menu) with buttons `Yes, I'll be in <office>!` / `Nope.`, value `<attendanceUuid>_true|false`, callback id `<office>_<day>` (`api/slackbot/SlackMessages.kt:13-53`).
- Reply text: going / not going / error, linking `publicUrl` (default `https://lunch.lunatech.nl`) (`SlackMessages.kt:55-64`).

## Side effects
- Slack calls `users.list`, `conversations.open`, `chat.postMessage` (`api/slackbot/SlackApiClient.kt:59-101`).
- Sets `users.is_inactive` (`api/slackbot/LunchReminderService.kt:85-99`).
- Button click updates `attendances.is_attending` (`SlackInteraction.kt:147`).

## Dependencies
M-1-01 (attendances), M-1-03 (users), M-1-06 (config).

## Notable behaviours
- Window: Amsterdam today to today+4, inclusive (`LunchReminderService.kt:26-30`).
- Targets: attendance not answered, schedule not deleted, user not inactive, not deleted, not opted out (`api/persistence/services/AttendancesForSlackbotService.kt:44-52`).
- Nothing to remind → stop before contacting Slack, and the inactive sync does not run (`LunchReminderService.kt:31-34`).
- Empty `users.list` (or a Slack error) → stop (`LunchReminderService.kt:39-42`, `SlackApiClient.kt:61-64`).
- Email match is case-insensitive (`LunchReminderService.kt:44-50`); no Slack match → skip with a warning.
- Users not found among non-deleted Slack members become inactive; found again → active (`LunchReminderService.kt:90-99`).
- Reminders repeat at every run until answered; no "already reminded" record.
- Callback: HMAC-SHA256 `v0:{ts}:{body}`, 300 s window, empty secret refuses (`SlackInteraction.kt:70-92`); bad signature 401; every other problem answers 200 with the error text.
- `users.list` is not paginated (`SlackApiClient.kt:60`).

## Size
~400 lines. One unit. Golden data must be captured against a fake Slack, never the real workspace (RK-1-03).
