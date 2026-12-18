# M-1-04 Monthly attendance report and email

Lane 1. Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`.

## Purpose
Gives finance, and admins on demand, a monthly workbook of who attended which lunch, per office and week, with guest counts.

## Inventory items
S-11, A-18, B-02, F-01, E-01, E-04, I-04.

## Inputs
- `GET /reports?year=&month=` (admin) (`api/routes/Reports.kt:28-47`).
- Monthly job on day 1 at 02:00 JVM time for the previous month (`api/schedulers/monthlyreports/MRJob.kt:38-41`).

## Outputs
- Workbook (`api/persistence/services/ExcelService.kt:25-163`):
  - one sheet per week number, `Week N`, week from `WeekFields.of(Locale.getDefault())` (`:27-29,71-73`); a single sheet `No attendants` if empty (`:68`); column width 30 (`:74`);
  - row 0: `Week number:` (bold) and N;
  - row 2: per (city, date), sorted by city then date, three cells: `<city> (<date>): <n> internal attendees`, `<city> (<date>): <m> external attendees`, `Total: <n+m>` (`:83-112`);
  - from row 4: one attendee name per row under the first column of the group.
- Rows come from attendances with `is_attending = true` and not deleted, dated in the calendar month, distinct on (date, user name, city, country, guest count), ordered by date, name, city, country (`api/persistence/services/ReportService.kt:27-60`).
- `GET /reports` body is the xlsx **base64-encoded** with xlsx content type (`api/routes/Reports.kt:38-47`); the frontend decodes it and saves `Lunatech Chef {month}-{year} report.xlsx` (`fe/redux/reports/ReportsActionCreators.js:5-35`). Year list from 2023 (`fe/components/admin/reports/MonthlyReports.jsx:21-22`).
- Email (`MRJob.kt:49-60`, `application.conf:32-37`): from `chef@lunatech.nl`, to `EMAIL_RECIPIENTS` (default `finance@lunatech.nl`), subject `Lunatech chef monthly report`, body `Please find the lunch planner monthly report attached, for the month of <MONTH>` (English upper case), attachment `report.xlsx` typed `application/vnd.ms-excel`.

## Side effects
Sends one email by SMTP (`MRJob.kt:62-71`). No DB writes.

## Dependencies
M-1-01 and M-1-02 data, I-04 SMTP, M-1-06 config and Quartz.

## Notable behaviours
- Server locale decides week numbering and sheet split; server time zone decides "last month".
- Two lunches in the same city on the same day are merged into one group and take the guest count of the first row (`ExcelService.kt:83-93`).
- Users with the same name on the same lunch collapse to one row (distinct on name, `ReportService.kt:38-43`).
- No retry if the email fails (`MRJob.kt:62-72`).
- A lunch where no employee said yes is left out, guests included (D-1-20).
- Deleting a user removes them from past months' reports too (D-1-21).

## Size
~350 lines backend, ~100 frontend. One unit. The workbook is the main parity surface: compare cell values, not bytes.
