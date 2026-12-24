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

// The binding on its own, without widgets.

import 'dart:convert';

import 'package:craft_flutter/craft_flutter.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

void main() {
  test('a surface gives patches and reactions', () {
    final surface = flightEngine().open('travel', 'FlightCard');
    addTearDown(surface.dispose);
    surface.setArguments(flight());
    expect(surface.setMedia(390, 800, platform: 'ios'), isTrue);
    final patch = surface.render();
    expect(patch['errors'], isEmpty);
    expect(jsonEncode(patch), contains('Show details'));
    expect(surface.setMedia(420, 800, platform: 'ios'), isFalse);
    expect(surface.setMedia(700, 800, platform: 'ios'), isTrue);

    // Handlers are numbered among the nodes, so look for the first one.
    final handler = RegExp(r'"onPressed":\{"\$handler":(\d+)');
    final id = int.parse(handler.firstMatch(jsonEncode(patch))![1]!);
    final reaction = surface.fire(id);
    expect(reaction['events'], isEmpty);
    expect(jsonEncode(reaction['patch']), contains('Hide details'));
  });

  test('a compiled library renders the same as its source', () {
    final engine = flightEngine();
    final compiled = newEngine()
      ..addCompiled('ui', engine.compile(example('ui.craft')))
      ..addCompiled('travel', engine.compile(example('travel.craft')));
    final patches = [
      for (final from in [engine, compiled])
        (from.open('travel', 'FlightCard')..setArguments(flight())).render(),
    ];
    expect(patches[1], patches[0]);
  });

  test('a library with limits reads only its own data', () {
    final engine = newEngine()
      ..addSource(
        'weather',
        'import core; export widget Card = Column(children: ['
            'Text(text: data.weather), Text(text: data.account)]);',
      )
      ..limitLibrary('weather', data: {'weather'}, imports: {'core'})
      ..addSource(
        'main',
        'import core; import weather; widget root = weather::Card();',
      );
    final surface = engine.open('main', 'root');
    addTearDown(surface.dispose);
    surface.setData({'weather': 'sunny', 'account': r'$ 90'});
    final patch = jsonEncode(surface.render());
    expect(patch, contains('weather may not read data.account'));
    expect(patch, isNot(contains(r'$ 90')));
  });

  test('a mistake is an exception that says where it is', () {
    final engine = newEngine();
    expect(
      () => engine.addSource('bad', 'widget'),
      throwsA(
        isA<CraftException>().having(
          (e) => e.message,
          'message',
          contains('bad:'),
        ),
      ),
    );
    expect(
      () => CraftEngine(libraryPath: craftLibrary, limits: {'nope': 1}),
      throwsA(isA<CraftException>()),
    );
  });

  test('reload shows a new template and keeps the state', () {
    String source(String text) =>
        'import core; widget root { n: 7 } = Text(text: $text);';
    final engine = newEngine()..addSource('main', source('"old"'));
    final surface = engine.open('main', 'root')..render();
    addTearDown(surface.dispose);
    engine.addSource('main', source('state.n'));
    expect(surface.render()['changes'], isEmpty);
    surface.reload(engine);
    expect(jsonEncode(surface.render()), contains('"set":{"text":7}'));
  });

  test('a surface and its functions outlive the engine', () {
    final engine = newEngine()
      ..setFunction('app', 'twice', {
        'text': 'string',
      }, (arguments) => '${arguments['text']}${arguments['text']}')
      ..addSource(
        'main',
        'import core; import app; '
            'widget root = Text(text: app::twice(text: args.text));',
      );
    final surface = engine.open('main', 'root');
    engine.dispose();
    engine.dispose();
    surface.setArguments({'text': 'é'});
    expect(jsonEncode(surface.render()), contains('"text":"éé"'));
    surface.dispose();
    surface.dispose();
    expect(surface.render, throwsStateError);
    expect(() => engine.open('main', 'root'), throwsStateError);
  });

  test('a function cannot use the engine that is running it', () {
    late final CraftSurface surface;
    final engine = newEngine()
      ..setFunction('app', 'again', {}, (_) => surface.render())
      ..addSource(
        'main',
        'import core; import app; widget root = Text(text: app::again());',
      );
    surface = engine.open('main', 'root');
    addTearDown(surface.dispose);
    expect(jsonEncode(surface.render()['errors']), contains('is running it'));
  });
}
