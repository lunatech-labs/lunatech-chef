// JVM oracle for the legacy decoders (U-00d1 scalar kinds; U-00d2 the jackson kind). Records what the LEGACY runtime does, so the Rust
// decoders are tested against evidence, not memory. Read-only on the legacy.
//
// Run from the repository root, after `.modernisation/golden/capture/run-legacy.sh` has built
// build/install/lunatech-chef (installDist), with the legacy toolchain JDK 25:
//   JDK25=~/.gradle/jdks/eclipse_adoptium-25-aarch64-os_x.2/jdk-25.0.5.1+2/Contents/Home
//   CP=$(sed -n 's/^CLASSPATH=//p' build/install/lunatech-chef/bin/lunatech-chef | sed "s#\$APP_HOME#$PWD/build/install/lunatech-chef#g")
//   $JDK25/bin/jshell -s -J-Duser.timezone=Europe/Amsterdam -J-Duser.language=en -J-Duser.country=NL \
//       --class-path "$CP" chef-rs/crates/chef/tests/fixtures/jvm/oracle.jsh \
//       > chef-rs/crates/chef/tests/fixtures/jvm/jvm-oracle.json
//
// The mapper is built as Ktor's `jackson { INDENT_OUTPUT; registerModule(JavaTimeModule()) }` does
// (JacksonConverter.kt:173-189): ObjectMapper(), the block, then registerKotlinModule(); bodies are
// read with readerFor(type).readValue(bytes) (JacksonConverter.kt:95-106).

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import com.fasterxml.jackson.datatype.jsr310.JavaTimeModule;
import com.fasterxml.jackson.module.kotlin.ExtensionsKt;
import io.netty.handler.codec.http.QueryStringDecoder;
import io.netty.handler.codec.http.HttpConstants;
import java.time.LocalDate;
import java.util.*;

ObjectMapper legacy = new ObjectMapper();
legacy.configure(SerializationFeature.INDENT_OUTPUT, true);
legacy.registerModule(new JavaTimeModule());
ExtensionsKt.registerKotlinModule(legacy);
ObjectMapper out = new ObjectMapper();
ArrayNode cases = out.createArrayNode();

void err(ObjectNode n, Throwable t) { n.put("ok", false); n.put("error", t.getClass().getName()); n.remove("value"); }

String[] uuids = {
    "123e4567-e89b-12d3-a456-426614174000", "123E4567-E89B-12D3-A456-426614174000",
    "00000000-0000-0000-0000-000000000000", "ffffffff-ffff-ffff-ffff-ffffffffffff",
    "1-1-1-1-1", "0-0-0-0-0", "a-b-c-d-e", "123e4567-e89b-12d3-a456-42661417400",
    "123e4567-e89b-12d3-a456-4266141740000", "123e4567e89b12d3a456426614174000",
    "{123e4567-e89b-12d3-a456-426614174000}", "urn:uuid:123e4567-e89b-12d3-a456-426614174000",
    "", "nope", "+1-1-1-1-1", "-1-1-1-1-1", "1-+1-1-1-1", "+1-+1-+1-+1-+1", "123e4567-e89b-12d3-a456-42661417400g",
    "fffffffff-1-1-1-1", "1-fffff-1-1-1", "1-1-fffff-1-1", "1-1-1-fffff-1", "1-1-1-1-fffffffffffff",
    "1-1-1-1-ffffffffffff", "1-1-1-1-fffffffffffffffff", "1-11111-1-1-1", " 123e4567-e89b-12d3-a456-426614174000",
    "123e4567-e89b-12d3-a456-426614174000 ", "1--1-1-1", "1-1-1-1", "1-1-1-1-1-1", "-1-1-1-1",
    "123e4567-e89b-12d3-a456_426614174000", "123e4567+e89b-12d3-a456-426614174000",
    "0x1-1-1-1-1", "1-1-1-1-0x1", "１-1-1-1-1", "١-1-1-1-1", "१-1-1-1-1",
    "１２３e4567-e89b-12d3-a456-426614174000", "123e4567-e89b-12d3-a456-４２６614174000", "1-1-1-1-1 ", "1-1-1-1-",
    "123E4567-e89b-12D3-a456-426614174000", "1-1-1-1-00000000000000001", "1-1-1-1-1\u0000", "\u00011-1-1-1-1"
};
for (String s : uuids) {
    ObjectNode n = cases.addObject(); n.put("kind", "uuid_fromString"); n.put("input", s);
    try { n.put("ok", true); n.put("value", UUID.fromString(s).toString()); } catch (Throwable t) { err(n, t); }
}

String[] dates = {
    "2026-12-14", "2026-1-5", "2026-01-5", "14-12-2026", "2026-02-30", "2024-02-29", "2026-02-29", "1900-02-29", "2000-02-29", "2100-02-29", "-0400-02-29", "-0100-02-29",
    // added from the U-00d1 review: strict ISO rejects a negative year zero ("minus zero not allowed")
    "-0000-01-01", "-00000-01-01", "-000000000-01-01", "-0000000000-01-01", "+00000-01-01", "+0000000000-01-01", "-0000-02-29",
    "2026-12-14 ", " 2026-12-14", "+2026-12-14", "02026-12-14", "+12026-12-14", "12026-12-14",
    "2026-12-14T10:00", "", "2026/12/14", "-0001-01-01", "2026-13-01", "2026-00-10", "2026-12-00",
    "0000-01-01", "9999-12-31", "+10000-01-01", "10000-01-01", "2026-12-14Z", "２０２６-12-14", "-2026-12-14",
    "+999999999-12-31", "+1000000000-01-01", "2026-12-14\n"
};
for (String s : dates) {
    ObjectNode n = cases.addObject(); n.put("kind", "localdate_parse"); n.put("input", s);
    try { n.put("ok", true); n.put("value", LocalDate.parse(s).toString()); } catch (Throwable t) { err(n, t); }
}

