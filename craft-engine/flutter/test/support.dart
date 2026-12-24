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

// What the tests share: the real library, the flight card and real fonts.

import 'dart:convert';
import 'dart:io';

import 'package:craft_flutter/craft_flutter.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

final String craftLibrary =
    Platform.environment['CRAFT_LIBRARY'] ?? '../target/release/libcraft.so';

String example(String file) =>
    File('../examples/flight_card/$file').readAsStringSync();

Map<String, Object?> exampleJson(String file) =>
    jsonDecode(example(file)) as Map<String, Object?>;

/// An engine with the building blocks, which the test disposes at its end.
CraftEngine newEngine() {
  final engine = CraftEngine(libraryPath: craftLibrary)
    ..setBuildingBlocks('core', exampleJson('blocks.json'));
  ['ui', 'travel', 'main', 'parts'].forEach(engine.trustLibrary);
  addTearDown(engine.dispose);
  return engine;
}

CraftEngine flightEngine() => newEngine()
  ..addSource('ui', example('ui.craft'))
  ..addSource('travel', example('travel.craft'));

/// The flight card's arguments, with [changes].
Map<String, Object?> flight([Map<String, Object?> changes = const {}]) => {
  ...exampleJson('arguments.json'),
  ...changes,
};

/// Counts the builds of each type of building block.
class BuildCounter {
  final counts = <String, int>{};

  late final Map<String, CraftBlock> blocks = {
    for (final MapEntry(key: type, value: build) in coreBlocks.entries)
      type: (context, props) {
        counts[type] = (counts[type] ?? 0) + 1;
        return build(context, props);
      },
  };
}

/// [child] as an app would show it.
Widget app(Widget child) => MaterialApp(
  debugShowCheckedModeBanner: false,
  theme: ThemeData(colorSchemeSeed: const Color(0xFF1A73E8)),
  home: Scaffold(
    body: SingleChildScrollView(
      padding: const EdgeInsets.all(16),
      child: child,
    ),
  ),
);

/// Sets the window's size in logical pixels until the end of the test.
void setWindow(WidgetTester tester, double width, double height) {
  tester.view
    ..devicePixelRatio = 2
    ..physicalSize = Size(width, height) * 2;
  addTearDown(tester.view.reset);
}

/// Loads the fonts of an app. The default one of tests draws every letter as a
/// wide box, so nothing would fit.
Future<void> loadFonts() async {
  final flutter = Platform.environment['FLUTTER_ROOT'];
  final fonts = '$flutter/bin/cache/artifacts/material_fonts';
  Future<ByteData> font(String file) async =>
      ByteData.sublistView(await File('$fonts/$file').readAsBytes());
  final roboto = FontLoader('Roboto');
  for (final weight in ['Regular', 'Medium', 'Bold']) {
    roboto.addFont(font('Roboto-$weight.ttf'));
  }
  await roboto.load();
  final icons = FontLoader('MaterialIcons')
    ..addFont(font('MaterialIcons-Regular.otf'));
  await icons.load();
}
