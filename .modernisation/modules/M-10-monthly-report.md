# M-10 Monthly attendance report

**Purpose.** Produce an xlsx of who attended lunch per week and office, on demand for admins and by email on the 1st of the month.

**Inventory items:** S-21, A-47, B-02, F-01, E-01, I-04.

| | |
|---|---|
| Inputs | `year`, `month` (A-47); B-02 uses previous month in JVM zone |
| Outputs | Workbook: one sheet "Week n" per week (locale week number), row 0 "Week number:" n, row 2 headers per city `"{city}: N internal attendees"`, `"{city}: X external attendees"`, `"Total: N+X"`, names from row 4; "No attendants" sheet if empty. A-47 returns it Base64-encoded |
| Side effects | B-02 sends an SMTP mail with `report.xlsx` attached (MIME `application/vnd.ms-excel`) |
| Dependencies | attendances, users, schedules, external_attendances, offices; SMTP |

**Notable behaviours.** Data = `is_attending = true`, attendance not deleted, date in the month; deleted schedules/users not filtered; DISTINCT on (date, name, city, country, external count) (ReportService.kt:27-60). External count per city per week = first row's value only (ExcelService.kt:84). See D-08, D-09, D-10.

**Source.** API/routes/Reports.kt, API/persistence/services/ReportService.kt, ExcelService.kt, API/schedulers/monthlyreports/*, API/config/MailerConfig.kt, MonthlyReportConfig.kt, FE/components/admin/reports/MonthlyReports.jsx, FE/redux/reports/*.

**Size.** Medium. Split line: query, workbook, email job.
