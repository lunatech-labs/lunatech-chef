import com.github.gradle.node.npm.task.NpmTask

plugins {
    id("io.ktor.plugin") version "3.6.3"
    id("com.github.node-gradle.node") version "7.1.0"
    id("org.jlleitschuh.gradle.ktlint") version "14.2.0"
    id("org.jetbrains.kotlin.jvm") version "2.4.20"
    id("org.jetbrains.kotlin.plugin.serialization") version "2.4.20"
    id("com.github.autostyle") version "4.0.1"
    id("com.avast.gradle.docker-compose") version "0.17.21"
}

application {
    group = "com.lunatech"
    version = "0.0.1"
    mainClass = "io.ktor.server.netty.EngineMain"
}

kotlin {
    jvmToolchain(25)
}

sourceSets {
    main {
        java.srcDirs("src/main")
    }
    test {
        java.srcDirs("src/test")
        // Reuse the local dev Keycloak realm as a test fixture
        resources.srcDir("dockerdev/keycloak")
    }
}

repositories {
    mavenLocal()
    mavenCentral()
}

dependencies {
    implementation("io.github.microutils:kotlin-logging-jvm:3.0.5")
    implementation("ch.qos.logback:logback-classic:1.6.10")
    implementation("com.newrelic.logging:logback:3.5.0")
    implementation("org.apache.logging.log4j:log4j-core:2.26.1")

    implementation("com.fasterxml.jackson.datatype:jackson-datatype-jsr310:2.23.1")
    implementation("io.github.config4k:config4k:0.7.0")
    implementation("org.flywaydb:flyway-core:13.15.0")
    implementation("org.flywaydb:flyway-database-postgresql:13.15.0")
    implementation("org.ktorm:ktorm-core:4.2.1")
    implementation("com.zaxxer:HikariCP:7.1.0")
    implementation("org.postgresql:postgresql:42.7.15")
    implementation("org.quartz-scheduler:quartz:2.5.2")

    implementation("io.ktor:ktor-server-status-pages")
    implementation("io.ktor:ktor-server-default-headers")
    implementation("io.ktor:ktor-server-cors")
    implementation("io.ktor:ktor-server-content-negotiation-jvm")
    implementation("io.ktor:ktor-server-netty-jvm")
    implementation("io.ktor:ktor-server-core-jvm")
    implementation("io.ktor:ktor-server-host-common-jvm")
    implementation("io.ktor:ktor-server-auth")
    implementation("io.ktor:ktor-server-auth-jwt")
    implementation("io.ktor:ktor-server-sessions-jvm")
    implementation("io.ktor:ktor-client-apache5")
    implementation("io.ktor:ktor-serialization-jackson")

    implementation("org.apache.poi:poi-ooxml:6.0.1")
    implementation("io.ktor:ktor-client-core-jvm")
    implementation("io.ktor:ktor-client-logging-jvm")

    implementation("org.simplejavamail:simple-java-mail:9.3.13")

    testImplementation("io.ktor:ktor-server-test-host")
    testImplementation("io.ktor:ktor-client-content-negotiation")
    testImplementation("io.ktor:ktor-client-mock")
    testImplementation("org.junit.jupiter:junit-jupiter:6.1.3")
    testImplementation("org.testcontainers:testcontainers:2.0.5")
    testImplementation("org.testcontainers:testcontainers-junit-jupiter:2.0.5")
    testImplementation("org.testcontainers:testcontainers-postgresql:2.0.5")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher:6.1.3")
}

tasks.test {
    useJUnitPlatform()
    // Required for Testcontainers with Colima
    environment("TESTCONTAINERS_DOCKER_SOCKET_OVERRIDE", "/var/run/docker.sock")
}

tasks.register("buildAll") {
    dependsOn(tasks.assemble, buildFrontApp)
}

// Local development only. Clever Cloud deploys with "gradle run" (see clevercloud/gradle.json),
// so the run task itself must never depend on Docker Compose.
dockerCompose {
    // Use the standalone docker-compose binary, which both Docker Desktop and podman setups provide
    useDockerComposeV2 = false
}

tasks.register("devRun") {
    group = "application"
    description = "Starts Postgres and Keycloak via Docker Compose, then runs the application"
    dependsOn("composeUp", tasks.named("run"))
}

tasks.named("run") {
    mustRunAfter("composeUp")
}

val installReactApp =
    tasks.register<NpmTask>("installReactApp") {
        args = listOf("ci", "--prefix", "./frontend/")
    }

val buildFrontApp =
    tasks.register<NpmTask>("buildFrontApp") {
        dependsOn(installReactApp)
        args = listOf("run", "build", "--prefix", "./frontend/")
    }