// Kotlin String.toInt() is java.lang.Integer.parseInt (radix 10).
String[] ints = { "1", "+1", "-1", "01", " 1", "1 ", "", "x", "1.0", "2147483647", "2147483648", "-2147483648", "１", "+", "-", "0x1", "1_0", "٣", "-0", "+0", "00000000000000000000001", "-2147483649" };
for (String s : ints) {
    ObjectNode n = cases.addObject(); n.put("kind", "kotlin_toInt"); n.put("input", s);
    try { n.put("ok", true); n.put("value", Integer.parseInt(s)); } catch (Throwable t) { err(n, t); }
}

// Netty QueryStringDecoder exactly as NettyApplicationRequest builds it (uri, UTF-8, hasPath, 1024, semicolon normal).
String[] queries = {
    "/p?fromdate=2026-12-14", "/p?FROMDATE=2026-12-14", "/p?fromdate=", "/p?fromdate", "/p?a=1&a=2",
    "/p?a=%zz", "/p?a=%", "/p?a=%4", "/p?a=1;b=2", "/p?a=+x+", "/p?a=%2B", "/p?a+b=1", "/p?a=%FF", "/p?a=%C3%A9",
    "/p?&a=1&&b=", "/p?=1", "/p", "/p?", "/p?a=1#frag", "/p?a=%20x", "/p?a=1=2", "/p?A=1&a=2",
    "/p?a=%E2%82", "/p?a=%ED%A0%80", "/p?a=%F4%90%80%80", "/p?a=%C0%AF", "/p?a=%u0041", "/p?a=%e9", "/p?a=%2", "/p?%zz=1", "/p?a=b%26c=d",
    // added after the U-00d1 break-it check: a surrogate pair in CESU form, malformed3 length 2,
    // and the 1024-parameter limit (a bad escape after it, and a 1025th name)
    "/p?a=%ED%A0%80%ED%B0%80", "/p?a=%E2%82%41", "/p?a=%F0%9F%98%80"
};
{
    StringBuilder many = new StringBuilder("/p?");
    for (int i = 0; i < 1024; i++) many.append("k").append(i).append("=1&");
    queries = Arrays.copyOf(queries, queries.length + 2);
    queries[queries.length - 2] = many + "z=%zz";
    queries[queries.length - 1] = many + "z=1";
}
// "order" lists the parameter names in Netty's insertion order (a JSON object may not keep it).
void nettyCase(String kind, String input, String uri) {
    ObjectNode n = cases.addObject(); n.put("kind", kind); n.put("input", input);
    try {
        Map<String, List<String>> ps = new QueryStringDecoder(uri, HttpConstants.DEFAULT_CHARSET, true, 1024, true).parameters();
        ObjectNode v = n.putObject("value");
        ArrayNode order = n.putArray("order");
        for (Map.Entry<String, List<String>> e : ps.entrySet()) { ArrayNode a = v.putArray(e.getKey()); for (String x : e.getValue()) a.add(x); order.add(e.getKey()); }
        n.put("ok", true);
        ObjectNode vv = (ObjectNode) n.remove("value"); n.set("value", vv);
        ArrayNode oo = (ArrayNode) n.remove("order"); n.set("order", oo);
    } catch (Throwable t) { err(n, t); }
}
for (String q : queries) nettyCase("netty_query", q, q);

// Raw (not percent-encoded) bytes in the request target, sent as UTF-8 through Netty's own HTTP
// codec, as the legacy server receives them: the request line is read byte by byte as ISO-8859-1.
// Added from the U-00d1 review.
String[] rawTargets = {
    "/p?a=\u00e9", "/p?uuid=\uff11-1-1-1-1", "/p?year=\uff12\uff10\uff12\uff13&month=1", "/p?a=%C3%A9\u00e9",
    "/p?\u00e9=1", "/p?a=\u20ac%zz", "/p?a=\ud83d\ude00", "/p?a=\u0131&\u0131=2", "/p?a=\u00e9%"
};
// Ktor decodeURLPart, as routing decodes the raw path and each path segment (U-00d1 second
// review). Inputs are raw ASCII targets; raw non-ASCII bytes reach it as ISO-8859-1 characters.
String[] urlParts = {
    "/offices/a%2Db", "%FF", "%E2%82", "a+b", "%zz", "%2", "%", "a%", "%C3%A9", "a%2Fb", "%ED%A0%80",
    "%F0%9F%98%80", "/nope/%zz", "/nope/%2", "%41%42c", "\u00c3\u00a9", "%%41", "%4g", "plain"
};
for (String u : urlParts) {
    ObjectNode n = cases.addObject(); n.put("kind", "ktor_decode_url_part"); n.put("input", u);
    try { String v = io.ktor.http.CodecsKt.decodeURLPart(u, 0, u.length(), java.nio.charset.StandardCharsets.UTF_8); n.put("ok", true); n.put("value", v); }
    catch (Throwable t) { err(n, t); }
}

for (String t : rawTargets) {
    io.netty.channel.embedded.EmbeddedChannel ch = new io.netty.channel.embedded.EmbeddedChannel(new io.netty.handler.codec.http.HttpServerCodec());
    ch.writeInbound(io.netty.buffer.Unpooled.wrappedBuffer(("GET " + t + " HTTP/1.1\r\nHost: x\r\n\r\n").getBytes(java.nio.charset.StandardCharsets.UTF_8)));
    io.netty.handler.codec.http.HttpRequest hr = ch.readInbound();
    if (hr.decoderResult().isFailure()) { ObjectNode n = cases.addObject(); n.put("kind", "netty_raw_target"); n.put("input", t); err(n, hr.decoderResult().cause()); }
    else nettyCase("netty_raw_target", t, hr.uri());
}

void dto(String cls, String json) throws Exception {
    ObjectNode n = cases.addObject(); n.put("kind", "jackson"); n.put("class", cls); n.put("input", json);
    try {
        Object v = legacy.readerFor(legacy.constructType(Class.forName(cls))).readValue(json.getBytes("UTF-8"));
        n.put("ok", true);
        n.set("value", legacy.readTree(legacy.writeValueAsString(v)));
    } catch (Throwable t) { err(n, t); }
}

