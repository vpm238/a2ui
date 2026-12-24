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

package craft.compose

import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject

private fun example(name: String) = File("../examples/flight_card/$name").readText()

val blocksJson = example("blocks.json")

val flight: JsonObject = json(example("arguments.json"))

fun flight(status: String) = JsonObject(flight + ("status" to JsonPrimitive(status)))

fun flightEngine() = CraftEngine().apply {
  setBuildingBlocks("core", blocksJson)
  listOf("ui", "travel", "main").forEach(::trustLibrary)
  addSource("ui", example("ui.craft"))
  addSource("travel", example("travel.craft"))
}

/** An engine with one library, `main`. */
fun engineOf(source: String) = CraftEngine().apply {
  setBuildingBlocks("core", blocksJson)
  listOf("ui", "travel", "main").forEach(::trustLibrary)
  addSource("main", "import core;\n$source")
}

fun json(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

/** The standard blocks, which also note the type of each one that is composed. */
fun countingBlocks(composed: MutableList<String>): Map<String, Block> =
  materialBlocks.mapValues { (type, block) ->
    { args ->
      composed += describe(type, args["text"])
      block(args)
    }
  }

private fun describe(type: String, text: JsonElement?) =
  if (text is JsonPrimitive) "$type ${text.content}" else type
