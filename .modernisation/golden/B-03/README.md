# B-03: Slack lunch reminders, outbound (also E-02, I-02)

**GAP.** Not captured. The Slack base URL is hard-coded to `https://slack.com/api` (`SlackApiClient.kt:55`), so the legacy cannot be pointed at a fake Slack without changing its code, and the real workspace must never be used (RK-1-03). Reference instead: `src/test/kotlin/com/lunatech/chef/api/slackbot/SlackMessagesTest.kt` and `LunchReminderServiceTest.kt`. The decider must accept this gap in writing (RK-1-05, Q-1-13).