String U = "123e4567-e89b-12d3-a456-426614174000";
String D = "com.lunatech.chef.api.domain.";
String R = "com.lunatech.chef.api.routes.";
String[] common = { "[]", "\"x\"", "", "null", "5", "{} trailing", "{}{}" };

for (String c : new String[] { D + "NewOffice", R + "UpdatedOffice" }) {
    for (String j : new String[] {
        "{\"city\":\"Rotterdam\",\"country\":\"Netherlands\"}", "{\"city\":\"Paris\"}", "{}",
        "{\"city\":\"R\",\"country\":\"N\",\"extra\":1}", "{\"city\":null,\"country\":\"N\"}",
        "{\"city\":5,\"country\":\"N\"}", "{\"city\":5.5,\"country\":\"N\"}", "{\"city\":1e2,\"country\":\"N\"}", "{\"city\":true,\"country\":\"N\"}",
        "{\"city\":{\"a\":1},\"country\":\"N\"}", "{\"city\":[\"a\"],\"country\":\"N\"}", "{\"City\":\"R\",\"country\":\"N\"}",
        "{\"city\":\"R\",\"country\":\"N\"} trailing", "{\"city\":\"R\",\"city\":\"S\",\"country\":\"N\"}",
        "{\"city\":\"\",\"country\":\"\"}", "{\"city\":\"Ünïcode\",\"country\":\"N\"}", "{\"city\":\"a\\u0000b\",\"country\":\"N\"}",
        "{\"city\":\"R\",\"country\":\"N\"}{}"
    }) dto(c, j);
    for (String j : common) dto(c, j);
}

for (String c : new String[] { D + "NewDish", R + "UpdatedDish" }) {
    for (String j : new String[] {
        "{\"name\":\"Soup\"}", "{\"name\":\"Soup\",\"description\":\"d\",\"isVegetarian\":true,\"isHalal\":true,\"hasNuts\":true,\"hasSeafood\":true,\"hasPork\":true,\"hasBeef\":true,\"isGlutenFree\":true,\"isLactoseFree\":true}",
        "{\"name\":\"Soup\",\"isVegetarian\":\"true\"}", "{\"name\":\"Soup\",\"isVegetarian\":\"false\"}", "{\"name\":\"Soup\",\"isVegetarian\":\"yes\"}",
        "{\"name\":\"Soup\",\"isVegetarian\":1}", "{\"name\":\"Soup\",\"isVegetarian\":0}", "{\"name\":\"Soup\",\"isVegetarian\":2}", "{\"name\":\"Soup\",\"isVegetarian\":-1}",
        "{\"name\":\"Soup\",\"isVegetarian\":1.5}", "{\"name\":\"Soup\",\"isVegetarian\":null}", "{\"name\":\"Soup\",\"description\":null}", "{\"name\":\"Soup\",\"description\":7}",
        "{\"name\":\"Soup\",\"isVegetarian\":\"TRUE\"}", "{\"name\":\"Soup\",\"isVegetarian\":\"True\"}", "{\"name\":\"Soup\",\"isVegetarian\":\"\"}", "{\"name\":\"Soup\",\"isVegetarian\":\" true\"}",
        "{\"name\":\"Soup\",\"isVegetarian\":[]}", "{\"name\":\"Soup\",\"isVegetarian\":{}}", "{}", "{\"description\":\"d\"}", "{\"name\":\"Soup\",\"vegetarian\":true}"
    }) dto(c, j);
    for (String j : common) dto(c, j);
}

for (String c : new String[] { D + "NewMenuWithDishesUuid", R + "UpdatedMenu" }) {
    for (String j : new String[] {
        "{\"name\":\"M\",\"dishesUuids\":[\"" + U + "\"]}", "{\"name\":\"M\",\"dishesUuids\":[]}", "{\"name\":\"M\"}",
        "{\"name\":\"M\",\"dishesUuids\":null}", "{\"name\":\"M\",\"dishesUuids\":[null]}", "{\"name\":\"M\",\"dishesUuids\":\"" + U + "\"}",
        "{\"name\":\"M\",\"dishesUuids\":[\"nope\"]}", "{\"name\":\"M\",\"dishesUuids\":[\"\"]}", "{\"name\":\"M\",\"dishesUuids\":[5]}",
        "{\"name\":\"M\",\"dishesUuids\":[\"" + U + "\",\"" + U + "\"]}", "{\"name\":\"M\",\"dishesUuids\":[\"1-1-1-1-1\"]}"
    }) dto(c, j);
    for (String j : common) dto(c, j);
}

for (String c : new String[] { D + "NewSchedule", R + "UpdatedSchedule" }) {
    for (String d : new String[] {
        "\"2026-12-15\"", "[2026,12,15]", "20437", "\"2026-12-15T10:00:00\"", "\" 2026-12-15 \"", "\"15-12-2026\"",
        "\"2026-1-5\"", "null", "\"\"", "[2026,2,30]", "[2026,12]", "\"2026-12-15Z\"", "\"20437\"", "20437.5",
        "\"2026-12-15T10:00:00Z\"", "[\"2026\",\"12\",\"15\"]", "\"+12026-12-15\"", "-1", "true", "{}", "[2026,12,15,1]", "\"2026-12-15T25:00\"",
        "\"2026-12-15T\"", "\"2026-12-15T10:00:00+02:00\"", "\"2026-12-15T23:30:00Z\""
    }) dto(c, "{\"menuUuid\":\"" + U + "\",\"date\":" + d + ",\"officeUuid\":\"" + U + "\"}");
    dto(c, "{\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\"}");
    for (String u : new String[] { "\"" + U.toUpperCase() + "\"", "\"\"", "null", "\"1-1-1-1-1\"", "\"EjRWeJASNFZ4kBI0VniQEg==\"", "\" " + U + " \"", "5" })
        dto(c, "{\"menuUuid\":" + u + ",\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\"}");
    for (String j : common) dto(c, j);
}

