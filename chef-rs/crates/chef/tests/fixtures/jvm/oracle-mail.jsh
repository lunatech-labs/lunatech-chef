// JVM oracle for the monthly report mail (U-08): what the LEGACY's own mailer (`MRJob.kt:49-71`,
// simple-java-mail on Jakarta Mail) puts on the wire, against a tiny SMTP server inside this script:
//  - for many values of `EMAIL_RECIPIENTS` (`monthlyReportConfig.to`): is the mail sent, which
//    `RCPT TO` lines and `To:` header, or which exception;
//  - the STARTTLS and AUTH behaviour (the server advertises or not STARTTLS, and refuses it).
// The Rust `integrations::mail` and `jobs::monthly_report` are tested against these answers.
// Read-only on the legacy.
//
// Run from the repository root, after `.modernisation/golden/capture/run-legacy.sh` has built
// build/install/lunatech-chef, with the legacy toolchain JDK 25 (the same command as `oracle.jsh`):
//   JDK25=<any JDK 25; jvm-oracle-mail.json was made with 25.0.5.1 on 2026-12-17>
//   CP=$(sed -n 's/^CLASSPATH=//p' build/install/lunatech-chef/bin/lunatech-chef | sed "s#\$APP_HOME#$PWD/build/install/lunatech-chef#g")
//   $JDK25/bin/jshell -s -J-Duser.timezone=Europe/Amsterdam -J-Duser.language=en -J-Duser.country=NL \
//       --class-path "$CP" chef-rs/crates/chef/tests/fixtures/jvm/oracle-mail.jsh \
//       > chef-rs/crates/chef/tests/fixtures/jvm/jvm-oracle-mail.json

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import jakarta.mail.Message;
import java.io.*;
import java.net.*;
import java.util.*;
import org.simplejavamail.api.email.Email;
import org.simplejavamail.email.EmailBuilder;
import org.simplejavamail.mailer.MailerBuilder;
import org.simplejavamail.recipient.RecipientsBuilder;

ObjectMapper out = new ObjectMapper();
ObjectNode root = out.createObjectNode();

// the server: records the commands of every connection; `startTls`: advertise it (and refuse it)
class Server {
    ServerSocket ss; boolean startTls; List<List<String>> sessions = new ArrayList<>(); List<String> data = new ArrayList<>();
    Server(boolean startTls) throws Exception { this.startTls = startTls; ss = new ServerSocket(0, 5, InetAddress.getLoopbackAddress());
        Thread t = new Thread(() -> { try { while (true) { Socket s = ss.accept(); handle(s); } } catch (Exception e) { } }); t.setDaemon(true); t.start(); }
    void handle(Socket s) throws Exception {
        List<String> cmds = new ArrayList<>(); sessions.add(cmds);
        BufferedReader r = new BufferedReader(new InputStreamReader(s.getInputStream(), "ISO-8859-1"));
        OutputStream w = s.getOutputStream();
        java.util.function.Consumer<String> say = l -> { try { w.write((l + "\r\n").getBytes("ISO-8859-1")); w.flush(); } catch (Exception e) { } };
        say.accept("220 oracle ESMTP");
        String line; boolean inData = false; StringBuilder body = new StringBuilder();
        while ((line = r.readLine()) != null) {
            if (inData) { if (line.equals(".")) { inData = false; data.add(body.toString()); body = new StringBuilder(); say.accept("250 queued"); } else body.append(line).append("\n"); continue; }
            String u = line.toUpperCase(); cmds.add(u.startsWith("AUTH LOGIN") || u.startsWith("AUTH PLAIN") ? line.substring(0, 10) : line);
            if (u.startsWith("EHLO")) { say.accept("250-oracle"); say.accept("250-8BITMIME"); if (startTls) say.accept("250-STARTTLS"); say.accept("250 AUTH PLAIN LOGIN"); }
            else if (u.startsWith("STARTTLS")) say.accept("454 TLS not available");
            else if (u.startsWith("AUTH PLAIN")) say.accept("235 ok");
            else if (u.startsWith("AUTH LOGIN")) { say.accept("334 VXNlcm5hbWU6"); cmds.add(r.readLine()); say.accept("334 UGFzc3dvcmQ6"); cmds.add(r.readLine()); say.accept("235 ok"); }
            else if (u.startsWith("DATA")) { inData = true; say.accept("354 go"); }
            else if (u.startsWith("QUIT")) { say.accept("221 bye"); break; }
            else say.accept("250 ok");
        }
        s.close();
    }
}

