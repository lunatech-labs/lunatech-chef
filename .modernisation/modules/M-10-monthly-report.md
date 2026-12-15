# M-10 Monthly attendance report

**Purpose.** Produce an xlsx of who attended lunch per week and office, on demand for admins and by email on the 1st of the month.

**Inventory items:** S-21, A-47, B-02, F-01, E-01, I-04.

| | |
|---|---|
| Inputs | `year`, `month` (A-47); B-02 uses previous month in JVM zone |
| Outputs | Workbook: one sheet "Week n" per week (locale week number), row 0 "Week number:" n, row 2: one block of 3 columns per **office and day**, sorted by city then date (Kotlin string order, not database collation), headed `"{city} ({yyyy-MM-dd}): N internal attendees"`, `"{city} ({yyyy-MM-dd}): X external attendees"`, `"Total: N+X"`, names from row 4; "No attendants" sheet if empty. A-47 returns it Base64-encoded. Per office and day since legacy commit `62686cc` (2026-12-07) |
| Side effects | B-02 sends an SMTP mail with `report.xlsx` attached (MIME `application/vnd.ms-excel`) |
| Dependencies | attendances, users, schedules, external_attendances, offices; SMTP |

**Notable behaviours.** Data = `is_attending = true`, attendance not deleted, date in the month; deleted schedules/users not filtered; DISTINCT on (date, name, city, country, external count) (ReportService.kt:27-60). External count per office and day = first row's value (ExcelService.kt:93); two lunches at the same office on the same day share one block. See D-08, D-09, D-10.

**Source.** API/routes/Reports.kt, API/persistence/services/ReportService.kt, ExcelService.kt, API/schedulers/monthlyreports/*, API/config/MailerConfig.kt, MonthlyReportConfig.kt, FE/components/admin/reports/MonthlyReports.jsx, FE/redux/reports/*.

**Size.** Medium. Split line: query, workbook, email job.
