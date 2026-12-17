// JVM oracle for the Slack client (U-09): what the LEGACY's own `SlackApiClient` (Ktor client with the
// Apache5 engine, as `Application.kt:141-142` builds it) sends and how it reads the answers, against a
// small HTTP server inside this script. Read-only on the legacy. The Rust `integrations::slack` is
// tested against these answers.
//
// Run from the repository root (the same command as `oracle.jsh`):
//   JDK25=<any JDK 25; jvm-oracle-slack-client.json was made with 25.0.5.1 on 2026-12-17>
//   CP=$(sed -n 's/^CLASSPATH=//p' build/install/lunatech-chef/bin/lunatech-chef | sed "s#\$APP_HOME#$PWD/build/install/lunatech-chef#g")
//   $JDK25/bin/jshell -s -J-Duser.timezone=Europe/Amsterdam -J-Duser.language=en -J-Duser.country=NL \
//       --class-path "$CP" chef-rs/crates/chef/tests/fixtures/jvm/oracle-slack-client.jsh \
//       | sed -n '/@@BEGIN@@/,/@@END@@/p' | sed '1d;$d' > chef-rs/crates/chef/tests/fixtures/jvm/jvm-oracle-slack-client.json
// (the legacy's logger writes to the same output: the JSON is between the two markers)

import com.fasterxml.jackson.databind.*;
import com.fasterxml.jackson.databind.node.*;
import com.lunatech.chef.api.slackbot.*;
import com.sun.net.httpserver.*;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.atomic.*;
import kotlin.coroutines.*;
import kotlinx.coroutines.BuildersKt;
import io.ktor.client.HttpClient;
import io.ktor.client.HttpClientJvmKt;

ObjectMapper out = new ObjectMapper();
ObjectNode root = out.createObjectNode();
AtomicReference<String> answer = new AtomicReference<>("");
List<ObjectNode> seen = Collections.synchronizedList(new ArrayList<>());
HttpServer server = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
server.createContext("/", ex -> {
    ObjectNode n = out.createObjectNode();
    n.put("path", ex.getRequestURI().getPath());
    n.put("method", ex.getRequestMethod());
    n.put("authorization", String.valueOf(ex.getRequestHeaders().getFirst("Authorization")));
    n.put("contentType", String.valueOf(ex.getRequestHeaders().getFirst("Content-Type")));
    n.put("body", new String(ex.getRequestBody().readAllBytes(), StandardCharsets.UTF_8));
    seen.add(n);
    byte[] b = answer.get().getBytes(StandardCharsets.UTF_8);
    ex.getResponseHeaders().add("Content-Type", "application/json");
    ex.sendResponseHeaders(200, b.length == 0 ? -1 : b.length);
    if (b.length > 0) ex.getResponseBody().write(b);
    ex.close();
});
server.start();
String base = "http://127.0.0.1:" + server.getAddress().getPort();
HttpClient http = HttpClientJvmKt.HttpClient(cfg -> kotlin.Unit.INSTANCE);
SlackApiClient client = new SlackApiClient("xoxp-test", http, base);

interface Call { Object run(Continuation<? super Object> c) throws Exception; }
Object block(Call c) throws Throwable { return BuildersKt.runBlocking(EmptyCoroutineContext.INSTANCE, (scope, cont) -> { try { return c.run((Continuation<? super Object>) cont); } catch (Exception e) { throw new RuntimeException(e); } }); }