for (String c : new String[] { D + "NewRecurrentSchedule", R + "UpdatedRecurrentSchedule" }) {
    for (String r : new String[] { "7", "\"7\"", "7.9", "null", "\"\"", "true", "3000000000", "-7", "1e1", "\"x\"" })
        dto(c, "{\"menuUuid\":\"" + U + "\",\"officeUuid\":\"" + U + "\",\"repetitionDays\":" + r + ",\"nextDate\":\"2026-12-22\"}");
    dto(c, "{\"menuUuid\":\"" + U + "\",\"officeUuid\":\"" + U + "\",\"nextDate\":\"2026-12-22\"}");
    for (String j : common) dto(c, j);
}

String NU = D + "NewUser";
for (String j : new String[] {
    "{\"name\":\"N\",\"emailAddress\":\"n@x\"}", "{\"name\":\"N\",\"emailAddress\":\"n@x\",\"officeUuid\":null}",
    "{\"name\":\"N\",\"emailAddress\":\"n@x\",\"officeUuid\":\"" + U + "\",\"optOutLunches\":true}", "{\"name\":\"N\"}",
    "{\"name\":\"N\",\"emailAddress\":\"n@x\",\"officeUuid\":\"\"}", "{\"name\":\"N\",\"emailAddress\":null}"
}) dto(NU, j);
for (String j : common) dto(NU, j);

String UU = R + "UpdatedUser";
for (String j : new String[] {
    "{}", "{\"officeUuid\":null}", "{\"officeUuid\":\"" + U + "\",\"optOutLunches\":true}",
    "{\"officeUuid\":\"" + U.toUpperCase() + "\"}", "{\"officeUuid\":\"nope\"}", "{\"officeUuid\":\"1-1-1-1-1\"}",
    "{\"officeUuid\":\"\"}", "{\"officeUuid\":\"EjRWeJASNFZ4kBI0VniQEg==\"}", "{\"officeUuid\":\"123e4567e89b12d3a456426614174000\"}",
    "{\"officeUuid\":5}", "{\"optOutLunches\":null}", "{\"optOutLunches\":\"true\"}", "{\"officeUuid\":\" " + U + "\"}", "{\"officeUuid\":\"   \"}"
}) dto(UU, j);
for (String j : common) dto(UU, j);

String ATT = D + "NewAttendance";
for (String b : new String[] { "true", "false", "\"false\"", "0", "1", "null" })
    dto(ATT, "{\"scheduleUuid\":\"" + U + "\",\"userUuid\":\"" + U + "\",\"isAttending\":" + b + "}");
dto(ATT, "{\"scheduleUuid\":\"" + U + "\",\"userUuid\":\"" + U + "\"}");
dto(ATT, "{\"scheduleUuid\":\"" + U + "\",\"isAttending\":true}");
for (String j : common) dto(ATT, j);

String UATT = R + "UpdatedAttendance";
for (String j : new String[] { "{\"isAttending\":true}", "{}", "{\"isAttending\":\"true\"}", "{\"isAttending\":null}", "{\"attending\":true}", "{\"isAttending\":\"no\"}" }) dto(UATT, j);
for (String j : common) dto(UATT, j);

String EXT = R + "UpdatedExternalAttendance";
for (String c : new String[] { "3", "\"3\"", "3.7", "3.0", "-1", "99999999999", "2147483647", "2147483648", "true", "null", "\"x\"", "\"\"", "1e2", "\" 3\"", "\"3.5\"", "-3.7", "[3]" })
    dto(EXT, "{\"attendancesCount\":" + c + "}");
dto(EXT, "{}");
for (String j : common) dto(EXT, j);

// ---- U-00d2b: the readers of the other 13 types (from the U-00d2 brief review, 2026-12-15) ----
String UATTN = R + "UpdatedAttendance", UUS = R + "UpdatedUser", EXTN = R + "UpdatedExternalAttendance", UMN = R + "UpdatedMenu",
       USC = R + "UpdatedSchedule", ND = D + "NewDish", NATT = D + "NewAttendance";
// Boolean: without a default (isAttending) and with one (optOutLunches)
for (String b : new String[] { "\"null\"", "\"   \"", "\"\\u0001\"", "\"\\ttrue\\n\"", "\"\\u0000true\"", "\" true\"", "\"tRUE\"", "-0", "99999999999",
        "1e0", "\"1\"", "\"0\"", "\"1.0\"", "false", "1.0", "\"FALSE\"", "\"False\"", "\"on\"", "\"t\"", "\"true \"", "123456789012345678901234567890", "-0.0" }) {
    dto(UATTN, "{\"isAttending\":" + b + "}");
    dto(UUS, "{\"optOutLunches\":" + b + "}");
}
// Int
for (String i : new String[] { "\"null\"", "\"   \"", "\"+3\"", "\"\\u0663\"", "\"0003\"", "\"\\t3\\n\"", "\"-2147483648\"", "\"1e2\"", "-2147483648", "-2147483649",
        "2147483647.5", "-2147483648.9", "0.9999999999999999999", "1E400", "-1E400", "-0", "-0.0", "\"-0\"", "\"0x10\"", "\"1.0\"", "1.5e1", "\"2147483648\"",
        "\"\\u00003\"", "{}", "false", "1e-400", "2147483647.0000000001", "\"3 \"", "\"٣٣\"" })
    dto(EXTN, "{\"attendancesCount\":" + i + "}");
