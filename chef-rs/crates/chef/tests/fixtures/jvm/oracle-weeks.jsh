// JVM oracle for the report workbook (U-07): what the LEGACY's own `ExcelService.exportToExcel`
// (Apache POI, the legacy jar on the class path) writes for a set of report rows, read back cell
// by cell; and the week number of every day of 2020-2031 as `ExcelService.toWeekNumber` computes
// it (`WeekFields.of(Locale.getDefault())`, here `en_NL`: D-1-08). The Rust `domain::report` and
// `integrations::workbook` are tested against these answers. Read-only on the legacy.
//
// Run from the repository root, after `.modernisation/golden/capture/run-legacy.sh` has built
// build/install/lunatech-chef, with the legacy toolchain JDK 25 (the same command as `oracle.jsh`):
//   JDK25=<any JDK 25; jvm-oracle-weeks.json was made with 25.0.5.1 on 2026-12-17>
//   CP=$(sed -n 's/^CLASSPATH=//p' build/install/lunatech-chef/bin/lunatech-chef | sed "s#\$APP_HOME#$PWD/build/install/lunatech-chef#g")
//   $JDK25/bin/jshell -s -J-Duser.timezone=Europe/Amsterdam -J-Duser.language=en -J-Duser.country=NL \
//       --class-path "$CP" chef-rs/crates/chef/tests/fixtures/jvm/oracle-weeks.jsh \
//       > chef-rs/crates/chef/tests/fixtures/jvm/jvm-oracle-weeks.json

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import com.lunatech.chef.api.domain.AttendeeReportEntry;
import com.lunatech.chef.api.persistence.services.ExcelService;
import org.apache.poi.ss.usermodel.*;
import org.apache.poi.xssf.usermodel.XSSFWorkbook;
import java.io.ByteArrayInputStream;
import java.time.LocalDate;
import java.time.temporal.WeekFields;
import java.util.*;

ObjectMapper out = new ObjectMapper();
ObjectNode root = out.createObjectNode();
root.put("locale", Locale.getDefault().toString());

// every day: the week number
ObjectNode weeks = root.putObject("weeks");
for (LocalDate d = LocalDate.of(2020, 1, 1); d.isBefore(LocalDate.of(2032, 1, 1)); d = d.plusDays(1)) {
    weeks.put(d.toString(), d.get(WeekFields.of(Locale.getDefault()).weekOfWeekBasedYear()));
}

// the workbooks: rows are [date, name, city, guests], in the order the query gives them
Object[][][] sets = {
    {},
    { {"2027-01-01","A","Rotterdam",1}, {"2027-01-05","B","Rotterdam",1}, {"2027-01-12","C","Amsterdam",0}, {"2027-01-13","D","Amsterdam",2} },
    { {"2026-12-01","Ann","Rotterdam",0}, {"2026-12-28","Bob","Rotterdam",3}, {"2026-12-31","Cy","Amsterdam",1} },
    { {"2024-12-30","Ann","Rotterdam",0}, {"2024-12-31","Bob","Amsterdam",0}, {"2025-01-01","Cy","Amsterdam",1} },
    { {"2026-12-15","a","Zürich",0}, {"2026-12-15","b","amsterdam",1}, {"2026-12-15","c","Amsterdam",2}, {"2026-12-15","d","Éire",3},
      {"2026-12-15","e","😀 Town",4}, {"2026-12-15","f","ｚ",5}, {"2026-12-15","g","Zurich",6}, {"2026-12-15","h","",7} },
    { {"2026-12-14","a","Rotterdam",1}, {"2026-12-15","a","Rotterdam",2}, {"2026-12-15","b","Amsterdam",3}, {"2026-12-16","c","Amsterdam",4} },
    { {"2026-12-15","Ann","Rotterdam",1}, {"2026-12-15","Bob","Rotterdam",5}, {"2026-12-15","Cy","Rotterdam",9} },
    { {"2026-12-15","A & B <c>","Rotterdam",0}, {"2026-12-15"," leading space","Rotterdam",0}, {"2026-12-15","Éloïse Ünal 😀","Rotterdam",0}, {"2026-12-15","trailing ","Rotterdam",0}, {"2026-12-15","","Rotterdam",0} },
    { {"2026-12-15","same","Rotterdam",1}, {"2026-12-15","same","Rotterdam",1}, {"2026-12-15","other","Rotterdam",1} },
    { {"2026-12-15","a","C01",0}, {"2026-12-15","b","C02",0}, {"2026-12-15","c","C03",0}, {"2026-12-15","d","C04",0}, {"2026-12-15","e","C05",0},
      {"2026-12-15","f","C06",0}, {"2026-12-15","g","C07",0}, {"2026-12-15","h","C08",0}, {"2026-12-15","i","C09",0}, {"2026-12-15","j","C10",0},
      {"2026-12-15","k","C11",0}, {"2026-12-15","l","C12",0}, {"2026-12-15","m","C13",0}, {"2026-12-15","n","C14",0}, {"2026-12-15","o","C15",0} },
    { {"2026-12-15","a","Rotterdam",-1}, {"2026-12-15","b","Rotterdam",0} },
    { {"2026-12-15","a","Rotterdam",1}, {"2026-12-15","a","Rotterdam",2}, {"2026-12-15","b","Rotterdam",1}, {"2026-12-15","b","Rotterdam",2} },
    // tab, newline, carriage return and markup in names (read back decoded: `_xHHHH_`). A raw control
    // character or a literal `_x0041_` is NOT here: POI reads the first back as `?` and the second as `A`.
    { {"2026-12-15","c\td","Rotterdam",0}, {"2026-12-15","e\nf","Rotterdam",0}, {"2026-12-15","g\rh","Rotterdam",0},
      {"2026-12-15"," lead","Rotterdam",0}, {"2026-12-15","trail ","Rotterdam",0}, {"2026-12-15","A & <B> \"q\"","Rotterdam",0} },
};
ArrayNode cases = root.putArray("cases");
for (Object[][] rows : sets) {
    ObjectNode c = cases.addObject();
    ArrayNode in = c.putArray("rows");
    List<AttendeeReportEntry> entries = new ArrayList<>();
    for (Object[] r : rows) {
        ArrayNode row = in.addArray();
        row.add((String) r[0]); row.add((String) r[1]); row.add((String) r[2]); row.add((Integer) r[3]);
        entries.add(new AttendeeReportEntry(LocalDate.parse((String) r[0]), (String) r[1], (String) r[2], (Integer) r[3]));
    }
    byte[] bytes = new ExcelService().exportToExcel(entries);
    XSSFWorkbook wb = new XSSFWorkbook(new ByteArrayInputStream(bytes));
    ArrayNode sheets = c.putArray("sheets");
    for (int i = 0; i < wb.getNumberOfSheets(); i++) {
        Sheet s = wb.getSheetAt(i);
        ObjectNode sn = sheets.addObject();
        sn.put("name", s.getSheetName());
        ObjectNode cells = sn.putObject("cells");
        ObjectNode bold = sn.putObject("bold");
        for (Row row : s) {
            for (Cell cell : row) {
                String ref = cell.getAddress().formatAsString();
                cells.put(ref, cell.getStringCellValue());
                if (wb.getFontAt(cell.getCellStyle().getFontIndex()).getBold()) bold.put(ref, true);
            }
        }
    }
    wb.close();
}
System.out.println(out.writerWithDefaultPrettyPrinter().writeValueAsString(root));
/exit
