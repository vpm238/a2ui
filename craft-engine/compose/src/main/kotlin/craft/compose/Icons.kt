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

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/** A few of the Material icons, to save the large library that has them all. */
internal val icons: Map<String, ImageVector> = mapOf(
  "send" to icon("M2.01 21L23 12 2.01 3 2 10l15 2-15 2z", mirrored = true),
  "arrowForward" to
    icon("M12 4l-1.41 1.41L16.17 11H4v2h12.17l-5.58 5.59L12 20l8-8z", mirrored = true),
  "error" to icon("$CIRCLE m1 15h-2v-2h2v2z m0-4h-2V7h2v6z"),
  "info" to icon("$CIRCLE m1 15h-2v-6h2v6z m0-8h-2V7h2v2z"),
  "check" to icon("M9 16.17L4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41z"),
)

private const val CIRCLE = "M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2z"

/** [mirrored] is for an icon with a direction, which flips where people read right to left. */
private fun icon(path: String, mirrored: Boolean = false): ImageVector =
  ImageVector.Builder(
    defaultWidth = 24.dp,
    defaultHeight = 24.dp,
    viewportWidth = 24f,
    viewportHeight = 24f,
    autoMirror = mirrored,
  ).addPath(addPathNodes(path), fill = SolidColor(Color.Black)).build()
