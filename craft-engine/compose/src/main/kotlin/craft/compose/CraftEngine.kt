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

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import uniffi.craft.CraftException
import uniffi.craft.HostFunction
import uniffi.craft.CraftEngine as NativeEngine

/**
 * The registered templates, building blocks and functions. Make one for the app, and close it if
 * the app stops using it.
 *
 * Views that are open notice a change, such as an edited template, and show it. Only the templates
 * of the library that changed lose their local state. Methods that take a template throw a
 * [CraftException] if it is not valid.
 */
class CraftEngine(limits: JsonObject = JsonObject(emptyMap())) : AutoCloseable {
  internal val native: NativeEngine = NativeEngine.withLimits(limits.toString())

  /** Goes up with every change. It is snapshot state, so a CraftView that reads it recomposes. */
  internal var version by mutableIntStateOf(0)
    private set

  /** Declares the app's building blocks: an object from each name to its metadata, as JSON. */
  fun setBuildingBlocks(library: String, widgets: String) =
    change { native.setBuildingBlocks(library, widgets) }

  /**
   * Lets the templates of a library use everything, also when the library is replaced. For templates
   * that your own team writes. A library that is neither trusted nor limited may use nothing, not
   * even building blocks.
   */
  fun trustLibrary(library: String) = change { native.trustLibrary(library) }

  /**
   * Limits what the templates of a library may use, for templates that you don't trust. They may use
   * nothing that is not listed, except what another component passes them as an argument.
   */
  fun limitLibrary(
    library: String,
    data: Set<String> = emptySet(),
    events: Set<String> = emptySet(),
    imports: Set<String> = emptySet(),
  ) = change {
    val permissions = mapOf("data" to data, "events" to events, "imports" to imports)
    val json = JsonObject(permissions.mapValues { JsonArray(it.value.map(::JsonPrimitive)) })
    native.limitLibrary(library, json.toString())
  }

  /** Registers the source of a template library, or replaces it. */
  fun addSource(library: String, source: String) = change { native.addSource(library, source) }

  /** Registers a compiled template library, which loads faster. */
  fun addCompiled(library: String, blob: ByteArray) = change { native.addCompiled(library, blob) }

  /**
   * Registers a function that templates call as `library::name`. [parameters] is a JSON object from
   * each parameter to its type: number, string, boolean, list or any. If [function] throws, the
   * template shows an error in that place. It runs while a view renders, so it must be quick and
   * must not call back into the view.
   */
  fun setFunction(
    library: String,
    name: String,
    parameters: String,
    function: (JsonObject) -> JsonElement,
  ) = change {
    val body = object : HostFunction {
      override fun call(arguments: String): String =
        function(Json.parseToJsonElement(arguments).jsonObject).toString()
    }
    native.setFunction(library, name, parameters, body)
  }

  override fun close() = native.close()

  private inline fun change(action: () -> Unit) {
    action()
    version++
  }
}
