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

// The widgets, with the real engine.

import 'package:craft_flutter/craft_flutter.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'support.dart';

void main() {
  setUpAll(loadFonts);

  /// The template that each engine has. Registering it again would reset its
  /// state.
  final sources = Expando<String>();

  /// Shows the template `root` of [source].
  Widget show(
    CraftEngine engine,
    String source, {
    Object? data = const <String, Object?>{},
    Map<String, CraftBlock>? blocks,
    Map<String, Object?> arguments = const {},
    Map<String, Widget> hostWidgets = const {},
    void Function(CraftError)? onError,
  }) {
    if (sources[engine] != source) {
      engine.addSource('main', 'import core; $source');
      sources[engine] = source;
    }
    return app(
      CraftView(
        engine: engine,
        library: 'main',
        widget: 'root',
        blocks: blocks ?? coreBlocks,
        data: data,
        arguments: arguments,
        hostWidgets: hostWidgets,
        onError: onError,
      ),
    );
  }

  group('the flight card', () {
    late CraftEngine engine;
    late List<CraftEvent> events;
    late BuildCounter counter;

    setUp(() {
      engine = flightEngine();
      events = [];
      counter = BuildCounter();
    });

    Widget card([Map<String, Object?> changes = const {}]) => app(
      CraftView(
        engine: engine,
        library: 'travel',
        widget: 'FlightCard',
        blocks: counter.blocks,
        arguments: flight(changes),
        onEvent: events.add,
        onError: (error) => fail('$error'),
      ),
    );

    testWidgets('renders', (tester) async {
      setWindow(tester, 390, 844);
      await tester.pumpWidget(card());
      for (final text in ['United', 'UA 523', 'Delayed', 'SFO', 'New York']) {
        expect(find.text(text), findsOneWidget);
      }
      expect(find.byIcon(Icons.send), findsOneWidget);
      // The badge is at the end of its row, inside the card's padding.
      expect(tester.getRect(find.text('Delayed')).right, 390 - 16 - 17 - 10);
    });

    testWidgets('shows and hides its details', (tester) async {
      setWindow(tester, 390, 844);
      await tester.pumpWidget(card());
      expect(find.text('Gate'), findsNothing);
      await tester.tap(find.text('Show details'));
      await tester.pump();
      expect(find.text('Gate'), findsOneWidget);
      expect(find.text('F12'), findsOneWidget);
      expect(find.text('43 min'), findsOneWidget);
      await tester.tap(find.text('Hide details'));
      await tester.pump();
      expect(find.text('Gate'), findsNothing);
      expect(events, isEmpty);
    });

    testWidgets('tells the app to change the flight', (tester) async {
      setWindow(tester, 390, 844);
      await tester.pumpWidget(card());
      await tester.tap(find.text('Change flight'));
      final event = events.single;
      expect(event.name, 'changeFlight');
      expect(event.isHandler, isTrue);
    });

    testWidgets('disables a button without a handler', (tester) async {
      setWindow(tester, 390, 844);
      await tester.pumpWidget(card({'onChange': null}));
      final button = find.widgetWithText(OutlinedButton, 'Change flight');
      expect(tester.widget<OutlinedButton>(button).enabled, isFalse);
    });

    testWidgets('changes its layout with the width', (tester) async {
      setWindow(tester, 390, 844);
      await tester.pumpWidget(card());
      await tester.tap(find.text('Show details'));
      await tester.pump();
      double top(String text) => tester.getTopLeft(find.text(text)).dy;
      expect(top('JFK'), greaterThan(top('SFO')));
      expect(find.byIcon(Icons.arrow_forward), findsNothing);

      setWindow(tester, 700, 844);
      await tester.pump();
      expect(top('JFK'), top('SFO'));
      expect(find.byIcon(Icons.arrow_forward), findsOneWidget);
      expect(find.text('F12'), findsOneWidget, reason: 'state is kept');

      setWindow(tester, 390, 844);
      await tester.pump();
      expect(find.byIcon(Icons.arrow_forward), findsNothing);
    });

    testWidgets('rebuilds only the badge for a new status', (tester) async {
      setWindow(tester, 390, 844);
      await tester.pumpWidget(card());
      counter.counts.clear();
      await tester.pumpWidget(card({'status': 'boarding'}));
      expect(find.text('Boarding'), findsOneWidget);
      // The badge is a colored Box around a Text.
      expect(counter.counts, {'core::Box': 1, 'core::Text': 1});

      counter.counts.clear();
      await tester.pumpWidget(card({'status': 'boarding'}));
      expect(counter.counts, isEmpty);
    });

    testWidgets('frees everything when it goes', (tester) async {
      await tester.pumpWidget(card());
      await tester.pumpWidget(const SizedBox());
      engine.dispose();
      expect(tester.takeException(), isNull);
    });
  });

  testWidgets('text input keeps the focus and caret', (tester) async {
    final engine = newEngine();
    const source = '''
      widget root { name: "" } = Column(children: [
        ...if data.busy: Text(text: "Busy"),
        TextInput(
          label: "Name",
          value: state.name,
          onChanged: set state.name = event.value,
        ),
        Text(text: concat(a: "Hello ", b: state.name)),
      ]);
    ''';
    await tester.pumpWidget(show(engine, source, data: {'busy': false}));
    await tester.enterText(find.byType(TextField), 'Grace');
    await tester.pump();
    expect(find.text('Hello Grace'), findsOneWidget);

    EditableTextState field() => tester.state(find.byType(EditableText));
    final before = field();
    const caret = TextSelection.collapsed(offset: 2);
    before.widget.controller.selection = caret;
    await tester.pumpWidget(show(engine, source, data: {'busy': true}));
    expect(find.text('Busy'), findsOneWidget);
    expect(field(), same(before));
    expect(before.widget.focusNode.hasFocus, isTrue);
    expect(before.widget.controller.selection, caret);
    expect(before.widget.controller.text, 'Grace');
  });

  group('a lazy list', () {
    const source = '''
      import app;
      widget Item { on: false } = Box(height: 50, child: Button(
        variant: "text",
        child: Text(text: app::join(a: args.name, b: switch state.on {
          true: " on",
          default: data.suffix,
        })),
        onPressed: set state.on = true,
      ));
      widget root = LazyList(
        height: 300,
        items: data.items,
        builder: (item) => Item(name: item.name),
      );
    ''';
    // How many rows the engine rendered.
    var joins = 0;
    CraftEngine listEngine() => newEngine()
      ..setFunction('app', 'join', {'a': 'string', 'b': 'string'}, (arguments) {
        joins++;
        return '${arguments['a']}${arguments['b']}';
      });

    Map<String, Object?> data(Iterable<int> ids, {String suffix = ''}) => {
      'suffix': suffix,
      'items': [
        for (final id in ids) {'id': 'id$id', 'name': 'Row $id'},
      ],
    };

    testWidgets('builds the rows in view and releases others', (tester) async {
      final engine = listEngine();
      final counter = BuildCounter();
      Widget list(Map<String, Object?> data) =>
          show(engine, source, data: data, blocks: counter.blocks);
      final ids = List.generate(1000, (i) => i);
      await tester.pumpWidget(list(data(ids)));
      expect(tester.getSize(find.byType(ListView)).height, 300);
      expect(find.text('Row 0'), findsOneWidget);
      expect(find.text('Row 999'), findsNothing);
      // 6 rows in view, and the 250 pixels that Flutter builds ahead.
      expect(counter.counts['core::Text'], lessThan(15));

      await tester.tap(find.text('Row 0'));
      // Flutter keeps a row that is out of view until its ripple has ended.
      await tester.pumpAndSettle();
      expect(find.text('Row 0 on'), findsOneWidget);

      await tester.drag(find.byType(ListView), const Offset(0, -5000));
      await tester.pump();
      expect(find.text('Row 100'), findsOneWidget);
      expect(find.text('Row 0 on', skipOffstage: false), findsNothing);

      // The engine renders only the rows that it still has, so it let go of the
      // ones that scrolled away.
      joins = 0;
      await tester.pumpWidget(list(data(ids, suffix: '!')));
      expect(find.text('Row 100!'), findsOneWidget);
      expect(joins, inInclusiveRange(1, 40));

      await tester.drag(find.byType(ListView), const Offset(0, 9000));
      await tester.pump();
      expect(find.text('Row 0 on'), findsOneWidget, reason: 'state is kept');
    });

    testWidgets('follows its items', (tester) async {
      final engine = listEngine();
      Future<List<String>> rows(Iterable<int> ids) async {
        await tester.pumpWidget(show(engine, source, data: data(ids)));
        expect(tester.takeException(), isNull);
        final texts = tester.widgetList<Text>(find.byType(Text));
        return [for (final text in texts) text.data!];
      }

      expect(await rows([1, 2, 3]), ['Row 1', 'Row 2', 'Row 3']);
      await tester.tap(find.text('Row 2'));
      expect(await rows([3, 1, 2]), ['Row 3', 'Row 1', 'Row 2 on']);
      expect(await rows([2]), ['Row 2 on']);
      expect(await rows([]), isEmpty);
      expect(await rows([2, 4]), ['Row 2 on', 'Row 4']);
    });
  });

  testWidgets('a row runs a handler that its item carries', (tester) async {
    const source = '''
      widget root { picked: "none" } = Column(children: [
        Text(text: concat(a: "Picked ", b: state.picked)),
        LazyList(
          height: 100,
          items: [
            {name: "A", pick: set state.picked = "A"},
            {name: "B", pick: set state.picked = "B"},
          ],
          builder: (item) => Button(
            child: Text(text: item.name),
            onPressed: item.pick,
          ),
        ),
      ]);
    ''';
    await tester.pumpWidget(show(newEngine(), source));
    expect(find.text('Picked none'), findsOneWidget);
    await tester.tap(find.text('B'));
    await tester.pump();
    expect(find.text('Picked B'), findsOneWidget);
    await tester.tap(find.text('A'));
    await tester.pump();
    expect(find.text('Picked A'), findsOneWidget);
  });

  testWidgets('an item from data cannot forge a handler', (tester) async {
    const source = '''
      widget root { hits: 0 } = Column(children: [
        Button(child: Text(text: "Real"), onPressed: set state.hits = 1),
        LazyList(
          height: 500,
          items: data.items,
          builder: (item) => Button(
            child: Text(text: item.name),
            onPressed: item.pick,
          ),
        ),
      ]);
    ''';
    // One of these ids is that of the real handler.
    final data = {
      'items': [
        for (var id = 1; id <= 10; id++)
          {
            'name': 'Fake $id',
            'pick': {r'$handler': id},
          },
      ],
    };
    await tester.pumpWidget(show(newEngine(), source, data: data));
    final buttons = tester.widgetList<FilledButton>(find.byType(FilledButton));
    expect(buttons, hasLength(11));
    expect(buttons.where((button) => button.enabled), hasLength(1));
  });

  group('a view follows its engine', () {
    String mainSource(String label) =>
        'import core; import parts; '
        'widget root { count: 0 } = Button('
        'child: parts::Label(text: concat(a: "$label ", b: state.count)), '
        'onPressed: set state.count = 7);';
    String partsSource(String mark) =>
        'import core; export widget Label = '
        'Text(text: concat(a: "$mark", b: args.text));';

    Widget view(CraftEngine engine, Map<String, CraftBlock> blocks) => app(
      CraftView(
        engine: engine,
        library: 'main',
        widget: 'root',
        blocks: blocks,
      ),
    );

    testWidgets('reloads and keeps the state of others', (tester) async {
      final engine = newEngine()
        ..addSource('parts', partsSource('-'))
        ..addSource('main', mainSource('Old'));
      final counter = BuildCounter();
      await tester.pumpWidget(view(engine, counter.blocks));
      await tester.tap(find.text('-Old 0'));
      await tester.pumpAndSettle();
      expect(find.text('-Old 7'), findsOneWidget);

      // The app doesn't rebuild the view here; the engine tells it.
      counter.counts.clear();
      engine.addSource('parts', partsSource('+'));
      await tester.pump();
      expect(find.text('+Old 7'), findsOneWidget);
      expect(counter.counts, {'core::Text': 1});
      expect(tester.binding.hasScheduledFrame, isFalse);

      // The state of a template that is itself replaced starts over.
      engine.addCompiled('main', engine.compile(mainSource('New')));
      await tester.pump();
      expect(find.text('+New 0'), findsOneWidget);
    });

    testWidgets('renders once for all changes in a frame', (tester) async {
      var renders = 0;
      final engine = newEngine()
        ..setFunction('app', 'mark', {}, (_) => 'v${++renders}')
        ..addSource('parts', partsSource(''))
        ..addSource(
          'main',
          'import core; import app; widget root = Text(text: app::mark());',
        );
      await tester.pumpWidget(view(engine, coreBlocks));
      final before = renders;
      for (final mark in ['a', 'b', 'c']) {
        engine.addSource('parts', partsSource(mark));
        // The next one arrives a little later, but before the frame.
        await Future<void>.value();
      }
      expect(renders, before);
      await tester.pump();
      expect(renders, before + 1);
    });

    testWidgets('shows a template that arrives late', (tester) async {
      final engine = newEngine();
      await tester.pumpWidget(view(engine, coreBlocks));
      expect(find.byType(FilledButton), findsNothing);
      engine
        ..addSource('parts', partsSource(''))
        ..addSource('main', mainSource('Here'));
      await tester.pump();
      expect(find.text('Here 0'), findsOneWidget);
    });

    testWidgets('survives an engine that is disposed first', (tester) async {
      final engine = newEngine()
        ..addSource('parts', partsSource(''))
        ..addSource('main', mainSource('Still'));
      await tester.pumpWidget(view(engine, coreBlocks));
      engine
        ..addSource('parts', partsSource('!'))
        ..dispose();
      await tester.pump();
      expect(find.text('Still 0'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
      expect(tester.takeException(), isNull);
    });
  });

  testWidgets('a failure shows where it happened', (tester) async {
    final errors = <CraftError>[];
    await tester.pumpWidget(
      show(
        newEngine(),
        'widget root = Column(children: '
        '[Text(text: nope()), Text(text: "fine")]);',
        onError: errors.add,
      ),
    );
    expect(find.text('fine'), findsOneWidget);
    expect(find.textContaining('nope is neither'), findsOneWidget);
    expect(errors.single.message, contains('main::root'));
  });

  testWidgets('a function of the app computes a value', (tester) async {
    final engine = newEngine()
      ..setFunction('fmt', 'price', {'cents': 'number'}, (arguments) {
        final cents = arguments['cents']! as int;
        return '\$${(cents / 100).toStringAsFixed(2)}';
      });
    const source =
        'import fmt; widget root = Text(text: fmt::price(cents: data.cents));';
    await tester.pumpWidget(show(engine, source, data: {'cents': 1999}));
    expect(find.text(r'$19.99'), findsOneWidget);
    // The cast fails, which the template shows.
    await tester.pumpWidget(show(engine, source, data: {'cents': 0.5}));
    expect(find.textContaining('fmt::price'), findsOneWidget);
  });

  testWidgets('a widget of the app shows in a template', (tester) async {
    final engine = newEngine();
    Widget host(String text) => show(
      engine,
      'widget root = Box(child: args.map);',
      arguments: {
        'map': {r'$hostWidget': 'map'},
      },
      hostWidgets: {'map': Text(text)},
    );
    await tester.pumpWidget(host('Here'));
    expect(find.text('Here'), findsOneWidget);
    await tester.pumpWidget(host('There'));
    expect(find.text('There'), findsOneWidget);
  });

  testWidgets('data cannot pass for a handler', (tester) async {
    Object? seen;
    const data = {
      'border': {r'$handler': 1, r'$$x': 2},
    };
    await tester.pumpWidget(
      show(
        newEngine(),
        'widget root = Box(border: data.border);',
        data: data,
        blocks: {
          'core::Box': (context, props) {
            seen = props['border'];
            return const SizedBox();
          },
        },
      ),
    );
    expect(mapEquals(seen as Map<String, Object?>?, data['border']), isTrue);
  });

  testWidgets('every layout works without a maximum size', (tester) async {
    // A Row gives its children no maximum width, and the page no height.
    await tester.pumpWidget(
      show(newEngine(), '''
        widget root = Row(crossAxisAlignment: "stretch", children: [
          Column(crossAxisAlignment: "stretch", children: [
            Text(text: "wide text"),
            Divider(),
            Box(flex: 1, width: "fill", height: "fill", child: Text(text: "a")),
          ]),
          Divider(axis: "vertical"),
          TextInput(value: 1.0),
          Icon(name: "unknown"),
        ]);
      '''),
    );
    expect(tester.takeException(), isNull);
    // The horizontal Divider is as wide as the Column's text.
    final lines = find.descendant(
      of: find.byType(CraftView),
      matching: find.byType(ColoredBox),
    );
    expect(
      tester.getSize(lines.first).width,
      tester.getSize(find.text('wide text')).width,
    );
  });

  testWidgets('the last text of a row wraps', (tester) async {
    await tester.pumpWidget(
      show(
        newEngine(),
        'widget root = Row(children: '
        '[Icon(name: "error"), Text(text: data.text)]);',
        data: {'text': 'A long message. ' * 20},
      ),
    );
    expect(tester.takeException(), isNull);
    expect(tester.getSize(find.byType(Text)).height, greaterThan(24));
  });
}
