// Sweep of `getUserNameFromEmail` over every Unicode scalar value (U-03): for each code point c,
// the legacy answer for "<c>a.b@x.y", the first four code points, one line per code point:
// `HEX NAME-AS-HEX-CODEPOINTS`. Compare with the Rust side (`user_names.rs`, the ignored test
// `dump_every_scalar`) when the toolchain or the JDK changes. Command as `oracle-names.jsh`.
import com.lunatech.chef.api.persistence.services.UsersServiceKt;
StringBuilder sb = new StringBuilder();
for (int cp = 0; cp <= 0x10FFFF; cp++) {
    if (cp >= 0xD800 && cp <= 0xDFFF) continue;
    String name = UsersServiceKt.getUserNameFromEmail(new String(Character.toChars(cp)) + "a.b@x.y");
    sb.append(Integer.toHexString(cp)).append(' ');
    int n = 0;
    for (int i = 0; i < name.length() && n < 4; n++) { int c = name.codePointAt(i); sb.append(Integer.toHexString(c)).append(n < 3 ? "," : ""); i += Character.charCount(c); }
    sb.append('\n');
}
System.out.print(sb);
/exit
