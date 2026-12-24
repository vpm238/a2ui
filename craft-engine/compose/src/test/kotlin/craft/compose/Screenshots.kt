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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.use
import java.io.File
import kotlin.test.Test
import org.jetbrains.skia.EncodedImageFormat

private const val DENSITY = 2

class Screenshots {
  private val directory = File(System.getProperty("shots")).apply { mkdirs() }

  /** Draws [content], taps at [tap] (in dp) if given, and writes compose-[name].png. */
  private fun shoot(
    name: String,
    width: Int,
    height: Int,
    dark: Boolean = false,
    tap: Offset? = null,
    content: @Composable () -> Unit,
  ) = ImageComposeScene(width * DENSITY, height * DENSITY, Density(DENSITY.toFloat())) {
    MaterialTheme(if (dark) darkColorScheme() else lightColorScheme()) {
      Surface(Modifier.fillMaxSize()) { Box(Modifier.padding(PADDING.dp)) { content() } }
    }
  }.use { scene ->
    var time = 0L
    fun settle() = repeat(60) { scene.render(time).also { time += 16_000_000 } }
    settle()
    if (tap != null) {
      scene.sendPointerEvent(PointerEventType.Press, tap * DENSITY.toFloat())
      scene.sendPointerEvent(PointerEventType.Release, tap * DENSITY.toFloat())
      settle()
    }
    val image = scene.render(time)
    val png = checkNotNull(image.encodeToData(EncodedImageFormat.PNG))
    File(directory, "compose-$name.png").writeBytes(png.bytes)
  }

  @Composable
  private fun Card() = CraftView(flightEngine, "travel", "FlightCard", flight)

  private val flightEngine = flightEngine()

  // The card itself is 390 or 700 dp wide, with a margin around it.
  @Test
  fun narrow() = shoot("390", 390 + 2 * PADDING, 340) { Card() }

  @Test
  fun narrowOpen() =
    shoot("390-open", 390 + 2 * PADDING, 440, tap = Offset(190f, 262f)) { Card() }

  @Test
  fun wide() = shoot("700", 700 + 2 * PADDING, 240) { Card() }

  @Test
  fun wideDark() = shoot("700-dark", 700 + 2 * PADDING, 240, dark = true) { Card() }

  @Test
  fun blocks() = shoot("blocks", 390, 760) {
    CraftView(engineOf(BLOCKS), "main", "root")
  }
}

private const val PADDING = 16

private const val BLOCKS = """
widget Sample = Button(
  variant: args.variant, child: Text(text: args.variant), onPressed: args.action,
);

widget root { name: "" } = Column(gap: 12, children: [
  Row(gap: 8, children: [
    Sample(variant: "filled", action: event "x" {}),
    Sample(variant: "tonal", action: event "x" {}),
    Sample(variant: "outlined", action: event "x" {}),
    Sample(variant: "text", action: event "x" {}),
  ]),
  Row(gap: 8, children: [
    Sample(variant: "filled"), Sample(variant: "tonal"), Sample(variant: "outlined"),
    Sample(variant: "text"),
  ]),
  TextInput(label: "Name", placeholder: "Your name", onChanged: set state.name = event.value),
  TextInput(value: "Disabled"),
  Row(gap: 8, crossAxisAlignment: "center", children: [
    Icon(name: "send"), Icon(name: "arrowForward"), Icon(name: "error", color: "#FFD93025"),
    Icon(name: "check", size: 32), Icon(name: "info", size: 16), Divider(axis: "horizontal"),
    Text(text: "Label", variant: "label"),
  ]),
  Box(width: "fill", border: 1, child: Column(crossAxisAlignment: "stretch", children: [
    Row(mainAxisAlignment: "spaceBetween", children: [
      Text(text: "one"), Text(text: "two"), Text(text: 3.0),
    ]),
  ])),
  Row(gap: 8, crossAxisAlignment: "stretch", children: [
    Box(width: 60, color: "#FFE8F0FE", child: Text(text: "short")),
    Divider(axis: "vertical"),
    Box(flex: 1, color: "#FFE6F4EA", padding: [4, 16], child: Text(
      text: "A box with flex 1 and a text that wraps",
    )),
    Box(flex: 2, color: "#FFFCE8E6", cornerRadius: 12, padding: 8, child: Text(text: "flex 2")),
  ]),
  Column(gap: 4, crossAxisAlignment: "stretch", children: [
    Box(color: "#FFE8F0FE", child: Text(text: "stretched")),
    Box(width: 80, color: "#FFE6F4EA", child: Text(text: "80 wide")),
  ]),
  LazyList(
    height: 90, gap: 4, items: [{n: 1}, {n: 2}, {n: 3}, {n: 4}, {n: 5}],
    builder: (item) => Text(text: concat(a: "Row ", b: item.n)),
  ),
  Text(text: nope()),
]);
"""
