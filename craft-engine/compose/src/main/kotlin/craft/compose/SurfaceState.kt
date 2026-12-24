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

import androidx.compose.runtime.Composable
import androidx.compose.runtime.RememberObserver
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import uniffi.craft.CraftException

/** A view of the engine's. Its props are snapshot state, so a change recomposes this view alone. */
internal class Node(val type: String, props: JsonObject) {
  var props by mutableStateOf(props)
}

internal data class Media(
  val width: Float,
  val height: Float,
  val platform: String,
  val reducedMotion: Boolean,
)

internal data class Inputs(
  val arguments: JsonObject,
  val data: JsonElement,
  val media: Media,
  val engineVersion: Int,
)

/**
 * Keeps the views of one template and applies the engine's patches to them. See
 * docs/patch-format.md. It belongs to a composition, which closes it.
 */
internal class SurfaceState(
  private val engine: CraftEngine,
  library: String,
  widget: String,
  blocks: Map<String, Block>,
  hostViews: Map<String, @Composable () -> Unit>,
) : RememberObserver {
  private val native = engine.native.open(library, widget)
  var blocks by mutableStateOf(blocks)
  var hostViews by mutableStateOf(hostViews)
  var onEvent: (CraftEvent) -> Unit = {}
  var onError: (String) -> Unit = {}

  var root by mutableStateOf<Node?>(null)
    private set
  private val nodes = HashMap<Int, Node>()
  private val rows = HashMap<RowKey, List<BuiltRow>>()
  private val errors = mutableListOf<String>()
  private var shown: Inputs? = null
  private var closed = false

  /** How many views there are, for tests. */
  val size: Int get() = nodes.size

  fun node(id: Int): Node? = nodes[id]

  /** Renders if [inputs] differ from the last ones in a way that matters. */
  fun show(inputs: Inputs) = call {
    val last = shown
    shown = inputs
    val (arguments, data, media, version) = inputs
    var changed = false
    if (last != null && version != last.engineVersion) {
      native.reload(engine.native)
      changed = true
    }
    if (arguments != last?.arguments) {
      native.setArguments(arguments.toString())
      changed = true
    }
    if (data != last?.data) {
      native.setData(data.toString())
      changed = true
    }
    if (media != last?.media) {
      val (width, height, platform, reducedMotion) = media
      changed = native.setMedia(width.toDouble(), height.toDouble(), platform, reducedMotion) ||
        changed
    }
    if (changed) apply(native.render())
  }

  fun fire(handler: Int, arguments: JsonObject) = call {
    val reaction = parse(native.fire(handler.toUInt(), arguments.toString()))
    noteErrors(reaction)
    apply(reaction.getValue("patch").jsonObject)
    for (event in reaction.objects("events")) {
      val name = event["event"] ?: event.getValue("handler")
      val values = event["arguments"] as? JsonObject ?: JsonObject(emptyMap())
      onEvent(CraftEvent(name.jsonPrimitive.content, values, isHandler = "handler" in event))
    }
    reportErrors()
  }

  /** Shows [item] in [row], which holds on to its key until [release]. */
  fun build(row: BuiltRow, item: JsonElement) = call {
    val holders = rows[row.key].orEmpty()
    if (row !in holders) {
      // The engine doesn't repeat which view a key shows, so a second row has to be told.
      row.node = holders.firstOrNull()?.node
      rows[row.key] = holders + row
    }
    apply(native.build(row.key.builder.toUInt(), row.key.item.toString(), item.toString()))
  }

  /** Compose may make a key's new row before it drops the old one. Only the last one lets go. */
  fun release(row: BuiltRow) = call {
    val holders = rows[row.key].orEmpty() - row
    if (holders.isEmpty()) {
      rows -= row.key
      apply(native.release(row.key.builder.toUInt(), row.key.item.toString()))
    } else {
      rows[row.key] = holders
    }
  }

  /** Tells the app. Not done while composing, as the app may change its own state. */
  fun reportErrors() {
    val found = errors.toList()
    errors.clear()
    found.forEach(onError)
  }

  /** Calls the engine. It refuses input that is too large or not valid. */
  private inline fun call(action: () -> Unit) {
    if (closed) return
    try {
      action()
    } catch (e: CraftException.Failed) {
      errors += e.reason
    }
  }

  private fun apply(patch: String) = apply(parse(patch))

  private fun apply(patch: JsonObject) {
    for (change in patch.objects("changes")) {
      val id = change.int("id")
      when (val op = change.getValue("op").jsonPrimitive.content) {
        "create" -> nodes[id] =
          Node(change.getValue("type").jsonPrimitive.content, change.getValue("props").jsonObject)
        "update" -> {
          val node = nodes.getValue(id)
          val unset = change.getValue("unset").jsonArray.map { it.jsonPrimitive.content }
          node.props = JsonObject(node.props - unset.toSet() + change.getValue("set").jsonObject)
        }
        "root" -> root = nodes.getValue(id)
        "item" -> {
          val key = RowKey(change.int("builder"), change.getValue("key").jsonPrimitive)
          rows[key]?.forEach { it.node = nodes.getValue(id) }
        }
        else -> error("Unknown operation $op")
      }
    }
    for (id in patch.getValue("removed").jsonArray) nodes -= id.jsonPrimitive.int
    noteErrors(patch)
  }

  private fun noteErrors(from: JsonObject) {
    from.objects("errors").mapTo(errors) { it.getValue("message").jsonPrimitive.content }
  }

  override fun onRemembered() {}

  override fun onForgotten() {
    closed = true
    native.close()
  }

  override fun onAbandoned() = onForgotten()
}

internal data class RowKey(val builder: Int, val item: JsonPrimitive)

/** A row that a builder made. The composition that holds it releases it. */
internal class BuiltRow(private val surface: SurfaceState, val key: RowKey) : RememberObserver {
  var node by mutableStateOf<Node?>(null)
  private var item: JsonElement? = null

  fun show(item: JsonElement) {
    if (item == this.item) return
    this.item = item
    surface.build(this, item)
  }

  override fun onRemembered() {}

  override fun onForgotten() = surface.release(this)

  override fun onAbandoned() = surface.release(this)
}

private fun parse(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

private fun JsonObject.objects(name: String): List<JsonObject> =
  (this[name] as? JsonArray).orEmpty().map { it.jsonObject }

private fun JsonObject.int(name: String): Int = getValue(name).jsonPrimitive.int
