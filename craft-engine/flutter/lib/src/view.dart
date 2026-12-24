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

// Keeps a surface on screen: patches go in, and only the widgets they name
// rebuild.

import 'dart:async' show scheduleMicrotask;
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import 'engine.dart';

/// Builds one building block, such as `core::Text`, from its props.
typedef CraftBlock = Widget Function(BuildContext context, CraftProps props);

/// Reports what a control did, such as `{'value': 'new text'}`.
typedef CraftHandler = void Function([Map<String, Object?> arguments]);

/// Makes the widget for one item of a lazy list.
///
/// The key is the item's identity, a string or an integer. The item is one from
/// the props, not a copy of it: only then do the handlers in it keep working.
typedef CraftBuilder = Widget Function(Object key, Object? item);

/// Something that the app must act on.
class CraftEvent {
  const CraftEvent(this.name, this.arguments, {required this.isHandler});

  /// The event's name in the template, or the id that the app gave in
  /// `{'$onHost': id}` if this [isHandler].
  final String name;

  final Map<String, Object?> arguments;

  /// Whether this fires a handler that the app passed in as an argument.
  final bool isHandler;
}

/// Something that failed in a template. The rest of the UI still shows.
class CraftError {
  const CraftError(this.kind, this.message);

  final String kind;

  /// What went wrong; it names the template and line.
  final String message;

  @override
  String toString() => '$kind: $message';
}

/// Shows a template with the app's own widgets.
///
/// When something is registered in the [engine], such as a new version of the
/// template, the view shows it in the next frame. The local state of templates
/// in a library that was registered again starts over, and other state stays.
/// So don't register in a build method.
class CraftView extends StatefulWidget {
  const CraftView({
    super.key,
    required this.engine,
    required this.library,
    required this.widget,
    required this.blocks,
    this.arguments = const {},
    this.data = const {},
    this.hostWidgets = const {},
    this.onEvent,
    this.onError,
  });

  /// Holds the templates. The app disposes it.
  final CraftEngine engine;

  /// The template to show: the exported [widget] of [library].
  final String library;
  final String widget;

  /// The building blocks, by full name, such as `core::Text`.
  ///
  /// A `craft::Error` here replaces the way a failure looks.
  final Map<String, CraftBlock> blocks;

  /// The template's `args`. See [CraftSurface.setArguments] for handlers.
  final Map<String, Object?> arguments;

  /// The template's `data`.
  final Object? data;

  /// The widgets that arguments refer to with `{'$hostWidget': 'id'}`.
  final Map<String, Widget> hostWidgets;

  final void Function(CraftEvent event)? onEvent;

  final void Function(CraftError error)? onError;

  @override
  State<CraftView> createState() => _CraftViewState();
}

class _CraftViewState extends State<CraftView> {
  late _Screen _screen = _Screen(widget, _rebuild);

  void _rebuild() {
    if (mounted) setState(() {});
  }

  @override
  void didUpdateWidget(CraftView old) {
    super.didUpdateWidget(old);
    if (widget.engine != old.engine ||
        widget.library != old.library ||
        widget.widget != old.widget) {
      _screen.dispose();
      _screen = _Screen(widget, _rebuild);
    } else {
      _screen.update(widget);
    }
  }

  @override
  void dispose() {
    _screen.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) {
      // In a scrolling page the height has no limit; the window's counts then.
      final size = constraints.constrain(MediaQuery.sizeOf(context));
      _screen.render(size, MediaQuery.disableAnimationsOf(context));
      return ValueListenableBuilder(
        // Another screen has other nodes with the same ids.
        key: ObjectKey(_screen),
        valueListenable: _screen.root,
        builder: (_, node, _) => node?.widget ?? const SizedBox.shrink(),
      );
    },
  );
}

/// A surface and its nodes.
class _Screen {
  _Screen(this.view, this._rebuild)
    : _engine = view.engine,
      _surface = view.engine.open(view.library, view.widget) {
    _setInputs();
    _engine.addListener(_engineChanged);
  }

  final CraftEngine _engine;
  final CraftSurface _surface;
  final VoidCallback _rebuild;
  CraftView view;

  final nodes = <int, _Node>{};
  final root = ValueNotifier<_Node?>(null);

  /// The items of builders that are on screen, by builder and key.
  final _items = <(int, Object), _Item>{};

  String? _arguments, _data;
  bool _stale = true;
  bool _engineStale = false;
  bool _disposed = false;