// UUID: nullable (officeUuid) and non-null (scheduleUuid)
String B22 = "EjRWeJASNFZ4kBI0VniQEg";
for (String u : new String[] { "\"" + B22 + "\"", "\"" + B22 + "==\"", "\"EjRWeJASNFZ4kBI0Vni-Eg==\"", "\"EjRWeJASNFZ4kBI0Vni_Eg==\"", "\"EjRWeJASNFZ4kBI0Vni+Eg\"",
        "\"EjRWeJASNFZ4kBI0Vni/Eg\"", "\"EjRWeJASNFZ4kBI0VniQEh==\"", "\"AA==AAAAAAAAAAAAAAAAAAAA\"", "\"EjRW EjRWeJASNFZ4kBI0Vng=\"", "\"\\t" + U + "\\u0000\"",
        "\" " + U + "\"", "\"null\"", "true", "[]", "{}", "1.5", "123", "\"\\u0661" + U.substring(1) + "\"", "\"" + U + "x\"", "\"" + U.substring(1) + "\"",
        "\"{" + U.substring(1) + "\"", "\"!!!!!!!!!!!!!!!!!!!!!!!!\"", "\"****************!!!!!!\"", "\"123e4567-e89b-12d3-a456-42661417400G\"",
        "\"123e4567+e89b-12d3-a456-426614174000\"", "\"EjRWeJASNFZ4kBI0VniQEg=\"", "\"EjRWeJASNFZ4kBI0VniQ\"", "\"====EjRWeJASNFZ4kBI0VniQ\"", "\"EjRWeJASNFZ4kBI0VniQE===\"" }) {
    dto(UUS, "{\"officeUuid\":" + u + "}");
    dto(NATT, "{\"scheduleUuid\":" + u + ",\"userUuid\":\"" + U + "\",\"isAttending\":true}");
}
// List<UUID>
for (String l : new String[] { "[\" " + U + " \"]", "[\"   \"]", "[[]]", "\"\"", "{}", "[null,null]", "[\"" + B22 + "==\"]", "\"" + U + "\"", "\"   \"",
        "[\" \"]", "[true]", "[{}]", "[\"" + U + "\",null,\"\"]", "[1.5]", "5", "true", "[[\"" + U + "\"]]" })
    dto(UMN, "{\"name\":\"M\",\"dishesUuids\":" + l + "}");
// LocalDate
for (String d : new String[] { "\"+12026-12-15T10:00\"", "\"-2026-12-15T10:00\"", "\"2026-12-15T10:00:00.123456789\"", "\"2026-12-15T10:00:00.1234567890\"",
        "\"2026-12-15t10:00\"", "\"2026-12-15T10:00z\"", "\"2026-12-15T10:00:00ZZ\"", "\"2026-12-15T10:00:00Z \"", "\"2026-12-15T10\"", "\"2026-12-15T23:59:60\"",
        "\"2026-12-15T24:00\"", "\"   \"", "\"null\"", "\"\\u00002026-12-15\"", "\" 2026-12-15\"", "[]", "[2026,12,15.0]", "[2026,\"12\",15]", "[2026,12,null]",
        "[-5,1,1]", "[999999999,12,31]", "[1000000000,1,1]", "100000000", "365241780471", "365241780472", "-365243219162", "-365243219163",
        "9223372036854775808", "{\"a\":1}", "[\"2026-12-15\"]", "[[2026,12,15]]", "\"2026-12-15T10:00:00.5Z\"", "\"2026-02-29T10:00\"", "\"2026-12-15T10:00:00.\"",
        "\"2026-12-15T1:00\"", "\"2026-12-15T10:00:61\"", "[2026,\"x\",15]", "[2026.5,12,15]", "[null,12,15]", "[\"2026\",12,15]", "\"20261215\"",
        "\"2026-12-15T10:00:00.123+01:00\"", "\"2026-12-15 10:00\"", "\"2026-12-15T\\u0000\"", "0", "-0", "1.0", "[2026,12,15,]" })
    dto(USC, "{\"menuUuid\":\"" + U + "\",\"date\":" + d + ",\"officeUuid\":\"" + U + "\"}");
// added from the U-00d2b break-it check: a number read as UUID text; epoch days at the i64 ends
for (String u : new String[] { "1234567890123456789012", "\"1234567890123456789012\"", "123456789012345678901234" })
    dto(UUS, "{\"officeUuid\":" + u + "}");
for (String d : new String[] { "9223372036854775807", "-9223372036854775808" })
    dto(USC, "{\"menuUuid\":\"" + U + "\",\"date\":" + d + ",\"officeUuid\":\"" + U + "\"}");
// added from the U-00d2b brief review
for (String b : new String[] { "\" \"", "\"true \"", "\"　true\"", "\"\u0085true\"", "\" null \"", "\"NULL\"", "\"Null\"" }) {
    dto(UATTN, "{\"isAttending\":" + b + "}");
    dto(UUS, "{\"optOutLunches\":" + b + "}");
}
for (String i : new String[] { "\"" + "0".repeat(1001) + "3\"", "\"" + "0".repeat(999) + "3\"", "\" null \"", "\"NULL\"", "\" 3\"", "\"+\"", "\"-\"",
        "\"１２３４５６７８９０\"", "\"-0000000003\"", "[]", "\"　3\"" })
    dto(EXTN, "{\"attendancesCount\":" + i + "}");
for (String u : new String[] { "-123456789012345678901", "1234567890123456789e+1", "\"AAAAAAAAAAAAAAAAAAA=AAA=\"", "\"A===AAAAAAAAAAAAAAAAAAAA\"",
        "\"123e4567ée89b-12d3-a456-426614174000\"", "\"123e4567-e89b-12d3-a456-4266141740😀\"", "\"EjRWeJASNFZ4kBI0VniéEg\"", "\" " + U + "\"" }) {
    dto(UUS, "{\"officeUuid\":" + u + "}");
    dto(NATT, "{\"scheduleUuid\":" + u + ",\"userUuid\":\"" + U + "\",\"isAttending\":true}");
}
dto(UMN, "{\"name\":\"M\",\"dishesUuids\":[1234567890123456789012]}");
for (String d : new String[] { "\" 2026-12-15\"", "\"2026-12-15T10:00:00,5\"", "\"2026-12-15T10:60\"", "\"2026-12-15T10:00:\"", "\"2026-12-15TZ\"",
        "\"0000-01-01T00:00\"", "[3000000000,1,1]", "[2026,12,99999999999]", "[2026]", "[2026,[],15]", "[0,1,1]", "-9223372036854775809" })
    dto(USC, "{\"menuUuid\":\"" + U + "\",\"date\":" + d + ",\"officeUuid\":\"" + U + "\"}");
