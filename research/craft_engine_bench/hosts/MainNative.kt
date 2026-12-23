/*
 * Copyright 2024 Google LLC
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     https://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)

import craft.runBench
import kotlin.time.TimeSource
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.usePinned
import platform.posix.fclose
import platform.posix.fopen
import platform.posix.fread

private fun load(path: String): ByteArray {
  val f = fopen(path, "rb") ?: error(path)
  val buffer = ByteArray(1 shl 20)
  val n = buffer.usePinned { fread(it.addressOf(0), 1.convert(), buffer.size.convert(), f) }
  fclose(f)
  return buffer.copyOf(n.toInt())
}

fun main(args: Array<String>) {
  val start = TimeSource.Monotonic.markNow()
  runBench("kotlin-native", { load("${args[0]}/$it.bin") }, { start.elapsedNow().inWholeNanoseconds / 1e6 }, ::println)
}
