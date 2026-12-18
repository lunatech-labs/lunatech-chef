//! The workbook bytes (ADR-002: `rust_xlsxwriter`, the only place that names it), written from the
//! cell model of `domain::report`. Legacy: `ExcelService.kt` (Apache POI `XSSFWorkbook`).
//!
//! What must match is the sheets' names and order and every non-empty cell and its position
//! (`parity.md`); bytes, styles, widths and metadata are free. The bold of the header and of the
//! block labels is kept (it costs nothing); the legacy's default column width of 30
//! (`ExcelService.kt:24`) is not.

use rust_xlsxwriter::{Format, Workbook, XlsxError};

use crate::domain::report::{Workbook as Book, WorkbookError, WorkbookWriter};

pub struct XlsxWriter;

impl From<XlsxError> for WorkbookError {
    fn from(e: XlsxError) -> Self {
        WorkbookError(e.to_string())
    }
}

impl WorkbookWriter for XlsxWriter {
    fn write(&self, book: &Book) -> Result<Vec<u8>, WorkbookError> {
        let mut out = Workbook::new();
        let bold = Format::new().set_bold();
        for sheet in &book.sheets {
            let ws = out.add_worksheet();
            ws.set_name(&sheet.name)?;
            for cell in &sheet.cells {
                if cell.bold {
                    ws.write_string_with_format(cell.row, cell.col, &cell.text, &bold)?;
                } else {
                    ws.write_string(cell.row, cell.col, &cell.text)?;
                }
            }
        }
        Ok(out.save_to_buffer()?)
    }
}
