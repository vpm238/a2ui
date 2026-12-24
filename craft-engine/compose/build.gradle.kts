// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

plugins {
  kotlin("jvm") version "2.5.0"
  kotlin("plugin.compose") version "2.5.0"
  id("org.jetbrains.compose") version "1.13.0"
}

kotlin { jvmToolchain(21) }

val composeVersion = "1.13.0"

dependencies {
  // On Android, the same classes come from androidx.compose.
  api("org.jetbrains.compose.foundation:foundation:$composeVersion")
  api("org.jetbrains.compose.material3:material3:$composeVersion")
  api("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")
  implementation("net.java.dev.jna:jna:5.19.1")

  testImplementation(kotlin("test-junit"))
  testImplementation("org.jetbrains.compose.ui:ui-test:$composeVersion")
}

// The engine is a Rust library. CRAFT_LIBRARY names a prebuilt one; otherwise cargo builds it.
val target = file(System.getenv("CARGO_TARGET_DIR") ?: "../target")
val libraryName = System.mapLibraryName("craft_uniffi")
val prebuilt: String? = System.getenv("CRAFT_LIBRARY")
val library = file(prebuilt ?: "$target/release/$libraryName")

fun Exec.cargo(vararg arguments: String) {
  workingDir = file("..")
  commandLine("cargo", *arguments)
}

val buildEngine by tasks.registering(Exec::class) {
  onlyIf { prebuilt == null }
  cargo("build", "--release", "-p", "craft-uniffi")
}

val buildBindgen by tasks.registering(Exec::class) {
  cargo("build", "-p", "craft-uniffi", "--features", "bindgen")
}

val generateBindings by tasks.registering(Exec::class) {
  dependsOn(buildBindgen)
  // The generator reads symbols that the release profile strips, so it gets the debug build.
  val debugLibrary = "$target/debug/$libraryName"
  val output = layout.buildDirectory.dir("generated/craft")
  inputs.file(debugLibrary)
  outputs.dir(output)
  cargo(
    "run", "-p", "craft-uniffi", "--features", "bindgen", "--bin", "uniffi-bindgen", "--",
    "generate", debugLibrary, "--language", "kotlin", "--no-format",
    "--out-dir", output.get().asFile.path,
  )
}

kotlin.sourceSets.main { kotlin.srcDir(generateBindings) }

tasks.withType<Test>().configureEach {
  dependsOn(buildEngine)
  systemProperty("uniffi.component.craft.libraryOverride", library.path)
  systemProperty("java.awt.headless", "true")
  testLogging { events("passed", "failed", "skipped") }
}

tasks.test {
  inputs.file(library)
  inputs.dir("../examples/flight_card")
  filter { excludeTestsMatching("*Screenshots") }
}

/** Writes PNGs of the flight card, to look at: gradle screenshots -Pshots=some/directory */
tasks.register<Test>("screenshots") {
  testClassesDirs = sourceSets.test.get().output.classesDirs
  classpath = sourceSets.test.get().runtimeClasspath
  filter { includeTestsMatching("*Screenshots") }
  val directory = providers.gradleProperty("shots").map { file(it) }
    .orElse(layout.buildDirectory.dir("shots").map { it.asFile })
  systemProperty("shots", directory.get().path)
  outputs.upToDateWhen { false }
}
