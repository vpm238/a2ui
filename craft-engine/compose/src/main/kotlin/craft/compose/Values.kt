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

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.LayoutModifier
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.doubleOrNull

// What the values in the blocks' props mean. A value that makes no sense counts as absent.

/** A length in dp. */
internal fun length(value: JsonElement?): Dp? {
  val number = (value as? JsonPrimitive)?.takeUnless { it.isString }?.doubleOrNull
  return number?.takeIf { it.isFinite() && it >= 0 }?.dp
}

private val hexColor = Regex("#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})")

/** `#RRGGBB` or `#AARRGGBB`. */
internal fun color(value: JsonElement?): Color? {
  val text = (value as? JsonPrimitive)?.content ?: return null
  if (!hexColor.matches(text)) return null
  return Color(text.drop(1).padStart(8, 'F').toLong(16))
}

/** One length for all sides, `[vertical, horizontal]` or `[top, end, bottom, start]`. */
internal fun insets(value: JsonElement?): PaddingValues? {
  length(value)?.let { return PaddingValues(it) }
  val sides = (value as? JsonArray)?.map { length(it) ?: return null }
  return when (sides?.size) {
    2 -> PaddingValues(horizontal = sides[1], vertical = sides[0])
    4 -> PaddingValues(top = sides[0], end = sides[1], bottom = sides[2], start = sides[3])
    else -> null
  }
}

/**
 * The size of a Box. Each of [width] and [height] is a length, `"fill"`, or the content's size. A
 * Box that [grows] in a Row or Column has its size from there already.
 */
internal fun Modifier.extent(width: JsonElement?, height: JsonElement?, grows: Boolean): Modifier {
  val fill = JsonPrimitive("fill")
  val (w, h) = length(width) to length(height)
  var result = if (grows || (w == null && h == null)) this else fixed(w != null, h != null)
  if (w != null) result = result.width(w)
  if (h != null) result = result.height(h)
  if (width == fill) result = result.fillMaxWidth()
  if (height == fill) result = result.fillMaxHeight()
  return result
}

/** Keeps a parent that stretches its children from stretching this one. */
internal fun Modifier.fixed(width: Boolean = true, height: Boolean = true): Modifier = when {
  width && height -> wrapContentSize(Alignment.TopStart)
  width -> wrapContentWidth(Alignment.Start)
  else -> wrapContentHeight(Alignment.Top)
}

/** The arrangements that spread children out, with at least [gap] between them. */
internal fun spread(name: String?, gap: Dp): Arrangement.HorizontalOrVertical? = when (name) {
  "spaceBetween" -> Spread(Arrangement.SpaceBetween, gap)
  "spaceAround" -> Spread(Arrangement.SpaceAround, gap)
  "spaceEvenly" -> Spread(Arrangement.SpaceEvenly, gap)
  else -> null
}

private class Spread(base: Arrangement.HorizontalOrVertical, override val spacing: Dp) :
  Arrangement.HorizontalOrVertical by base

/**
 * Fills the given directions. Where the parent sets no limit, as in something that scrolls, or asks
 * for the content's own size, which a lazy list doesn't know, it takes these sizes.
 */
internal fun Modifier.fillOr(width: Dp? = null, height: Dp? = null): Modifier =
  then(FillOr(width, height))

private data class FillOr(val width: Dp?, val height: Dp?) : LayoutModifier {
  override fun MeasureScope.measure(
    measurable: Measurable,
    constraints: Constraints,
  ): MeasureResult {
    var c = constraints
    if (width != null) {
      val size = if (c.hasBoundedWidth) c.maxWidth else maxOf(c.minWidth, width.roundToPx())
      c = c.copy(minWidth = size, maxWidth = size)
    }
    if (height != null) {
      val size = if (c.hasBoundedHeight) c.maxHeight else maxOf(c.minHeight, height.roundToPx())
      c = c.copy(minHeight = size, maxHeight = size)
    }
    val placeable = measurable.measure(c)
    return layout(placeable.width, placeable.height) { placeable.place(0, 0) }
  }

  override fun IntrinsicMeasureScope.minIntrinsicWidth(
    measurable: IntrinsicMeasurable,
    height: Int,
  ) = width?.roundToPx() ?: measurable.minIntrinsicWidth(height)

  override fun IntrinsicMeasureScope.maxIntrinsicWidth(
    measurable: IntrinsicMeasurable,
    height: Int,
  ) = width?.roundToPx() ?: measurable.maxIntrinsicWidth(height)

  override fun IntrinsicMeasureScope.minIntrinsicHeight(
    measurable: IntrinsicMeasurable,
    width: Int,
  ) = height?.roundToPx() ?: measurable.minIntrinsicHeight(width)

  override fun IntrinsicMeasureScope.maxIntrinsicHeight(
    measurable: IntrinsicMeasurable,
    width: Int,
  ) = height?.roundToPx() ?: measurable.maxIntrinsicHeight(width)
}
