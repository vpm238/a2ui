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

/// Runs Craft's own engine (`a2ui_craft`) on its example templates, on any
/// platform Dart compiles for. No dart:io, so one source gives AOT, JS and Wasm.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:a2ui_craft/a2ui_craft.dart';

import 'templates.g.dart';

const _primitives = {
  'List', 'Column', 'Row', 'Box', 'Text', 'Icon', 'Button', 'Divider', //
};

final class _Core extends PrimitiveLibrary {
  const _Core();
  @override
  Iterable<String> get widgetNames => _primitives;
  @override
  Map<String, Map<String, Object?>> get widgetMeta => {
    for (final p in _primitives) p: const {},
  };
}

LibraryName _lib(String name) => LibraryName([name]);

/// A registry, a runtime and the patch encoder: what a native host would embed.
final class CraftSession {
  CraftSession(Map<String, Uint8List> blobs, this.count) {
    final registry = TemplateRegistry()
      ..setPrimitiveLibrary(_lib('core'), const _Core());
    for (final MapEntry(:key, :value) in blobs.entries) {
      registry.setTemplateLibrary(_lib(key), decodeLibraryBlob(value));
    }
    flights = [for (var i = 0; i < count; i++) _flight(i, 'onTime')];
    runtime = CraftRuntime(
      registry,
      library: _lib('feed'),
      widget: 'root',
      args: _args(),
      media: _phone,
    );
  }

  static final _phone = MediaContext.fromSize(390, 844);
  static final _tablet = MediaContext.fromSize(840, 1200);
  static const _statuses = ['onTime', 'boarding', 'delayed', 'cancelled'];

  final int count;
  late final CraftRuntime runtime;
  late final List<Map<String, Object?>> flights;
  final PatchWriter patch = PatchWriter();
  Expansion? last;
  var _wide = false;
  var _tick = 0;

  static Map<String, Object?> _flight(int i, String status) => {
    'airline': 'Airline ${i % 7}', 'number': 'A2 $i', 'status': status, //
    'from': {'code': 'SFO', 'city': 'San Francisco'},
    'to': {'code': 'JFK', 'city': 'New York'}, //
    'departs': '08:${i % 60}',
    'arrives': '16:${i % 60}',
    'terminal': '2',
    'gate': 'B$i',
    'seat': '12A',
  };

  Map<String, Object?> _args() => {
    'title': 'Flights',
    'flights': flights,
    'onChange': const HostHandler('change'),
  };

  /// One flight's status changes, as a streaming agent update would do.
  int update() {
    flights[3] = _flight(3, _statuses[++_tick % 4]);
    runtime.args = _args();
    return render();
  }

  /// The surface crosses the compact/medium breakpoint.
  int resize() {
    _wide = !_wide;
    runtime.media = _wide ? _tablet : _phone;
    return render();
  }

  /// Expands and encodes what changed; returns the patch size in bytes.
  int render() {
    final next = runtime.expand();
    if (next.errors.isNotEmpty) throw StateError('${next.errors.first}');
    patch.write(last?.root, next.root);
    last = next;
    return patch.length;
  }
}

/// Flattens an expansion for a host in another language. Subtrees that the
/// runtime reused are the same object, so they cost one byte.
final class PatchWriter {
  Uint8List bytes = Uint8List(1 << 16);
  int length = 0;
  int nodes = 0;

  void write(Object? previous, Object next) {
    length = 0;
    nodes = 0;
    _value(previous, next);
  }

  void _u8(int v) {
    if (length == bytes.length)
      bytes = Uint8List(length * 2)..setRange(0, length, bytes);
    bytes[length++] = v;
  }

  void _varint(int v) {
    while (v > 127) {
      _u8((v & 127) | 128);
      v = v ~/ 128;
    }
    _u8(v);
  }

  void _string(String s) {
    _varint(s.length);
    for (var i = 0; i < s.length; i++) {
      _u8(s.codeUnitAt(i));
    }
  }

  void _value(Object? before, Object v) {
    if (identical(before, v) && (v is WidgetNode || v is Map || v is List))
      return _u8(0);
    switch (v) {
      case WidgetNode():
        nodes++;
        _u8(1);
        _string(v.name.widget);
        _map(before is WidgetNode ? before.arguments : null, v.arguments);
      case String():
        _u8(2);
        _string(v);
      case bool():
        _u8(v ? 3 : 4);
      case num():
        _u8(5);
        _string('$v');
      case List<Object>():
        _u8(6);
        _varint(v.length);
        for (var i = 0; i < v.length; i++) {
          _value(
            before is List<Object> && i < before.length ? before[i] : null,
            v[i],
          );
        }
      case Map<String, Object>():
        _u8(7);
        _map(before is Map<String, Object> ? before : null, v);
      default:
        _u8(8); // A handler: the host fires it by path.
    }
  }

  void _map(Map<String, Object>? before, Map<String, Object> v) {
    _varint(v.length);
    for (final e in v.entries) {
      _string(e.key);
      _value(before?[e.key], e.value);
    }
  }
}

/// Binary template libraries, in the order a registry needs them.
Map<String, Uint8List> encodeTemplates() => {
  for (final name in ['ui', 'travel', 'feed'])
    name: encodeLibraryBlob(parseLibraryFile(templateSources[name]!)),
};

int checksum(CraftSession s) {
  var h = 7;
  for (final c in utf8.encode(jsonEncode(s.last!.toJson()))) {
    h = (h * 31 + c) & 0xffffff;
  }
  return h;
}