String BOOLS8 = "\"isVegetarian\":true,\"isHalal\":true,\"hasNuts\":true,\"hasSeafood\":true,\"hasPork\":true,\"hasBeef\":true,\"isGlutenFree\":true,\"isLactoseFree\":true";
String BOOLS7 = "\"isVegetarian\":true,\"isHalal\":true,\"hasNuts\":true,\"hasSeafood\":true,\"hasPork\":true,\"hasBeef\":true,\"isGlutenFree\":true";
for (String[] c : new String[][] {
        { D + "NewUser", "{\"name\":null,\"emailAddress\":\"e\",\"officeUuid\":null,\"optOutLunches\":false,\"name\":\"N\"}" },
        { D + "NewUser", "{\"name\":null,\"emailAddress\":\"e\",\"officeUuid\":null,\"name\":\"N\"}" },
        { ND, "{\"name\":null,\"description\":\"d\"," + BOOLS8 + ",\"name\":\"S\"}" },
        { ND, "{\"name\":null,\"description\":\"d\"," + BOOLS7 + ",\"name\":\"S\"}" },
        { USC, "{\"menuUuid\":\"" + U + "\",\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\",\"date\":[]}" },
        { USC, "{\"menuUuid\":\"" + U + "\",\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\",\"date\":\"\"}" },
        { USC, "{\"menuUuid\":\"" + U + "\",\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\",\"menuUuid\":\"  \"}" },
        { EXTN, "{\"attendancesCount\":3,\"attendancesCount\":\" \"}" },
        { NATT, "{\"scheduleUuid\":\"" + U + "\",\"userUuid\":\"" + U + "\",\"isAttending\":true,\"isAttending\":\"yes\"}" } })
    dto(c[0], c[1]);
// added from the U-00d2b break-it check: each dish flag alone, so the fields cannot be swapped
for (String c : new String[] { ND, R + "UpdatedDish" })
    for (String f : new String[] { "isVegetarian", "isHalal", "hasNuts", "hasSeafood", "hasPork", "hasBeef", "isGlutenFree", "isLactoseFree" })
        dto(c, "{\"name\":\"S\",\"description\":\"" + f + "\",\"" + f + "\":true}");
// Build time and duplicates, with and without defaults
for (String[] c : new String[][] {
        { ND, "{\"name\":\"S\",\"isVegetarian\":\"yes\",\"isVegetarian\":true}" }, { ND, "{\"name\":null,\"name\":\"S\"}" },
        { ND, "{\"description\":null,\"name\":\"S\"}" }, { ND, "{\"name\":\"S\",\"description\":\"d\",\"description\":null}" },
        { ND, "{\"name\":\"S\",\"description\":\"d\",\"isVegetarian\":true,\"isHalal\":true,\"hasNuts\":true,\"hasSeafood\":true,\"hasPork\":true,\"hasBeef\":true,\"isGlutenFree\":true,\"isLactoseFree\":true,\"name\":null}" },
        { USC, "{\"menuUuid\":null,\"menuUuid\":\"" + U + "\",\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\"}" },
        { USC, "{\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\",\"menuUuid\":null,\"menuUuid\":\"" + U + "\"}" },
        { USC, "{\"menuUuid\":\"" + U + "\",\"date\":\"2026-12-15\",\"officeUuid\":\"" + U + "\",\"date\":null}" },
        { NATT, "{\"scheduleUuid\":\"" + U + "\",\"userUuid\":\"" + U + "\",\"isAttending\":true,\"isAttending\":null}" },
        { UUS, "{\"optOutLunches\":true,\"optOutLunches\":null}" }, { UUS, "{\"officeUuid\":\"" + U + "\",\"officeUuid\":null}" },
        { UUS, "{\"officeUuid\":\"" + U + "\",\"optOutLunches\":true,\"officeUuid\":null}" },
        { EXTN, "{\"attendancesCount\":3,\"attendancesCount\":null}" }, { EXTN, "{\"attendancesCount\":3,\"attendancesCount\":\"x\"}" },
        { UMN, "{\"dishesUuids\":[],\"name\":\"M\",\"dishesUuids\":null}" }, { UMN, "{\"dishesUuids\":null,\"name\":\"M\",\"dishesUuids\":[]}" },
        { D + "NewRecurrentSchedule", "{\"menuUuid\":\"" + U + "\",\"officeUuid\":\"" + U + "\",\"nextDate\":\"2026-12-22\",\"repetitionDays\":null}" },
        { D + "NewUser", "{\"name\":\"N\",\"emailAddress\":\"e\",\"officeUuid\":null,\"optOutLunches\":null}" },
        { D + "NewUser", "{\"name\":\"N\",\"emailAddress\":\"e\",\"x\":1}" } })
    dto(c[0], c[1]);