  void update(CraftView next) {
    final old = view;
    view = next;
    _setInputs();
    final blocksChanged = !mapEquals(old.blocks, next.blocks);
    final hostChanged = !mapEquals(old.hostWidgets, next.hostWidgets);
    for (final node in nodes.values) {
      if (blocksChanged || hostChanged && node.type == _hostType) {
        node.changed();
      }
    }
  }

  /// Passes on the arguments and data if they changed. Apps often make a new
  /// but equal map in each build.
  void _setInputs() {
    final arguments = jsonEncode(view.arguments);
    if (arguments != _arguments) {
      _surface.setArguments(view.arguments);
      _arguments = arguments;
      _stale = true;
    }
    final data = jsonEncode(view.data);
    if (data != _data) {
      _surface.setData(view.data);
      _data = data;
      _stale = true;
    }
  }

  /// Reloads in the next frame, once for all that is registered until then.
  void _engineChanged() {
    if (_engineStale) return;
    _engineStale = true;
    // Not now, because this may be in the middle of a build.
    WidgetsBinding.instance.ensureVisualUpdate();
    scheduleMicrotask(_rebuild);
  }

  void render(Size size, bool reducedMotion) {
    if (_engineStale && !_engine.isDisposed) {
      _surface.reload(_engine);
      _stale = true;
    }
    _engineStale = false;
    final mediaChanged = _surface.setMedia(
      size.width,
      size.height,
      platform: defaultTargetPlatform.name.toLowerCase(),
      reducedMotion: reducedMotion,
    );
    if (!mediaChanged && !_stale) return;
    _stale = false;
    _apply(_surface.render());
  }

  void fire(int handler, Map<String, Object?> arguments) {
    if (_disposed) return;
    final reaction = _surface.fire(handler, arguments);
    _apply(reaction['patch'] as Map<String, Object?>);
    _reportErrors(reaction['errors']);
    for (final event in _maps(reaction['events'])) {
      final id = event['handler'] as String?;
      view.onEvent?.call(
        CraftEvent(
          id ?? event['event'] as String,
          event['arguments'] as Map<String, Object?>,
          isHandler: id != null,
        ),
      );
    }
  }

  /// Shows an item of a builder. For a new `item`, call it again.
  _Item build(int builder, Object key, Object? item) {
    final shown = _items[(builder, key)] ??= _Item();
    _apply(_surface.build(builder, key, item));
    return shown;
  }

  void release(int builder, Object key) {
    _items.remove((builder, key));
    if (!_disposed) _apply(_surface.release(builder, key));
  }

  void _apply(Map<String, Object?> patch) {
    for (final change in _maps(patch['changes'])) {
      final id = change['id'] as int;
      switch (change['op']) {
        case 'create':
          nodes[id] = _Node(
            this,
            id,
            change['type'] as String,
            change['props'] as Map<String, Object?>,
          );
        case 'update':
          final node = nodes[id]!;
          node.props.addAll(change['set'] as Map<String, Object?>);
          (change['unset'] as List<Object?>).forEach(node.props.remove);
          node.changed();
        case 'root':
          root.value = nodes[id];
        case 'item':
          final key = (change['builder'] as int, change['key']!);
          _items[key]?.node.value = nodes[id];
      }
    }
    (patch['removed'] as List<Object?>).forEach(nodes.remove);
    _reportErrors(patch['errors']);
  }

  void _reportErrors(Object? errors) {
    for (final error in _maps(errors)) {
      final report = CraftError(
        error['kind'] as String,
        error['message'] as String,
      );
      // After this frame, so that the app may call setState.
      scheduleMicrotask(() => view.onError?.call(report));
    }
  }

  void dispose() {
    _disposed = true;
    _engine.removeListener(_engineChanged);
    _surface.dispose();
  }

  static Iterable<Map<String, Object?>> _maps(Object? list) =>
      (list as List<Object?>).cast();
}

const _hostType = 'craft::Host';
const _errorType = 'craft::Error';

/// A node of the patch format. It notifies when its props change.
class _Node with ChangeNotifier {
  _Node(this.screen, this.id, this.type, this.props);

  final _Screen screen;
  final int id;
  final String type;
  final Map<String, Object?> props;

  void changed() => notifyListeners();

  /// The widget that shows this node. As it is always the same instance,
  /// Flutter skips it when its parent rebuilds.
  late final Widget widget = CraftNode._(this);

