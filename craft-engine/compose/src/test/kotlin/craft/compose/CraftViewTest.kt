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

@file:OptIn(ExperimentalTestApi::class)

package craft.compose

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.v2.runComposeUiTest
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.height
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import uniffi.craft.CraftException

class CraftViewTest {
  private val composed = mutableListOf<String>()
  private val blocks = countingBlocks(composed)
  private val events = mutableListOf<CraftEvent>()
  private val errors = mutableListOf<String>()

  // Changing one of these recomposes the CraftView, as in an app.
  private var arguments by mutableStateOf(flight)
  private var data by mutableStateOf(JsonObject(emptyMap()))
  private var width by mutableStateOf(390.dp)
  private var visible by mutableStateOf(true)

  private fun ComposeUiTest.showFlight() {
    val engine = flightEngine()
    setContent {
      MaterialTheme {
        Box(Modifier.width(width)) {
          CraftView(
            engine, "travel", "FlightCard", arguments, blocks = blocks, onEvent = events::add,
          )
        }
      }
    }
  }

  private fun ComposeUiTest.showMain(source: String) {
    val engine = engineOf(source)
    setContent {
      MaterialTheme {
        if (visible) {
          Box(Modifier.width(width)) {
            CraftView(
              engine, "main", "root", arguments, data, blocks,
              onEvent = events::add,
              onError = errors::add,
              hostViews = mapOf("map" to { Text("A map") }),
            )
          }
        }
      }
    }
  }

  private fun ComposeUiTest.assertShown(text: String, times: Int = 1) {
    onAllNodesWithText(text, useUnmergedTree = true).assertCountEquals(times)
  }

  private fun ComposeUiTest.top(text: String): Dp =
    onNodeWithText(text, useUnmergedTree = true).getUnclippedBoundsInRoot().top

  @Test
  fun everyBuildingBlockHasAComposable() {
    assertEquals(json(blocksJson).keys.map { "core::$it" }.toSet(), materialBlocks.keys)
  }

  @Test
  fun theFlightCardShowsAndHidesItsDetails() = runComposeUiTest {
    showFlight()
    for (text in listOf("United", "UA 523", "Delayed", "SFO", "New York")) assertShown(text)
    assertShown("F12", times = 0)
    onNodeWithText("Show details").performClick()
    for (text in listOf("Gate", "F12", "43 min", "Hide details")) assertShown(text)
    onNodeWithText("Hide details").performClick()
    assertShown("F12", times = 0)
    assertShown("Show details")
    assertEquals(emptyList(), events)
  }

  @Test
  fun aHandlerOfTheAppsReachesTheApp() = runComposeUiTest {
    showFlight()
    onNodeWithText("Change flight").performClick()
    val none = JsonObject(emptyMap())
    assertEquals(listOf(CraftEvent("changeFlight", none, isHandler = true)), events)
  }

  @Test
  fun anEventOfTheTemplateCarriesItsArguments() = runComposeUiTest {
    arguments = json("""{"id": 7}""")
    showMain(
      """widget root = Button(child: Text(text: "Buy"), onPressed: event "buy" {id: args.id});""",
    )
    onNodeWithText("Buy").performClick()
    assertEquals(listOf(CraftEvent("buy", json("""{"id": 7}"""), isHandler = false)), events)
  }

  @Test
  fun aWiderCardPutsTheCitiesSideBySide() = runComposeUiTest {
    showFlight()
    assertTrue(top("SFO") < top("JFK"))
    composed.clear()
    width = 599.dp
    waitForIdle()
    assertEquals(emptyList(), composed, "a resize within a size class changes nothing")
    width = 600.dp
    waitForIdle()
    assertEquals(top("SFO"), top("JFK"))
    width = 390.dp
    waitForIdle()
    assertTrue(top("SFO") < top("JFK"))
  }

  @Test
  fun aNewStatusRecomposesOnlyTheBadge() = runComposeUiTest {
    showFlight()
    waitForIdle()
    composed.clear()
    arguments = flight("boarding")
    waitForIdle()
    assertShown("Boarding")
    assertEquals(listOf("core::Box", "core::Text Boarding"), composed)
  }

