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
  id("com.android.application") version "8.13.2"
  kotlin("android") version "2.2.21"
}

android {
  namespace = "craft.lynx"
  compileSdk = 36
  buildToolsVersion = "36.0.0"
  defaultConfig {
    applicationId = "craft.lynx.sample"
    minSdk = 24
    targetSdk = 36
  }
  sourceSets["main"].apply {
    // What build_engine.sh makes, and the sample app that `npm run build` makes.
    kotlin.srcDir("build/engine/kotlin")
    jniLibs.srcDir("build/engine/jniLibs")
    assets.srcDir("../dist")
  }
  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
  }
  packaging { jniLibs.pickFirsts += "**/libc++_shared.so" }
}

kotlin { jvmToolchain(21); compilerOptions { jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17 } }

val lynx = "4.3.0"

dependencies {
  // The engine's Kotlin interface calls it through JNA.
  implementation("net.java.dev.jna:jna:5.19.1@aar")

  implementation("org.lynxsdk.lynx:lynx:$lynx")
  implementation("org.lynxsdk.lynx:lynx-jssdk:$lynx")
  implementation("org.lynxsdk.lynx:lynx-trace:$lynx")
  implementation("org.lynxsdk.lynx:primjs:$lynx")
  implementation("org.lynxsdk.lynx:lynx-service-log:$lynx")
  // The elements <input> and <svg>.
  implementation("org.lynxsdk.lynx:xelement-input:$lynx")
  implementation("org.lynxsdk.lynx:xelement-svg:$lynx")
  implementation("org.lynxsdk.lynx:servalsvg:0.0.2")
}
