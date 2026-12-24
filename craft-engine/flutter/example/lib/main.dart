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

// The flight card in an app. Tap the button at the bottom to change the
// flight's status; only the badge rebuilds.

import 'dart:convert';

import 'package:craft_flutter/craft_flutter.dart';
import 'package:flutter/services.dart' show rootBundle;
import 'package:material_ui/material_ui.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(await loadApp());
}

/// Loads the templates into an engine, which lives as long as the app.
Future<Widget> loadApp({String? libraryPath}) async {
  Future<String> load(String file) =>
      rootBundle.loadString('assets/flight_card/$file');
  Future<Map<String, Object?>> loadJson(String file) async =>
      jsonDecode(await load(file)) as Map<String, Object?>;

  final engine = CraftEngine(libraryPath: libraryPath)
    ..setBuildingBlocks('core', await loadJson('blocks.json'))
    ..trustLibrary('ui')
    ..trustLibrary('travel')
    ..addSource('ui', await load('ui.craft'))
    ..addSource('travel', await load('travel.craft'));
  return ExampleApp(engine, await loadJson('arguments.json'));
}

class ExampleApp extends StatefulWidget {
  const ExampleApp(this.engine, this.flight, {super.key});

  final CraftEngine engine;
  final Map<String, Object?> flight;

  @override
  State<ExampleApp> createState() => _ExampleAppState();
}

class _ExampleAppState extends State<ExampleApp> {
  static const _statuses = ['delayed', 'boarding', 'onTime', 'cancelled'];
  int _status = 0;
  String _event = 'No event yet';

  @override
  Widget build(BuildContext context) => MaterialApp(
    home: Scaffold(
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            CraftView(
              engine: widget.engine,
              library: 'travel',
              widget: 'FlightCard',
              blocks: coreBlocks,
              arguments: {...widget.flight, 'status': _statuses[_status]},
              onEvent: (event) => setState(() => _event = event.name),
            ),
            const SizedBox(height: 16),
            Text(_event),
            FilledButton(
              onPressed: () =>
                  setState(() => _status = (_status + 1) % _statuses.length),
              child: const Text('Next status'),
            ),
          ],
        ),
      ),
    ),
  );
}
