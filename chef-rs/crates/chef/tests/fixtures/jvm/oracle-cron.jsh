// JVM oracle for the Quartz cron of the jobs (U-05): what the LEGACY's own Quartz (`quartz-2.5.2`,
// `CronExpression` as `cronSchedule(expr)` builds it, in the JVM zone) answers: is an expression
// accepted, and the next fire times after some instants (the DST weeks of 2027 included). The Rust
// `jobs::cron` is tested against these answers. Read-only on the legacy.
//
// Run from the repository root, after `.modernisation/golden/capture/run-legacy.sh` has built
// build/install/lunatech-chef, with the legacy toolchain JDK 25 (the same command as `oracle.jsh`):
//   JDK25=<any JDK 25; jvm-oracle-cron.json was made with 25.0.5.1 and quartz-2.5.2 on 2026-12-17>
//   CP=$(sed -n 's/^CLASSPATH=//p' build/install/lunatech-chef/bin/lunatech-chef | sed "s#\$APP_HOME#$PWD/build/install/lunatech-chef#g")
//   $JDK25/bin/jshell -s -J-Duser.timezone=Europe/Amsterdam -J-Duser.language=en -J-Duser.country=NL \
//       --class-path "$CP" chef-rs/crates/chef/tests/fixtures/jvm/oracle-cron.jsh \
//       > chef-rs/crates/chef/tests/fixtures/jvm/jvm-oracle-cron.json

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import org.quartz.CronExpression;
import java.util.Date;
import java.util.TimeZone;

ObjectMapper out = new ObjectMapper();
ArrayNode cases = out.createArrayNode();

String[] exprs = {
    // the defaults of application.conf and the shapes the legacy documents
    "0 0 1 ? * MON", "0 0 2 1 * ?", "0 0 10 ? * MON,TUE",
    // numbering of weekdays (1 = SUN), ranges, steps, lists, names
    "0 0 10 ? * 2,3", "0 0 10 ? * 2-6", "0 0 10 ? * 1", "0 0 10 ? * 7", "0 0 0 ? * MON-FRI",
    "0 0 8-18/2 ? * MON-FRI", "0 0/15 * * * ?", "0 5,35 * * * ?", "30 * * ? * *", "0 0 12 * * ?",
    "0 0 0 1 JAN ?", "0 0 0 1 1 ?", "0 15 10 ? * *", "0 0 3 ? * SUN",
    // the DST gap (02:00-03:00 on 2027-03-28) and the repeated hour (02:00-03:00 on 2027-10-31)
    "0 30 2 ? * SUN", "0 30 2 * * ?", "0 0 2 * * ?", "0 59 1 * * ?", "0 30 3 * * ?", "0 0 2 ? * SUN",
    "0 30 2 28 3 ?", "0 30 2 31 10 ?", "0 0 * * * ?", "0 */20 * * * ?",
    // last day, nearest weekday, last weekday of the month, nth weekday
    "0 0 1 L * ?", "0 0 1 15W * ?", "0 0 10 ? * 6L", "0 0 10 ? * 2#1", "0 0 10 L-2 * ?", "0 0 12 29 FEB ?",
    // the optional year
    "0 0 0 * * ? 2028", "0 0 0 1 1 ? *", "0 0 0 1 1 ? 2027-2029",
    // what Quartz refuses
    "0 0 1 * * *", "0 0 1 ? * ?", "0 1 ? * MON", "0 0 1 ? * FOO", "60 0 0 * * ?", "0 0 24 * * ?",
    "0 0 0 32 * ?", "0 0 0 ? 13 *", "0 0 0 ? * 8", "0 0 0 ? * 0", "0 0 1 ? ? MON", "", "  ", "0 0 0 1 * ? x",
    "0 0 0 ? * MON#6", "0 0 ? 1 * ?", "0 0 1 5 * 2", "@daily", "0 0 0 1W-2W * ?", "0 0 1 ? * mon", "0 0 0/5 * * ?",
    "0-5 * * ? * *", "0 0 0 ? * MON,", "0 0 0 1,,2 * ?", "0 0 0 1 1 ? 2027 2028",
    // forms croner's parser treats differently from Quartz's
    "0 0 0 ? * MONDAY", "0 0 0 ? * FRI-MON", "0/10 * * ? * *", "5/10 * * ? * *", "0 0 0 ? * L", "0 0 0 L-3 * ?",
    "0 0 0 1 * ? 1960", "0 0 0 1 * ? 2100", "0 0 0 ? * +MON", "0 0 0 ? * MON-SUN", "0 0 0 1 1 ? 1970",
    "0 0 0 LW * ?", "0 0 0 ? * 2L", "0 0 0 1/2 * ?", "0 0 0 ? JAN-MAR MON"
};
long[] starts = {
    1797249600L,  // 2026-12-14T12:00Z
    1805587200L,  // 2027-03-27T00:00Z (Saturday)
    1805673600L,  // 2027-03-28T00:00Z (the day clocks go forward)
    1805677199L,  // 2027-03-28T00:59:59Z
    1805677200L,  // 2027-03-28T01:00:00Z
    1805760000L,  // 2027-03-29T00:00Z
    1824933600L,  // 2027-10-30T22:00Z
    1824939000L,  // 2027-10-31T00:30Z (02:30 summer time)
    1824940800L,  // 2027-10-31T01:00Z (02:00 winter time again)
    1824944400L,  // 2027-10-31T02:00Z
    1835870400L,  // 2028-02-28T12:00Z
    1798761599L   // 2026-12-31T23:59:59Z
};
for (String e : exprs) {
    ObjectNode c = out.createObjectNode();
    c.put("expr", e);
    CronExpression ce = null;
    try {
        ce = new CronExpression(e);
        ce.setTimeZone(TimeZone.getDefault());
        c.put("valid", true);
    } catch (Exception ex) {
        c.put("valid", false);
        c.put("error", ex.getClass().getSimpleName());
    }
    if (ce != null) {
        ArrayNode runs = c.putArray("runs");
        for (long s : starts) {
            ObjectNode r = out.createObjectNode();
            r.put("after", s);
            ArrayNode next = r.putArray("next");
            Date d = new Date(s * 1000);
            for (int i = 0; i < 3; i++) {
                d = ce.getNextValidTimeAfter(d);
                if (d == null) { next.addNull(); break; }
                next.add(d.getTime() / 1000);
            }
            runs.add(r);
        }
    }
    cases.add(c);
}
ObjectNode root = out.createObjectNode();
root.put("zone", TimeZone.getDefault().getID());
root.put("quartz", "2.5.2");
root.set("cases", cases);
System.out.println(out.writerWithDefaultPrettyPrinter().writeValueAsString(root));
/exit