// ---- U-00d2a: the receive gate and the tokenizer (from the U-00d2 brief review, 2026-12-15) ----
// Ktor RequestConverter: contentType() = ContentType.parse(header) (the last list item); the charset
// is the first `charset` parameter through Charsets.forName, null when unknown (then UTF-8); the
// JSON match ignores parameters. JacksonConverter: a Unicode charset or US-ASCII reads the bytes,
// any other reads String(bytes, charset).
java.util.Set<String> jacksonEncodings = new java.util.HashSet<>();
for (com.fasterxml.jackson.core.JsonEncoding e : com.fasterxml.jackson.core.JsonEncoding.values()) jacksonEncodings.add(e.getJavaName());
jacksonEncodings.add("US-ASCII");
boolean isUnicode(java.nio.charset.Charset c) {
    return jacksonEncodings.contains(c.name()) || c.equals(java.nio.charset.StandardCharsets.UTF_16) || c.equals(java.nio.charset.Charset.forName("UTF-32"));
}
String[] contentTypes = {
    "application/json", "APPLICATION/JSON", "application/json; charset=UTF-8", "text/plain", "application/vnd.api+json", "application/",
    "", "   ", "*", "*/*", "application / json", "application/json,", "application/json, ", ",", "application/json/x", "app lication/json",
    "application/json;charset=ISO-8859-1;charset=UTF-8", "application/json; CHARSET=iso-8859-1", "application/json;charset=ISO-8859-1, application/json",
    "application/json; charset=\"ISO-8859-1", "application/json; charset=\"IS\\O-8859-1\"", "application/json; charset=\"UTF-8\" x",
    "application/json; charset=", "application/json;charset=bogus", "application/json\t", "text/plain, application/json", "application/json, text/plain",
    "application/json; charset=\"UTF-8\"", "application/json;charset=latin1", "application/json;charset=US-ASCII", "application/json;charset=UTF-16",
    "application/json;charset=windows-1252", "application/json ; charset = ISO-8859-1", "application/json;", "application/json;;", "application/json; x",
    "application/json; =x", "application/json; charset=utf-8; charset=latin1", "Application/Json; Charset=Latin1", "application/json\u00a0", "\u00a0application/json",
    "application/json\u0085", "application/*", "*/json", "application/json; charset=\"\"", "application/json; charset=\"a,b\"", "application/json; charset=ISO-8859-1,",
    "application/json;q=0.5, text/plain", "/json", "application/json x",
    // added from the U-00d2a break-it check
    "application/json; charset=\"ISO-8859-1\" ;x=1", "application/json; charset=\"ISO-8859-1\"x"
};
for (String h : contentTypes) {
    ObjectNode n = cases.addObject(); n.put("kind", "ktor_content_type"); n.put("input", h);
    try {
        io.ktor.http.ContentType ct = io.ktor.http.ContentType.Companion.parse(h);
        ObjectNode v = n.putObject("value");
        v.put("type", ct.getContentType()); v.put("subtype", ct.getContentSubtype());
        v.put("json", ct.withoutParameters().match(io.ktor.http.ContentType.Application.INSTANCE.getJson()));
        java.nio.charset.Charset cs = io.ktor.http.ContentTypesKt.charset(ct);
        if (cs == null) v.putNull("charset"); else v.put("charset", cs.name());
        java.nio.charset.Charset used = cs == null ? java.nio.charset.StandardCharsets.UTF_8 : cs;
        v.put("path", isUnicode(used) ? "bytes" : "reader:" + used.name());
        n.put("ok", true);
        ObjectNode vv = (ObjectNode) n.remove("value"); n.set("value", vv);
    } catch (Throwable t) { err(n, t); }
}
String[] charsetNames = {
    "UTF-8", "utf8", "unicode-1-1-utf-8", "ISO-8859-1", "latin1", "l1", "ISO8859_1", "iso8859-1", "8859_1", "cp819", "IBM819", "csISOLatin1",
    "iso-ir-100", "ISO_8859-1:1987", "819", "ISO_8859-1", "IBM-819", "ISO8859-1", "US-ASCII", "ascii", "us", "646", "default", "iso646-us",
    "cp367", "ANSI_X3.4-1968", "ASCII", "iso-ir-6", "csASCII", "UTF-16", "UTF-16BE", "UTF-32", "windows-1252", "foo", "", " utf-8", "utf-8 ", "UTF_8"
};
for (String c : charsetNames) {
    ObjectNode n = cases.addObject(); n.put("kind", "charset_for_name"); n.put("input", c);
    try {
        java.nio.charset.Charset cs = java.nio.charset.Charset.forName(c);
        ObjectNode v = n.putObject("value"); v.put("name", cs.name()); v.put("bytesPath", isUnicode(cs));
        n.put("ok", true); ObjectNode vv = (ObjectNode) n.remove("value"); n.set("value", vv);
    } catch (Throwable t) { err(n, t); }
}

