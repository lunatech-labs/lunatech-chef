package com.lunatech.chef.api.persistence.services

import com.lunatech.chef.api.domain.AttendeeReportEntry
import org.apache.poi.ss.usermodel.CellStyle
import org.apache.poi.xssf.usermodel.XSSFRow
import org.apache.poi.xssf.usermodel.XSSFSheet
import org.apache.poi.xssf.usermodel.XSSFWorkbook
import java.io.ByteArrayOutputStream
import java.time.LocalDate
import java.time.temporal.WeekFields
import java.util.Locale

class ExcelService {
    data class ReportEntryWeek(
        val weekNumber: Int,
        val date: LocalDate,
        val name: String,
        val city: String,
        val externalAttendees: Int,
    )

    private val startingRow = 2
    private val userDataStartingRow = 4
    private val defaultColumnWidth = 30
    private val columnsPerCity = 3

    private fun toWeekNumber(date: LocalDate): Int {
        val weekfields = WeekFields.of(Locale.getDefault())
        return date.get(weekfields.weekOfWeekBasedYear())
    }

    fun exportToExcel(report: List<AttendeeReportEntry>): ByteArray {
        val reportWithWeek =
            report.map { entry ->
                ReportEntryWeek(
                    toWeekNumber(entry.date),
                    entry.date,
                    entry.name,
                    entry.city,
                    entry.externalAttendees,
                )
            }

        val workbook = XSSFWorkbook()
        val cellStyle = workbook.createCellStyle()
        val font = workbook.createFont()
        font.bold = true
        cellStyle.setFont(font)

        val out = ByteArrayOutputStream()
        try {
            writeReport(workbook, reportWithWeek, cellStyle)
            workbook.write(out)
        } finally {
            out.close()
            workbook.close()
        }

        return out.toByteArray()
    }

    private fun writeReport(
        workbook: XSSFWorkbook,
        report: List<ReportEntryWeek>,
        cellStyle: CellStyle,
    ) {
        if (report.isEmpty()) {
            workbook.createSheet("No attendants")
        } else {
            report
                .groupBy { it.weekNumber }
                .forEach { (weekNumber, reportByWeek) ->
                    val sheet = workbook.createSheet("Week $weekNumber")
                    sheet.defaultColumnWidth = defaultColumnWidth

                    initializeSheet(
                        sheet = sheet,
                        weekNumber = weekNumber.toString(),
                        cellStyle = cellStyle,
                    )

                    reportByWeek
                        .groupBy { it.city to it.date }
                        .toList()
                        .sortedWith(compareBy({ it.first.first }, { it.first.second }))
                        .withIndex()
                        .forEach { indexedValue ->
                            val columnIndex = indexedValue.index * columnsPerCity
                            val (city, date) = indexedValue.value.first
                            val reportByCityAndDate = indexedValue.value.second
                            val row = sheet.getRow(startingRow) ?: sheet.createRow(startingRow)
                            val users = reportByCityAndDate.map { it.name }
                            val externalAttendees = reportByCityAndDate.first().externalAttendees
                            val label = "$city ($date)"

                            writeCell(
                                row,
                                "$label: ${users.size} internal attendees",
                                cellStyle,
                                columnIndex,
                            )

                            writeCell(
                                row,
                                "$label: $externalAttendees external attendees",
                                cellStyle,
                                columnIndex + 1,
                            )

                            writeCell(
                                row,
                                "Total: ${users.size + externalAttendees}",
                                cellStyle,
                                columnIndex + 2,
                            )

                            writeUserData(sheet, users, columnIndex)
                        }
                }
        }
    }

    private fun initializeSheet(
        sheet: XSSFSheet,
        weekNumber: String,
        cellStyle: CellStyle,
    ) {
        val row = sheet.createRow(0)
        val firstRow = arrayOf("Week number:", weekNumber)

        firstRow.withIndex().forEach { (index, cellValue) ->
            val cell = row.createCell(index)
            cell.setCellValue(cellValue)

            if (cellValue == "Week number:") {
                cell.setCellStyle(cellStyle)
            }
        }
    }

    private fun writeCell(
        row: XSSFRow,
        cellValue: String,
        cellStyle: CellStyle,
        columnIndex: Int,
    ) {
        val secondRowCell = row.createCell(columnIndex)
        secondRowCell.setCellValue(cellValue)
        secondRowCell.setCellStyle(cellStyle)
    }

    private fun writeUserData(
        sheet: XSSFSheet,
        users: List<String>,
        columnIndex: Int,
    ) {
        users.withIndex().forEach { (index, user) ->
            val rowIndex = index + userDataStartingRow
            val row = sheet.getRow(rowIndex) ?: sheet.createRow(rowIndex)

            val cell = row.createCell(columnIndex)
            cell.setCellValue(user)
        }
    }
}
