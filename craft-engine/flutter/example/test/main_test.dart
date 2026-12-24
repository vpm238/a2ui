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

import 'dart:io';

import 'package:craft_flutter_example/main.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('the example runs', (tester) async {
    tester.view.physicalSize = const Size(3000, 3000);
    addTearDown(tester.view.reset);
    final app = await tester.runAsync(
      () => loadApp(
        libraryPath:
            Platform.environment['CRAFT_LIBRARY'] ??
            '../../target/release/libcraft.so',
      ),
    );
    await tester.pumpWidget(app!);
    await tester.tap(find.text('Next status'));
    await tester.pump();
    expect(find.text('Boarding'), findsOneWidget);
    await tester.tap(find.text('Change flight'));
    await tester.pump();
    expect(find.text('changeFlight'), findsOneWidget);
  });
}