  @Test
  fun aTextInputKeepsItsTextAndFocus() = runComposeUiTest {
    data = json("""{"note": "note 1"}""")
    showMain(
      """
      widget root { name: "Ann", extra: false } = Column(children: [
        ...if state.extra: Text(text: "extra"),
        TextInput(label: "Name", value: state.name, onChanged: set state.name = event.value),
        Text(text: concat(a: "Hello ", b: state.name)),
        Text(text: data.note),
        Button(child: Text(text: "Clear"), onPressed: set state.name = ""),
        Button(child: Text(text: "Insert"), onPressed: set state.extra = true),
      ]);
      """,
    )
    val input = onNodeWithContentDescription("Name")
    input.performTextInput("a")
    input.performTextInput("bel")
    assertShown("Hello Annabel")
    // Neither other data nor a view inserted before the field disturbs it.
    data = json("""{"note": "note 2"}""")
    assertShown("note 2")
    input.assertIsFocused()
    onNodeWithText("Insert").performClick()
    assertShown("extra")
    input.assertField("Annabel")
    // A value that the template sets replaces the text.
    onNodeWithText("Clear").performClick()
    assertShown("Hello ")
    input.assertField("")
  }

  private fun SemanticsNodeInteraction.assertField(text: String) =
    assertTextEquals(text, includeEditableText = true)

  @Test
  fun aLazyListBuildsOnlyTheRowsInView() = runComposeUiTest {
    data = items(1000, "Row")
    showMain(
      """
      widget Item { on: false } = Box(height: 50, child: Button(
        child: Text(text: switch state.on { true: "On", default: args.label }),
        onPressed: set state.on = true,
      ));
      widget root = LazyList(
        height: 200, items: data.items, builder: (item) => Item(label: item.label),
      );
      """,
    )
    waitForIdle()
    val list = onNode(hasScrollToIndexAction())
    val built = composed.count { it == "core::Button" }
    assertTrue(built in 4..6, "$built rows were built")
    assertShown("Row 0")

    // A change of the items reaches the rows in view.
    data = items(1000, "New")
    assertShown("New 3")

    // Far away, the first rows are let go, except the one with the focus, which Compose keeps.
    onNodeWithText("New 0").performClick()
    onNodeWithText("New 1").performClick()
    assertShown("On", times = 2)
    list.performScrollToIndex(900)
    assertShown("New 900")
    assertShown("On", times = 1)
    // The engine holds the rows' state, so it is still there when a row is built again.
    composed.clear()
    list.performScrollToIndex(0)
    assertShown("On", times = 2)
    assertEquals(1, composed.count { it == "core::Text On" })
  }

  private fun items(count: Int, label: String) = json(
    (0 until count).joinToString(",", """{"items": [""", "]}") {
      """{"id": "i$it", "label": "$label $it"}"""
    },
  )

  @Test
  fun aButtonInARowRunsTheHandlerThatItsItemCarries() = runComposeUiTest {
    arguments = json("""{"remove": {"${'$'}onHost": "remove"}}""")
    showMain(
      """
      widget root { picked: "none" } = Column(children: [
        Text(text: concat(a: "Picked ", b: state.picked)),
        LazyList(
          height: 200,
          items: [
            {id: 1, label: "Pick", action: set state.picked = "one"},
            {id: 2, label: "Remove", action: args.remove},
          ],
          builder: (item) => Button(child: Text(text: item.label), onPressed: item.action),
        ),
      ]);
      """,
    )
    onNodeWithText("Pick").performClick()
    assertShown("Picked one")
    onNodeWithText("Remove").performClick()
    assertEquals(listOf("remove"), events.map { it.name })
  }

  @Test
  fun aTemplateThatIsRegisteredAgainReplacesTheOneOnScreen() = runComposeUiTest {
    val engine = engineOf("")
    fun label(prefix: String) = engine.addSource(
      "ui",
      """import core;
      export widget Label = Text(text: concat(a: "$prefix ", b: args.n));""",
    )
    label("Count")
    engine.addSource(
      "main",
      """import core;
      import ui;
      widget root { n: 0 } = Button(
        child: ui::Label(n: state.n), onPressed: set state.n = add(a: state.n, b: 1),
      );""",
    )
    setContent { CraftView(engine, "main", "root") }
    onNodeWithText("Count 0").performClick()
    assertShown("Count 1")
    // The state belongs to `main`, which is as it was, so it stays.
    label("Total")
    assertShown("Total 1")
    onNodeWithText("Total 1").performClick()
    assertShown("Total 2")
  }

