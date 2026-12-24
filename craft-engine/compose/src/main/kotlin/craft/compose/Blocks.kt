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

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull

/** The building blocks of examples/flight_card/blocks.json, as Material 3 composables. */
val materialBlocks: Map<String, Block> = mapOf(
  "core::Row" to { RowBlock(it) },
  "core::Column" to { ColumnBlock(it) },
  "core::Box" to { BoxBlock(it) },
  "core::Text" to { TextBlock(it) },
  "core::Icon" to { IconBlock(it) },
  "core::Divider" to { DividerBlock(it) },
  "core::Button" to { ButtonBlock(it) },
  "core::TextInput" to { TextInputBlock(it) },
  "core::LazyList" to { LazyListBlock(it) },
)

@Composable
private fun RowBlock(args: BlockArgs) {
  val gap = length(args["gap"]) ?: 0.dp
  val main = args.string("mainAxisAlignment")
  val stretch = args.string("crossAxisAlignment") == "stretch"
  val fill = if (stretch) Modifier.fillMaxHeight() else Modifier
  Row(
    // Stretched children are as tall as the tallest, not as tall as the screen.
    if (stretch) args.modifier.height(IntrinsicSize.Max) else args.modifier,
    horizontalArrangement = spread(main, gap) ?: Arrangement.spacedBy(
      gap,
      when (main) {
        "center" -> Alignment.CenterHorizontally
        "end" -> Alignment.End
        else -> Alignment.Start
      },
    ),
    verticalAlignment = when (args.string("crossAxisAlignment")) {
      "center" -> Alignment.CenterVertically
      "end" -> Alignment.Bottom
      else -> Alignment.Top
    },
  ) {
    // In a Row, even a view that fills the width is only as wide as its content needs.
    args.Children("children", Modifier.width(IntrinsicSize.Max).then(fill)) {
      Modifier.weight(it).then(fill)
    }
  }
}

@Composable
private fun ColumnBlock(args: BlockArgs) {
  val gap = length(args["gap"]) ?: 0.dp
  val main = args.string("mainAxisAlignment")
  val cross = args.string("crossAxisAlignment")
  val fill = if (cross == "stretch") Modifier.fillMaxWidth() else Modifier
  Column(
    args.modifier.fillMaxWidth(),
    verticalArrangement = spread(main, gap) ?: Arrangement.spacedBy(
      gap,
      when (main) {
        "center" -> Alignment.CenterVertically
        "end" -> Alignment.Bottom
        else -> Alignment.Top
      },
    ),
    horizontalAlignment = when (cross) {
      "center" -> Alignment.CenterHorizontally
      "end" -> Alignment.End
      else -> Alignment.Start
    },
  ) {
    args.Children("children", fill) { Modifier.weight(it).then(fill) }
  }
}

@Composable
private fun BoxBlock(args: BlockArgs) {
  val shape = RoundedCornerShape(length(args["cornerRadius"]) ?: 0.dp)
  val flex = args.number("flex")?.takeIf { it >= 1 }
  var modifier = args.modifier(flex).extent(args["width"], args["height"], grows = flex != null)
  color(args["color"])?.let { modifier = modifier.background(it, shape) }
  // A border is a width, or an object of a width and a color.
  val border = args["border"]
  val borderWidth = length((border as? JsonObject)?.get("width") ?: border) ?: 0.dp
  if (borderWidth > 0.dp) {
    val borderColor = color((border as? JsonObject)?.get("color"))
    modifier = modifier
      .border(borderWidth, borderColor ?: MaterialTheme.colorScheme.outlineVariant, shape)
      .padding(borderWidth)
  }
  insets(args["padding"])?.let { modifier = modifier.padding(it) }
  Box(modifier) { args.Children("child") }
}

@Composable
private fun TextBlock(args: BlockArgs) {
  val level = args.number("level")
  // The engine writes the double 3.0 with its fraction. People read it as 3.
  val fraction = if (args.number("text") != null) ".0" else ""
  Text(
    args.string("text").orEmpty().removeSuffix(fraction),
    if (level != null) args.modifier.semantics { heading() } else args.modifier,
    color = color(args["color"]) ?: LocalContentColor.current,
    style = textStyle(args.string("variant")),
  )
}

private fun textStyle(variant: String?): TextStyle = when (variant) {
  "display" -> textStyle(36, 44, FontWeight.W400)
  "title" -> textStyle(20, 28, FontWeight.W600)
  "label" -> textStyle(14, 20, FontWeight.W500)
  "caption" -> textStyle(12, 16, FontWeight.W400)
  else -> textStyle(16, 24, FontWeight.W400)
}

private fun textStyle(size: Int, lineHeight: Int, weight: FontWeight) =
  TextStyle(
    fontSize = size.sp,
    lineHeight = lineHeight.sp,
    fontWeight = weight,
    letterSpacing = 0.sp,
    // Every line is as tall as it says. Compose would trim the first and the last one.
    lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
  )

@Composable
internal fun ErrorText(message: String, modifier: Modifier) {
  Text(message, modifier, MaterialTheme.colorScheme.error, style = textStyle("caption"))
}