byte[] hx(String h) { h = h.replace(" ", ""); byte[] b = new byte[h.length() / 2]; for (int i = 0; i < b.length; i++) b[i] = (byte) Integer.parseInt(h.substring(2 * i, 2 * i + 2), 16); return b; }
byte[] u8(String s) { return s.getBytes(java.nio.charset.StandardCharsets.UTF_8); }
byte[] cat(byte[]... parts) { java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream(); for (byte[] x : parts) o.writeBytes(x); return o.toByteArray(); }
String hexOf(byte[] b) { StringBuilder sb = new StringBuilder(); for (byte x : b) sb.append(String.format("%02x", x & 0xff)); return sb.toString(); }
// path: "bytes" = readValue(bytes); "latin1" = readValue(new String(bytes, ISO_8859_1))
void raw(String cls, String path, byte[] body) {
    ObjectNode n = cases.addObject(); n.put("kind", "jackson_raw"); n.put("class", cls); n.put("path", path); n.put("inputHex", hexOf(body));
    try {
        ObjectReader r = legacy.readerFor(legacy.constructType(Class.forName(cls)));
        Object v = path.equals("bytes") ? r.readValue(body) : r.readValue(new String(body, java.nio.charset.StandardCharsets.ISO_8859_1));
        n.put("ok", true);
        if (v == null) n.putNull("value"); else n.set("value", legacy.readTree(legacy.writeValueAsString(v)));
    } catch (Throwable t) { err(n, t); }
}
String UO = R + "UpdatedOffice", NO = D + "NewOffice";
byte[] BOM = hx("efbbbf");
byte[] OK = u8("{\"city\":\"R\",\"country\":\"N\"}");
byte[] cityRaw(byte[] mid) { return cat(u8("{\"city\":\""), mid, u8("\",\"country\":\"N\"}")); }
for (String path : new String[] { "bytes", "latin1" }) {
    raw(UO, path, OK); raw(NO, path, OK);
    raw(UO, path, cat(BOM, OK)); raw(UO, path, cat(BOM, BOM, OK)); raw(UO, path, cat(BOM, u8("{}"))); raw(UO, path, BOM);
    raw(UO, path, cat(BOM, u8("5"))); raw(UO, path, cat(BOM, u8("{"))); raw(UO, path, new byte[0]); raw(UO, path, u8("null"));
    for (String mid : new String[] { "c3a9", "f09f9880", "c0af", "e080af", "eda080", "f4908080", "f888808080", "c3", "ff", "e282", "09", "7f", "00", "1f", "0a", "c2a0", "85" })
        raw(UO, path, cityRaw(hx(mid)));
    raw(UO, path, cat(OK, hx("ff"))); raw(UO, path, cat(u8("{}"), hx("00"))); raw(UO, path, cat(OK, u8(" ] x")));
    raw(UO, path, u8("{\"city\":\"R\",\u00a0\"country\":\"N\"}")); raw(UO, path, cat(u8("{\"city\":\"R\","), hx("85"), u8("\"country\":\"N\"}")));
    raw(UO, path, cat(u8("{\"city\":\"R\","), hx("a0"), u8("\"country\":\"N\"}")));
}
// lexical and String-reader cases (bytes path)
String[] cityValues = {
    "01", "-01", "1.", ".5", "+1", "1e", "1e+", "-", "NaN", "Infinity", "-Infinity", "0x10", "1E400", "1e-400", "-0", "-0.0", "0.10", "1E+2", "3x",
    "0", "12", "-7", "3.14", "2e3", "1.5E-3", "true", "false", "null", "[]", "{}", "[\"R\"]", "\"\"", "\" R \"", "'R'", "tru", "nul", "\"\\/\"", "\"\\'\"",
    "\"\\x41\"", "\"\\U0041\"", "\"\\u00G0\"", "\"\\u0041\"", "\"\\n\\t\\b\\f\\r\\\"\\\\\"", "\"\\u00e9\"", "\"\\ud83d\\ude00\"", "\"\\u0000\"", "\"\\\"",
    "1" + "0".repeat(999), "1" + "0".repeat(1000), "1." + "0".repeat(998), "1." + "0".repeat(999), "-" + "1".repeat(1000), "-" + "1".repeat(1001)
};
for (String c : cityValues) raw(UO, "bytes", u8("{\"city\":" + c + ",\"country\":\"N\"}"));
String[] objects = {
    "{\"city\":\"R\",\"country\":\"N\",}", "{\"city\":\"R\" \"country\":\"N\"}", "{\"city\":\"R\",,\"country\":\"N\"}", "{city:\"R\",\"country\":\"N\"}",
    "/*c*/{\"city\":\"R\",\"country\":\"N\"}", "{\"city\":\"R\",\"country\":\"N\"]", "{\"city\":\"R\",\"country\":\"N\"", "{\"city\" \"R\",\"country\":\"N\"}",
    "{\"city\":\"R\",\"country\":\"N\"}//c", "#{}", "{\"ci\\u0074y\":\"R\",\"country\":\"N\"}", "{\"city\":\"R\",\"country\":\"N\",\"x\":1}",
    "{\"x\":1}", "{\"x\":1,\"city\":\"R\",\"country\":\"N\"}", "{\"city\":{},\"city\":\"S\",\"country\":\"N\"}", "{\"city\":null,\"city\":\"S\",\"country\":\"N\"}",
    "{\"city\":\"R\",\"city\":\"S\",\"country\":\"N\"}", "{\"city\":\"S\",\"city\":null,\"country\":\"N\"}", "{\"city\":\"S\",\"city\":[],\"country\":\"N\"}",
    "{\"city\":\"R\"}", "{\"country\":\"N\"}", "{\"city\":null,\"country\":\"N\"}", "{\"City\":\"R\",\"country\":\"N\"}",
    "\f{\"city\":\"R\",\"country\":\"N\"}", "\u000b{\"city\":\"R\",\"country\":\"N\"}", "\t\r\n {\"city\":\"R\",\"country\":\"N\"} \n",
    "]", "{} ]", "true", "\"3\"", "\"\"", "   ", "[{\"city\":\"R\",\"country\":\"N\"}]", "{\"city\":\"R\",\"country\":\"N\"}{", "{\"\":1,\"city\":\"R\",\"country\":\"N\"}",
    "{\"city\":\"R\",\"country\":\"N\"} {\"city\":\"S\"}", "{\"city\":\"R\",\"country\":\"N\"}]", "{\"city\":1,\"country\":true}", "{\"city\":\"a\\u0000b\",\"country\":\"N\"}"
};
for (String o : objects) raw(UO, "bytes", u8(o));
// added from the U-00d2a break-it check: near-literals in an otherwise valid object, floats over 1000 digits
for (String c : new String[] { "trux", "nulx", "fals", "1." + "0".repeat(1000), "1" + "0".repeat(999) + ".0", "1." + "0".repeat(998) + "e1", "1." + "0".repeat(997) + "e1" })
    raw(UO, "bytes", u8("{\"country\":\"N\",\"city\":" + c + "}"));
// added from the U-00d2a code review: the null check runs when every field has been seen once
for (String o : new String[] {
    "{\"country\":\"N\",\"city\":null,\"city\":\"R\"}", "{\"city\":null,\"country\":\"N\",\"city\":\"R\"}",
    "{\"country\":null,\"city\":\"R\",\"country\":\"N\"}", "{\"city\":\"R\",\"country\":\"N\",\"city\":null}",
    "{\"city\":\"R\",\"country\":\"N\",\"city\":\"S\"}", "{\"city\":\"R\",\"country\":\"N\",\"x\":1}",
    "{\"city\":" + "[".repeat(100) + "]".repeat(100) + ",\"country\":\"N\"}", "{\"x\":" + "[".repeat(100) + "]".repeat(100) + "}" })
    raw(UO, "bytes", u8(o));

System.out.println(out.writerWithDefaultPrettyPrinter().writeValueAsString(cases));
/exit
