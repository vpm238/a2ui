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

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/** What can't be seen on screen: which rows are held, and what is left after closing. */
class SurfaceStateTest {
  private val none = JsonObject(emptyMap())
  private val engine =
    engineOf("widget root = LazyList(items: [], builder: (item) => Text(text: item.label));")
  private val surface = SurfaceState(engine, "main", "root", emptyMap(), emptyMap())
  private val builder: Int

  init {
    surface.show(inputs(width = 390f))
    val reference = assertNotNull(surface.root).props.getValue("builder").jsonObject
    builder = reference.getValue("\$builder").jsonPrimitive.int
  }

  private fun inputs(width: Float) = Inputs(none, none, Media(width, 800f, "android", false), 0)

  private fun row() = BuiltRow(surface, RowKey(builder, JsonPrimitive("a"))).apply {
    show(json("""{"label": "A"}"""))
  }

  @Test
  fun aReleasedRowLeavesNothingBehind() {
    val before = surface.size
    val row = row()
    assertEquals(before + 1, surface.size)
    row.onForgotten()
    assertEquals(before, surface.size)
  }

  @Test
  fun aKeyIsReleasedWithTheLastRowThatShowsIt() {
    for (newestFirst in listOf(false, true)) {
      val rows = listOf(row(), row())
      val (first, last) = if (newestFirst) rows.reversed() else rows
      first.onForgotten()
      assertEquals(2, surface.size)
      assertNotNull(last.node)
      last.onForgotten()
      assertEquals(1, surface.size)
    }
  }

  @Test
  fun aClosedSurfaceIgnoresCalls() {
    val row = row()
    surface.onForgotten()
    row.onForgotten()
    surface.fire(1, none)
    surface.show(inputs(width = 700f))
    surface.reportErrors()
  }
}
