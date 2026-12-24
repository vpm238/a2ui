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

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.int

/** Draws one type of view, such as `core::Text`, with native widgets. */
typealias Block = @Composable (BlockArgs) -> Unit

/**
 * Something for the app to act on: an `event` of the template's or, if [isHandler], a handler that
 * the app passed in with `{"$onHost": name}`.
 */
data class CraftEvent(val name: String, val arguments: JsonObject, val isHandler: Boolean)

/**
 * Shows the template [widget] of [library].
 *
 * Recomposing with other [arguments] or [data], at another size, or after a change of [engine]
 * updates only the views that change. [hostViews] are the app's own views, which an argument
 * `{"$hostWidget": name}` puts into the template. [onError] gets what failed in the templates; the
 * rest of them still shows.
 */
@Composable
fun CraftView(
  engine: CraftEngine,
  library: String,
  widget: String,
  arguments: JsonObject = JsonObject(emptyMap()),
  data: JsonElement = JsonObject(emptyMap()),
  blocks: Map<String, Block> = materialBlocks,
  onEvent: (CraftEvent) -> Unit = {},
  modifier: Modifier = Modifier,
  hostViews: Map<String, @Composable () -> Unit> = emptyMap(),
  onError: (String) -> Unit = {},
  platform: String = "android",
  reducedMotion: Boolean = false,
) {
  BoxWithConstraints(modifier, propagateMinConstraints = true) {
    // Something that scrolls sets no limit. The window's size stands in for it.
    val window = LocalWindowInfo.current.containerSize
    val media = with(LocalDensity.current) {
      Media(
        if (constraints.hasBoundedWidth) maxWidth.value else window.width.toDp().value,
        if (constraints.hasBoundedHeight) maxHeight.value else window.height.toDp().value,
        platform,
        reducedMotion,
      )
    }
    val inputs = Inputs(arguments, data, media, engine.version)
    val surface = remember(engine, library, widget) {
      // Renders right here, so that the first frame already has the views.
      SurfaceState(engine, library, widget, blocks, hostViews).also { it.show(inputs) }
    }
    SideEffect {
      surface.blocks = blocks
      surface.hostViews = hostViews
      surface.onEvent = onEvent
      surface.onError = onError
      surface.show(inputs)
      surface.reportErrors()
    }
    surface.root?.let { NodeView(surface, it) }
  }
}

/** A share of the space left in a Row or Column. Elsewhere it does nothing. */
internal typealias Grow = (Float) -> Modifier

private val noGrow: Grow = { Modifier }

/** Reads the props of [node] and nothing else, so only a change of them recomposes it. */
@Composable
private fun NodeView(
  surface: SurfaceState,
  node: Node,
  modifier: Modifier = Modifier,
  grow: Grow = noGrow,
) {
  val args = BlockArgs(surface, node.props, modifier, grow)
  when (node.type) {
    "craft::Error" -> ErrorText(args.string("message") ?: "Error", modifier)
    "craft::Host" -> Box(modifier) { surface.hostViews[args.string("id")]?.invoke() }
    else -> {
      val block = surface.blocks[node.type]
      if (block != null) block(args) else ErrorText("No block for ${node.type}", modifier)
    }
  }
}

/** One row of a builder: built when it enters the composition, and released when it leaves. */
@Composable
private fun RowView(surface: SurfaceState, key: RowKey, item: JsonElement) {
  val row = remember(surface, key) { BuiltRow(surface, key).also { it.show(item) } }
  SideEffect {
    row.show(item)
    surface.reportErrors()
  }
  row.node?.let { NodeView(surface, it) }
}

/** What a block gets: its props, and what its parent asks of it. */
class BlockArgs internal constructor(
  private val surface: SurfaceState,
  private val props: JsonObject,
  /** What the parent asks of this block's size, such as to fill the width. Apply it first. */
  val modifier: Modifier,
  private val grow: Grow,
) {
  /** A prop that is plain data. */
  operator fun get(name: String): JsonElement? = props[name]?.let(::unescape)

  fun string(name: String): String? = (props[name] as? JsonPrimitive)?.contentOrNull

  fun number(name: String): Double? =
    (props[name] as? JsonPrimitive)?.takeUnless { it.isString }?.doubleOrNull

  /** Null if there is nothing to call, so that a control can show itself disabled. */
  fun handler(name: String): ((JsonObject) -> Unit)? {
    val id = reference(props[name], "\$handler") ?: return null
    return { arguments -> surface.fire(id, arguments) }
  }

  /** A list for a builder. The items are as they came, which is how the engine wants them back. */
  fun items(name: String): List<JsonElement> = props[name] as? JsonArray ?: emptyList()

  /** Makes the view of one of the [items]. It stays the same view while its key is the same. */
  fun builder(name: String): (@Composable (key: JsonPrimitive, item: JsonElement) -> Unit)? {
    val id = reference(props[name], "\$builder") ?: return null
    return { key, item -> RowView(surface, RowKey(id, key), item) }
  }

  /** [modifier], or the share of the space left that `flex` asks for. */
  fun modifier(flex: Double?): Modifier = if (flex == null) modifier else grow(flex.toFloat())

  /** Shows the view, or the list of views, in the prop [name]. */
  @Composable
  fun Children(name: String, modifier: Modifier = Modifier, grow: (Float) -> Modifier = noGrow) {
    val value = props[name]
    for (child in value as? JsonArray ?: listOfNotNull(value)) {
      val node = reference(child, "\$node")?.let(surface::node) ?: continue
      // The key keeps a view's state when another is inserted before it.
      key(node) { NodeView(surface, node, modifier, grow) }
    }
  }
}

/** The number in a value such as `{"$node": 2}`. */
private fun reference(value: JsonElement?, kind: String): Int? =
  ((value as? JsonObject)?.get(kind) as? JsonPrimitive)?.int

/** Takes off the `$` that the engine puts before a key of the data's own that starts with one. */
private fun unescape(value: JsonElement): JsonElement = when (value) {
  is JsonObject -> JsonObject(
    value.entries.associate { (key, inner) ->
      (if (key.startsWith("$$")) key.drop(1) else key) to unescape(inner)
    }
  )
  is JsonArray -> JsonArray(value.map(::unescape))
  else -> value
}
