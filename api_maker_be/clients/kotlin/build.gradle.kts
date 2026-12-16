// Keep your Supabase client of Kotlin (supabase-kt) or Java, and run your project on the API Maker engine of your app's
// api_maker/ folder.
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("jvm") version "2.4.21"
    kotlin("plugin.serialization") version "2.4.21"
    `java-library`
    `maven-publish`
    signing
}

group = "dev.apimaker"
version = "4.7.0"

repositories {
    mavenCentral()
}

dependencies {
    api(platform("io.github.jan-tennert.supabase:bom:3.9.0"))
    api("io.github.jan-tennert.supabase:supabase-kt")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.11.0")
    testImplementation(kotlin("test"))
    // supabase-kt leaves the HTTP engine to the app : the tests take Ktor's CIO, of the Ktor of supabase-kt.
    testRuntimeOnly("io.ktor:ktor-client-cio:3.6.0")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

// Built for Java 17 and later, by any JDK from 17 on : no toolchain to find or to download. Maven Central asks for the
// sources and the documentation of a library beside it (the documentation jar is empty : the API is Kotlin's).
java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
    withSourcesJar()
    withJavadocJar()
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
        freeCompilerArgs.add("-Xjdk-release=17")
        allWarningsAsErrors.set(true)
    }
}

tasks.test {
    useJUnitPlatform()
    testLogging {
        events("passed", "skipped", "failed")
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
    }
}

// The release (scripts/release/clients.sh) publishes the library into build/bundle, a folder laid out as a Maven
// repository, and zips it for the Central Portal of Maven Central. The group and the artifact come from
// clients/names.json (`group` above, `rootProject.name` of settings.gradle.kts). Signed when the release gives a key :
// ORG_GRADLE_PROJECT_signingKey (an armored private key) and ORG_GRADLE_PROJECT_signingPassword.
publishing {
    publications {
        create<MavenPublication>("maven") {
            from(components["java"])
            pom {
                name.set(rootProject.name)
                description.set(
                    "Keep your Supabase client of Kotlin (supabase-kt) or Java, and run your project on the API Maker engine of your app's api_maker/ folder.",
                )
                url.set("https://apimaker.dev")
                licenses {
                    license {
                        name.set("The Apache License, Version 2.0")
                        url.set("https://www.apache.org/licenses/LICENSE-2.0.txt")
                    }
                }
                developers {
                    developer {
                        name.set("SAVA Info Systems")
                        url.set("https://apimaker.dev")
                    }
                }
                scm {
                    url.set("https://apimaker.dev")
                }
            }
        }
    }
    repositories {
        maven {
            name = "bundle"
            url = uri(layout.buildDirectory.dir("bundle"))
        }
    }
}

signing {
    val key = findProperty("signingKey") as String?
    if (key != null) {
        useInMemoryPgpKeys(key, findProperty("signingPassword") as String?)
        sign(publishing.publications["maven"])
    }
}