@Composable
private fun IconBlock(args: BlockArgs) {
  val size = length(args["size"]) ?: 24.dp
  val modifier = args.modifier.fixed().size(size)
  val vector = icons[args.string("name")]
  if (vector == null) return Spacer(modifier)
  Icon(vector, args.string("label"), modifier, color(args["color"]) ?: LocalContentColor.current)
}

@Composable
private fun DividerBlock(args: BlockArgs) {
  val thickness = length(args["thickness"]) ?: 1.dp
  val size = if (args.string("axis") == "vertical") {
    args.modifier.fixed().width(thickness).fillMaxHeight()
  } else {
    args.modifier.fillMaxWidth().height(thickness)
  }
  Spacer(size.background(color(args["color"]) ?: MaterialTheme.colorScheme.outlineVariant))
}

@Composable
private fun ButtonBlock(args: BlockArgs) {
  val onPressed = args.handler("onPressed")
  val onClick = { onPressed?.invoke(JsonObject(emptyMap())) ?: Unit }
  val enabled = onPressed != null
  val modifier = args.modifier.defaultMinSize(40.dp, 40.dp)
  val padding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)
  val content: @Composable () -> Unit = {
    val label = args.string("label")
    val semantics =
      if (label == null) Modifier
      else Modifier.clearAndSetSemantics { contentDescription = label }
    Box(semantics) { args.Children("child") }
  }
  // Without this, a button takes 48 dp in a layout. It can still be touched in that area.
  CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified) {
    when (args.string("variant")) {
      "tonal" ->
        FilledTonalButton(onClick, modifier, enabled, contentPadding = padding) { content() }
      "outlined" ->
        OutlinedButton(onClick, modifier, enabled, contentPadding = padding) { content() }
      "text" -> TextButton(onClick, modifier, enabled, contentPadding = padding) { content() }
      else -> Button(onClick, modifier, enabled, contentPadding = padding) { content() }
    }
  }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TextInputBlock(args: BlockArgs) {
  val value = args.string("value").orEmpty()
  val label = args.string("label")
  val placeholder = args.string("placeholder")
  val handler = args.handler("onChanged")
  val onChanged by rememberUpdatedState(handler)
  val enabled = handler != null

  // The field owns its text and caret. An edit goes to the template, and only a value that isn't
  // the echo of an edit comes back, or it would undo what was typed in the meantime.
  val field = rememberTextFieldState(value)
  var known by remember { mutableStateOf(value) }
  LaunchedEffect(field) {
    snapshotFlow { field.text.toString() }.collect { text ->
      if (text != known) {
        known = text
        onChanged?.invoke(JsonObject(mapOf("value" to JsonPrimitive(text))))
      }
    }
  }
  LaunchedEffect(value) {
    if (value != known) {
      known = value
      field.setTextAndPlaceCursorAtEnd(value)
    }
  }

  val color = LocalContentColor.current.copy(alpha = if (enabled) 1f else 0.38f)
  val interactions = remember { MutableInteractionSource() }
  Column(args.modifier.fillOr(width = 200.dp), Arrangement.spacedBy(4.dp)) {
    if (label != null) {
      // The field itself is announced with the label.
      Text(label, Modifier.clearAndSetSemantics {}, color, style = textStyle("label"))
    }
    BasicTextField(
      field,
      Modifier.fillMaxWidth().heightIn(min = 40.dp).semantics {
        if (label != null) contentDescription = label
      },
      enabled = enabled,
      textStyle = textStyle("body").copy(color = color),
      lineLimits = TextFieldLineLimits.SingleLine,
      interactionSource = interactions,
      cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
      decorator = OutlinedTextFieldDefaults.decorator(
        field,
        enabled,
        TextFieldLineLimits.SingleLine,
        outputTransformation = null,
        interactions,
        placeholder = placeholder?.let { { Text(it, style = textStyle("body")) } },
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
      ),
    )
  }
}

@Composable
private fun LazyListBlock(args: BlockArgs) {
  val items = args.items("items")
  val keys = itemKeys(items)
  val height = length(args["height"])
  val size = if (height == null) Modifier else Modifier.height(height)
  val builder = args.builder("builder") ?: return
  LazyColumn(
    args.modifier.then(size).fillOr(width = 200.dp, height = 200.dp),
    verticalArrangement = Arrangement.spacedBy(length(args["gap"]) ?: 0.dp),
  ) {
    items(items.size, key = { keys[it].toString() }) {
      // Rows without any height would all be in view at once.
      Box(Modifier.heightIn(min = 1.dp)) { builder(keys[it], items[it]) }
    }
  }
}

/** The items' ids, if each has its own string or integer. Otherwise their indexes. */
private fun itemKeys(items: List<JsonElement>): List<JsonPrimitive> {
  val ids = items.mapNotNull { item ->
    ((item as? JsonObject)?.get("id") as? JsonPrimitive)
      ?.takeIf { it.isString || it.longOrNull != null }
  }
  return if (ids.distinct().size == items.size) ids else items.indices.map { JsonPrimitive(it) }
}
