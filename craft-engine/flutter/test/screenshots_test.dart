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

// Draws the flight card, to look at. The README says how to run this.

@Tags(['screenshot'])
library;

import 'dart:io';
import 'dart:ui' as ui;

import 'package:craft_flutter/craft_flutter.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'support.dart';

final String _folder =
    Platform.environment['CRAFT_SHOTS'] ?? 'build/screenshots';

void main() {
  setUpAll(loadFonts);

  for (final (name, width, height) in [
    ('phone', 390.0, 480.0),
    ('wide', 700.0, 360.0),
  ]) {
    testWidgets(name, (tester) async {
      setWindow(tester, width, height);
      final picture = GlobalKey();
      await tester.pumpWidget(
        RepaintBoundary(
          key: picture,
          child: app(
            CraftView(
              engine: flightEngine(),
              library: 'travel',
              widget: 'FlightCard',
              blocks: coreBlocks,
              arguments: flight(),
            ),
          ),
        ),
      );
      await tester.tap(find.text('Show details'));
      await tester.pumpAndSettle();
      final boundary =
          picture.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 2);
        final png = await image.toByteData(format: ui.ImageByteFormat.png);
        image.dispose();
        File('$_folder/flutter-$name.png')
          ..createSync(recursive: true)
          ..writeAsBytesSync(png!.buffer.asUint8List());
      });
    });
  }
}