  Widget build(BuildContext context) {
    final props = CraftProps._(this);
    final block = screen.view.blocks[type];
    if (block != null) return block(context, props);
    return switch (type) {
      _hostType =>
        screen.view.hostWidgets[props.string('id')] ?? const SizedBox.shrink(),
      _errorType => _ErrorBox(props.string('message') ?? ''),
      _ => _ErrorBox('There is no building block $type'),
    };
  }
}

/// The widget of one node, which rebuilds when an update for it arrives.
class CraftNode extends ListenableBuilder {
  CraftNode._(this._node)
    : super(
        key: ValueKey(_node.id),
        listenable: _node,
        builder: (context, _) => _node.build(context),
      );

  final _Node _node;

  /// The building block's full name.
  String get type => _node.type;

  /// The props as they are now. A parent that reads them doesn't rebuild when
  /// they change.
  CraftProps get props => CraftProps._(_node);
}

class _ErrorBox extends StatelessWidget {
  const _ErrorBox(this.message);

  final String message;

  @override
  Widget build(BuildContext context) => Text(
    message,
    style: const TextStyle(fontSize: 12, color: Color(0xFFD93025)),
  );
}

/// An item of a builder that is on screen.
class _Item {
  final node = ValueNotifier<_Node?>(null);

  /// How many widgets show it: two for a moment, when a list moves an item.
  int users = 0;
}

/// Shows an item for as long as this widget lives.
class _ItemView extends StatefulWidget {
  _ItemView(this.screen, this.builder, this.id, this.item)
    : super(key: ValueKey((builder, id)));

  final _Screen screen;
  final int builder;
  final Object id;
  final Object? item;

  @override
  State<_ItemView> createState() => _ItemViewState();
}

class _ItemViewState extends State<_ItemView> {
  late final _Item _shown;

  _Item _build() => widget.screen.build(widget.builder, widget.id, widget.item);

  @override
  void initState() {
    super.initState();
    _shown = _build();
    _shown.users++;
  }

  @override
  void didUpdateWidget(_ItemView old) {
    super.didUpdateWidget(old);
    _build();
  }

  @override
  void dispose() {
    if (--_shown.users == 0) widget.screen.release(widget.builder, widget.id);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ValueListenableBuilder(
    valueListenable: _shown.node,
    builder: (_, node, _) => node?.widget ?? const SizedBox.shrink(),
  );
}

/// The props of a node, ready for a building block to use.
///
/// Templates can pass anything, so a prop of another type reads as null.
class CraftProps {
  CraftProps._(this._node);

  final _Node _node;

  /// Any prop. In it, at any depth, a node is a [CraftNode], a handler a
  /// [CraftHandler] and a builder a [CraftBuilder].
  Object? operator [](String name) => _resolve(_node.props[name]);

  String? string(String name) => _as(name);

  double? number(String name) => _as<num>(name)?.toDouble();

  CraftNode? child(String name) => _as(name);

  List<CraftNode> children(String name) => [
    ...?_as<List<Object?>>(name)?.whereType(),
  ];

  /// Null if the handler would do nothing; show the control disabled then.
  CraftHandler? handler(String name) => _as(name);

  CraftBuilder? builder(String name) => _as(name);

  T? _as<T>(String name) => switch (this[name]) {
    final T value => value,
    _ => null,
  };

  Object? _resolve(Object? value) {
    final resolved = _resolveParts(value);
    if (resolved is Map || resolved is List || resolved is Function) {
      _received[resolved!] = value;
    }
    return resolved;
  }

  Object? _resolveParts(Object? value) {
    final screen = _node.screen;
    switch (value) {
      case {r'$node': final int id}:
        return screen.nodes[id]?.widget;
      case {r'$handler': final int id}:
        return ([Map<String, Object?> arguments = const {}]) =>
            screen.fire(id, arguments);
      case {r'$builder': final int id}:
        return (Object key, Object? item) =>
            _ItemView(screen, id, key, _asReceived(item));
      case final List<Object?> list:
        return [for (final item in list) _resolve(item)];
      case final Map<String, Object?> map:
        // The engine puts a $ before a key of the template's own that starts
        // with one.
        return {
          for (final MapEntry(:key, :value) in map.entries)
            key.startsWith(r'$$') ? key.substring(1) : key: _resolve(value),
        };
      default:
        return value;
    }
  }
}

/// What the engine sent, for each value that [CraftProps] made from it. The
/// engine wants an item back as it sent it, with its references to handlers.
final _received = Expando<Object>();

Object? _asReceived(Object? item) =>
    item is Map || item is List || item is Function
    ? _received[item!] ?? item
    : item;