String[] users = { "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"deleted\":false,\"profile\":{\"email\":\"a@x.y\"}},{\"id\":\"U2\",\"deleted\":true,\"profile\":{\"email\":\"b@x.y\"}},{\"id\":\"U3\",\"profile\":{}}]}", "{\"ok\":false,\"error\":\"invalid_auth\"}", "{\"ok\":null,\"members\":[]}", "{\"members\":[]}", "{\"ok\":\"true\",\"members\":[]}", "{\"ok\":1,\"members\":[]}", "{\"ok\":true}", "{\"ok\":true,\"members\":null}", "{\"ok\":true,\"members\":[]}", "{\"ok\":true,\"members\":[{\"profile\":{}}]}", "{\"ok\":true,\"members\":[{\"id\":null}]}", "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"deleted\":null}]}", "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"deleted\":\"true\"}]}", "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"deleted\":1}]}", "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"profile\":null}]}", "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"profile\":{\"email\":null}}]}", "{\"ok\":true,\"members\":[{\"id\":\"U1\",\"profile\":{\"email\":5}}]}", "{\"ok\":true,\"members\":[{\"id\":7}]}", "{\"ok\":true,\"members\":[null]}", "{\"ok\":true,\"members\":[\"x\"]}", "{\"ok\":true,\"members\":{}}", "<html>bad</html>", "", "{\"ok\":true,\"members\":[]} trailing", "[]", "null", "5", "{\"ok\":true,\"members\":[],\"extra\":{\"a\":[1]},\"response_metadata\":{\"next_cursor\":\"abc\"}}", "{\"ok\":true,\"ok\":false,\"members\":[]}", "{\"ok\":false,\"members\":[{\"id\":\"U1\"}]}", "{\"ok\":true,\"members\":[{\"id\":\"U\\u00e9\",\"profile\":{\"email\":\"\\u00c9@x.y\"}}]}" };
String[] opens = { "{\"ok\":true,\"channel\":{\"id\":\"D1\"}}", "{\"ok\":true,\"channel\":null}", "{\"ok\":true}", "{\"ok\":true,\"channel\":{}}", "{\"ok\":true,\"channel\":{\"id\":5}}", "{\"ok\":true,\"channel\":{\"id\":null}}", "{\"ok\":false,\"error\":\"user_not_found\"}", "{\"ok\":false,\"channel\":{\"id\":\"D1\"}}", "{\"channel\":{\"id\":\"D1\"}}", "{\"ok\":null,\"channel\":{\"id\":\"D1\"}}", "{\"ok\":true,\"channel\":\"D1\"}", "{\"ok\":true,\"channel\":[]}", "garbage", "" };
String[] posts = { "{\"ok\":true}", "{\"ok\":false,\"error\":\"channel_not_found\"}", "{\"ok\":null}", "{}", "{\"ok\":\"true\"}", "{\"ok\":\"false\"}", "{\"ok\":1}", "{\"ok\":0}", "{\"ok\":\"yes\"}", "{\"ok\":true,\"error\":5}", "garbage", "", "{\"ok\":true} x" };

ArrayNode u = root.putArray("users_list");
for (String a : users) { ObjectNode n = u.addObject(); n.put("answer", a); answer.set(a); seen.clear();
    try { List<SlackUser> r = (List<SlackUser>) block(c -> client.usersList(c));
        ArrayNode arr = n.putArray("users"); for (SlackUser s : r) { ArrayNode p = arr.addArray(); p.add(s.getId()); p.add(s.getDeleted()); if (s.getEmail() == null) p.addNull(); else p.add(s.getEmail()); }
    } catch (Throwable e) { Throwable r = e; while (r.getCause() != null) r = r.getCause(); n.put("error", r.getClass().getName()); }
    if (!seen.isEmpty() && !root.has("request_users_list")) root.set("request_users_list", seen.get(0)); }
ArrayNode o = root.putArray("open_conversation");
for (String a : opens) { ObjectNode n = o.addObject(); n.put("answer", a); answer.set(a); seen.clear();
    try { Object r = block(c -> client.openConversation("U1 \u00e9&x", c)); if (r == null) n.putNull("channel"); else n.put("channel", (String) r);
    } catch (Throwable e) { Throwable r = e; while (r.getCause() != null) r = r.getCause(); n.put("error", r.getClass().getName()); }
    if (!seen.isEmpty() && !root.has("request_open")) root.set("request_open", seen.get(0)); }
ArrayNode p = root.putArray("post_message");
for (String a : posts) { ObjectNode n = p.addObject(); n.put("answer", a); answer.set(a); seen.clear();
    try { Object r = block(c -> client.postMessage("D1", "hi there & more", "[{\"text\":\"x\"}]", c)); n.put("ok", (Boolean) r);
    } catch (Throwable e) { Throwable r = e; while (r.getCause() != null) r = r.getCause(); n.put("error", r.getClass().getName()); }
    if (!seen.isEmpty() && !root.has("request_post")) root.set("request_post", seen.get(0)); }
answer.set("{\"ok\":true}"); seen.clear();
block(c -> client.postMessage("D\u00e9", "a*b~c!d'e(f)g \u00e9 \ud83d\ude00 \n\t%+&=", "[{\"text\":\"*Day*: x\"}]", c));
root.set("request_post_special", seen.get(0));
System.out.println("@@BEGIN@@");
System.out.println(out.writerWithDefaultPrettyPrinter().writeValueAsString(root));
System.out.println("@@END@@");
server.stop(0);
/exit