String[] tos = {
    "finance@lunatech.nl", "a@x.y,b@x.y", "a@x.y;b@x.y", "a@x.y, b@x.y", "a@x.y; b@x.y", "a@x.y b@x.y", " a@x.y ", "", "   ",
    "not-an-address", "a@x.y,not-an-address", "Name <a@x.y>", "\"Last, First\" <a@x.y>", "a@x.y,", ",a@x.y", "a@x.y;", "a@x",
    "A@X.Y", "a@@x.y", "ünï@x.y", "a@x.y\nb@x.y", "a@x.y,,b@x.y", "a b@x.y", "<a@x.y>", "a@[127.0.0.1]", "a@x.y,a@x.y",
    ",", ";", " , ", "a@x.y,,", "A <a@x.y> , B <b@x.y>", "a@x.y\tb@x.y", "a@x.y\r\nb@x.y", " a@x.y", "a@x.y (comment)",
    "<a@x.y", "a@x.y>", "\"a b\"@x.y", "a+tag@x.y", "a.b@x-y.z", "a@x_y.z", "a@x.y.", "a@-x.y", "a@x..y", ".a@x.y", "a.@x.y",
    "a@x.y,b@x", "a@1.2.3.4", "a@x.c", "a@x.yz", "a@localhost", "@x.y", "a@", "a", "a@x.y;b@x.y,c@x.y", "a@x.y , b@x.y ; c@x.y",
    "\"a\"@x.y", "a\\@x.y", "a!#$%&'*+/=?^_`{|}~-@x.y", "a@ünï.nl", "a@x.y\n", "\na@x.y", "a@x.y,\nb@x.y", "Name a@x.y",
    "a@x.y Name", "Ann <a@x.y>, Bob <b@x.y>", "Ann <a@x.y>; Bob <b@x.y>", "a@x.y<b@x.y>", "<a@x.y><b@x.y>", "a@x.y,<b@x.y>",
    "\"Smith <Boss>\" <a@x.y>", "\"a\\\"b\"@x.y", "\"a,b\"@x.y", "a(comment)@x.y", "a@x.y(c)", "(c)a@x.y", "\"a@x.y\"", "\"a@x.y,b@x.y",
    "a@x.y,\"b@x.y,c@x.y", "a.\"b\".c@x.y", "G: a@x.y, b@x.y;", "<@r:a@x.y>", "a@[IPv6:::1]", "a@xn--nx.y", "a@x.y-z", "a@x.1",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa@x.y",
    "a@bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.y", "a" + (char) 0x2028 + "b@x.y", "a" + (char) 0x0b + "b@x.y", "a" + (char) 0x3000 + "b@x.y",
    "a@x.y" + (char) 0x0b + "b@x.y", "\"a b\" <a@x.y>", "Ann <a@x.y> (x)", "<a@x.y> Ann",
    "a".repeat(64) + "@x.y", "a@" + "b".repeat(63) + ".y", "a@" + "b".repeat(64) + ".y", "\"a\\\\b\"@x.y", "a@x.y (c) (d)", "(c (d)) a@x.y", "a@x.y,\"b c\" <b@x.y>", "\"a\" <a@x.y>, \"b\"@x.y", "a".repeat(65) + "@x.y", ">a@x.y<"
};
ArrayNode cases = root.putArray("recipients");
for (String to : tos) {
    Server s = new Server(false);
    ObjectNode c = cases.addObject(); c.put("to", to);
    try {
        Email email = EmailBuilder.startingBlank().from("chef@lunatech.nl")
            .withRecipients(new RecipientsBuilder().withRecipients("Lunatech Chef Reports", true, Message.RecipientType.TO, to).buildRecipients())
            .withSubject("Lunatech chef monthly report").withPlainText("Please find the lunch planner monthly report attached, for the month of NOVEMBER")
            .withAttachment("report.xlsx", new byte[]{80, 75, 3, 4}, "application/vnd.ms-excel").buildEmail();
        MailerBuilder.withSMTPServer("127.0.0.1", s.ss.getLocalPort(), "user", "pass").buildMailer().sendMail(email);
        c.put("sent", true);
        ArrayNode rcpt = c.putArray("rcpt"); for (String cmd : s.sessions.get(0)) if (cmd.toUpperCase().startsWith("RCPT TO")) rcpt.add(cmd);
        String body = s.data.get(0); StringBuilder hdr = new StringBuilder(); boolean fold = false;
        for (String l : body.split("\n")) { if (l.isEmpty()) break; if (l.startsWith("To:")) { hdr.append(l); fold = true; } else if (fold && (l.startsWith(" ") || l.startsWith("\t"))) hdr.append(l); else fold = false; }
        c.put("toHeader", hdr.toString());
    } catch (Throwable e) {
        c.put("sent", false); Throwable r = e; while (r.getCause() != null) r = r.getCause();
        c.put("error", e.getClass().getName() + ": " + e.getMessage());
        c.put("root", r.getClass().getName() + ": " + r.getMessage());
        c.put("connected", s.sessions.size());
    }
}

// the transport: STARTTLS advertised and refused / not advertised; the AUTH command used
ObjectNode transport = root.putObject("transport");
for (boolean startTls : new boolean[] { false, true }) {
    Server s = new Server(startTls);
    ObjectNode c = transport.putObject(startTls ? "starttls_advertised_and_refused" : "starttls_not_advertised");
    try {
        Email email = EmailBuilder.startingBlank().from("chef@lunatech.nl")
            .withRecipients(new RecipientsBuilder().withRecipients("Lunatech Chef Reports", true, Message.RecipientType.TO, "a@x.y").buildRecipients())
            .withSubject("s").withPlainText("t").buildEmail();
        MailerBuilder.withSMTPServer("127.0.0.1", s.ss.getLocalPort(), "user", "pass").buildMailer().sendMail(email);
        c.put("sent", true);
    } catch (Throwable e) { c.put("sent", false); Throwable r = e; while (r.getCause() != null) r = r.getCause(); c.put("root", r.getClass().getName() + ": " + r.getMessage()); }
    ArrayNode cmds = c.putArray("commands"); for (String cmd : s.sessions.get(0)) cmds.add(cmd.startsWith("EHLO") ? "EHLO" : cmd);
}
System.out.println(out.writerWithDefaultPrettyPrinter().writeValueAsString(root));
/exit
