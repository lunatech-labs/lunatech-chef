// JVM oracle for `getUserNameFromEmail` (U-03): what the LEGACY function answers, so the Rust
// `domain::user::name_from_email` is tested against evidence. Read-only on the legacy.
//
// Run from the repository root, after `.modernisation/golden/capture/run-legacy.sh` has built
// build/install/lunatech-chef, with the legacy toolchain JDK 25 (the same command as `oracle.jsh`):
//   JDK25=<any JDK 25; the answers in jvm-oracle-names.json were made with 25.0.5.1 (Unicode 16) on 2026-12-17>
//   CP=$(sed -n 's/^CLASSPATH=//p' build/install/lunatech-chef/bin/lunatech-chef | sed "s#\$APP_HOME#$PWD/build/install/lunatech-chef#g")
//   $JDK25/bin/jshell -s -J-Duser.timezone=Europe/Amsterdam -J-Duser.language=en -J-Duser.country=NL \
//       --class-path "$CP" chef-rs/crates/chef/tests/fixtures/jvm/oracle-names.jsh \
//       > chef-rs/crates/chef/tests/fixtures/jvm/jvm-oracle-names.json

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import com.lunatech.chef.api.persistence.services.UsersServiceKt;

ObjectMapper out = new ObjectMapper();
ArrayNode cases = out.createArrayNode();

String[] emails = {
    "normal.user@lunatech.nl", "admin.user@lunatech.nl", "a@b", "x", "", "@lunatech.nl", "a@b@c", "john@x.y",
    "john.smith@x.y", "JOHN.SMITH@x.y", "John.Smith@x.y", "j.s@x.y", "a..b@x.y", ".a@x.y", "a.@x.y", ".@x.y", "..@x.y",
    "1.2@x.y", "john-paul.o'neil@x.y", "john_smith@x.y", "+tag.a@x.y", " a.b@x.y", "a. b@x.y",
    "josé.garcía@x.y", "émile.zola@x.y", "ñandu@x.y", "åse.ørn@x.y", "ümit.älter@x.y",
    "straße.ßeta@x.y", "ßx@x.y", "ß@x.y", "ﬁnn@x.y", "ﬃx@x.y", "ﬆa@x.y", "ﬀ@x.y",
    "ևa@x.y", "ŉn@x.y", "ǰa@x.y", "ΐa@x.y",
    "ǆa@x.y", "ǉa@x.y", "ǌb@x.y", "ǳc@x.y", "ǅa@x.y", "Ǆa@x.y",
    "ᾀa@x.y", "ᾳa@x.y", "ᾂa@x.y", "ᾷa@x.y", "ῳa@x.y", "ᾲa@x.y", "ᾼx@x.y",
    "αβγ.δε@x.y", "алекс.иван@x.y", "აბგ@x.y", "ა.ბ@x.y",
    "𐐨a@x.y", "𐐨.𐐩@x.y", "😀a@x.y",
    "ª@x.y", "ʰa@x.y", "ⅰ@x.y", "ⓐb@x.y", "ıa@x.y", "i@x.y", "İa@x.y",
    "中文.名@x.y", "اب@x.y", "अ.आ@x.y", "áb.c@x.y", "́a@x.y"
};
for (String e : emails) {
    ObjectNode n = out.createObjectNode();
    n.put("email", e);
    try { n.put("name", UsersServiceKt.getUserNameFromEmail(e)); }
    catch (Throwable t) { n.put("error", t.getClass().getName()); }
    cases.add(n);
}
System.out.println(out.writerWithDefaultPrettyPrinter().writeValueAsString(cases));
/exit