  @Test
  fun aLazyListWithRepeatedIdsUsesIndexes() = runComposeUiTest {
    data = json("""{"items": [{"id": 1, "label": "a"}, {"id": 1, "label": "b"}]}""")
    showMain(
      "widget root = LazyList(items: data.items, builder: (item) => Text(text: item.label));",
    )
    assertShown("a")
    assertShown("b")
  }

  @Test
  fun aLazyListWorksInARowAndInSomethingThatScrolls() = runComposeUiTest {
    data = items(100, "Row")
    val engine = engineOf(
      """widget root = Row(crossAxisAlignment: "stretch", children: [
        LazyList(items: data.items, builder: (item) => Text(text: item.label)),
      ]);""",
    )
    setContent {
      Column(Modifier.verticalScroll(rememberScrollState())) {
        CraftView(engine, "main", "root", data = data)
      }
    }
    assertShown("Row 0")
    assertEquals(200.dp, onNode(hasScrollToIndexAction()).getUnclippedBoundsInRoot().height)
  }

  @Test
  fun aFailureShowsWhereItHappened() = runComposeUiTest {
    showMain("""widget root = Column(children: [Text(text: nope()), Text(text: "Fine")]);""")
    assertShown("Fine")
    onNodeWithText("nope is neither", substring = true).assertExists()
    assertEquals(1, errors.size, "$errors")
  }

  @Test
  fun aLibraryWithLimitsReadsOnlyItsOwnData() = runComposeUiTest {
    val engine = engineOf("import weather; widget root = weather::Card();").apply {
      addSource("weather", "import core; export widget Card = Text(text: data.account);")
      limitLibrary("weather", data = setOf("weather"), imports = setOf("core"))
    }
    setContent {
      CraftView(
        engine, "main", "root", data = json("""{"weather": "sunny", "account": "$ 90"}"""),
        onError = { errors += it },
      )
    }
    onAllNodesWithText("$ 90").assertCountEquals(0)
    assertTrue("weather may not read data.account" in errors.single())
  }

  @Test
  fun aHostFunctionComputesAValue() = runComposeUiTest {
    val engine = engineOf("")
    engine.setFunction("fmt", "price", """{"cents": "number"}""") { values ->
      val cents = values.getValue("cents").jsonPrimitive.int
      if (cents < 0) throw CraftException.Failed("a negative price")
      JsonPrimitive("$%d.%02d".format(cents / 100, cents % 100))
    }
    engine.addSource(
      "main",
      "import core;\nimport fmt;\nwidget root = Text(text: fmt::price(cents: args.cents));",
    )
    arguments = json("""{"cents": 1999}""")
    setContent { CraftView(engine, "main", "root", arguments, onError = errors::add) }
    assertShown("$19.99")
    arguments = json("""{"cents": -1}""")
    waitForIdle()
    assertTrue(errors.single().contains("a negative price"), "$errors")
  }

  @Test
  fun aViewOfTheAppsShowsInTheTemplate() = runComposeUiTest {
    arguments = json("""{"map": {"${'$'}hostWidget": "map"}}""")
    showMain("""widget root = Box(padding: 8, child: args.map);""")
    assertShown("A map")
  }

  @Test
  fun aButtonWithoutAHandlerIsDisabled() = runComposeUiTest {
    showMain(
      """widget root = Column(children: [
        Button(child: Text(text: "Off"), onPressed: args.nothing),
        Button(child: Text(text: "On"), onPressed: event "on" {}),
      ]);""",
    )
    onNodeWithText("Off").assertIsNotEnabled()
    onNodeWithText("On").assertIsEnabled()
  }

  @Test
  fun dataKeepsItsOwnDollarKeys() = runComposeUiTest {
    var border: Any? = null
    val spy: Block = { border = it["border"] }
    val engine = engineOf("widget root = Box(border: data.border);")
    val value = """{"${'$'}handler": 1, "${'$'}${'$'}x": [{"${'$'}node": 2}]}"""
    setContent {
      CraftView(
        engine, "main", "root", data = json("""{"border": $value}"""),
        blocks = mapOf("core::Box" to spy),
      )
    }
    waitForIdle()
    assertEquals(Json.parseToJsonElement(value), border)
  }

  @Test
  fun aViewCanLeaveAndComeBack() = runComposeUiTest {
    data = items(10, "Row")
    showMain(
      "widget root = LazyList(items: data.items, builder: (item) => Text(text: item.label));",
    )
    assertShown("Row 0")
    visible = false
    assertShown("Row 0", times = 0)
    visible = true
    assertShown("Row 0")
    assertEquals(emptyList(), errors)
  }
}
