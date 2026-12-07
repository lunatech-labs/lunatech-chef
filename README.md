# Lunatech Chef API

This project implements a web application for the planning of meals at the Lunatech offices.

Only users with a Lunatech email address can login to the application.
The login was integrated with Lunatech Keycloak.

This codebase hosts both the backend and the frontend of the application.

### Tech stack

Backend in [Kotlin](https://kotlinlang.org/) with [Ktor framework](https://ktor.io/docs/welcome.html)
and [Ktorm ORM framework](https://www.ktorm.org/).

Frontend in [ReactJs](https://react.dev/) with [ReduxJs](https://redux.js.org/)
and [React Router](https://reactrouter.com/en/main).

Depends on a [Postgres DB](https://www.postgresql.org/) and uses DB evolutions by [Flyway](https://flywaydb.org/).

### How to use Lunatech-chef

Lunatech-chef is available at https://lunch.lunatech.nl

A **normal user** is able to:

- see future planned meals date and location
- signup / unsign for a meal
- see who else signed up for meals
- in the profile, a user can choose to opt-out all meals, which means the user will not receive a lunch-bot message.

An **admin user** is able to also do the meal planning, access monthly reports, a list of all employees
and configure how many external people, to Lunatech, have had lunch on a certain day.
This feature is available in "Who's joining" "External attendees" section.

The meal planning requires the following to be created, in the order mentioned:

- Office (s)
- Dish (es)
- Menu (s) with one or more dishes added
- A schedule is created by associating a menu with a date and an office location.
- After that each user can choose if they wish to attend a scheduled meal or not.

A scheduled lunch can be configured to occur just once or recurrently every 7, 14 or 21 days. Every day a job runs that
checks if any
lunch is configured as recurrent and creates the following lunch (7, 14 or 21 days before the actual lunch day).

### Slack bot

Chef includes the LunchBot Slack integration. A Quartz job (cron `SLACKBOT_CRON`, production runs Monday and Tuesday 10:
00 Europe/Amsterdam) sends a DM to every employee who has not answered for a scheduled lunch in the next 4 days. Button
answers arrive on `POST /slack` and update the attendance. Configuration lives in the `slackbot` block of
`application.conf` (`SLACK_USER_TOKEN`, `SLACKBOT_CRON`).

### Contributing

If you wish to contribute or just see how you can run the application locally see
the [Contributing guide](CONTRIBUTING.md).



