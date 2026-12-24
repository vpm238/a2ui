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

// The Dart side of craft.h. JSON goes in and out as Dart objects.

import 'dart:convert';
import 'dart:ffi';
import 'dart:io' show Platform;
import 'dart:math' show max;
import 'dart:typed_data';

import 'package:ffi/ffi.dart';
import 'package:flutter/foundation.dart' show ChangeNotifier;

/// What the engine says when a call fails.
class CraftException implements Exception {
  const CraftException(this.message);

  final String message;

  @override
  String toString() => 'CraftException: $message';
}

/// The registered building blocks, templates and functions.
///
/// It notifies its listeners when any of these changes. Call [dispose] when
/// done. Surfaces opened from it keep working.
class CraftEngine with ChangeNotifier implements Finalizable {
  /// Loads the library at [libraryPath], or the platform's usual one.
  ///
  /// [limits] changes how much a template may do, such as
  /// `{'maxSteps': 50000}`.
  CraftEngine({String? libraryPath, Map<String, int>? limits})
    : this._(_Library.load(libraryPath), limits);

  CraftEngine._(this._library, Map<String, int>? limits)
    : _pointer = _library.engineNew() {
    _library.engineFinalizer.attach(this, _pointer.cast(), detach: this);
    if (limits != null) {
      _library.call(
        (arena) => _library.setLimits(_live, arena.json(limits), arena.length),
      );
    }
  }

  final _Library _library;
  final Pointer<_Engine> _pointer;
  final _callbacks = _Callbacks();
  bool _disposed = false;

  bool get isDisposed => _disposed;

  Pointer<_Engine> get _live =>
      _disposed ? throw StateError('The engine is disposed') : _pointer;

  void _register(Pointer<_Result> Function(_Input input) body) {
    _library.call(body);
    notifyListeners();
  }

  /// Declares the app's building blocks: a map from each name to its metadata.
  void setBuildingBlocks(String library, Map<String, Object?> blocks) =>
      _register(
        (arena) => _library.setBuildingBlocks(
          _live,
          arena.text(library),
          arena.length,
          arena.json(blocks),
          arena.length,
        ),
      );

  /// Lets the templates of a library use everything, also when the library is
  /// replaced.
  ///
  /// For templates that your own team writes. A library that is neither trusted
  /// nor limited may use nothing, not even building blocks.
  void trustLibrary(String library) => _register(
    (arena) =>
        _library.trustLibrary(_live, arena.text(library), arena.length),
  );

  /// Limits what the templates of a library may use, for templates that you
  /// don't trust.
  ///
  /// They may use nothing that is not listed, except what another component
  /// passes them as an argument: the keys of `data` they may read, the events
  /// they may send, and the libraries they may import.
  void limitLibrary(
    String library, {
    Set<String> data = const {},
    Set<String> events = const {},
    Set<String> imports = const {},
  }) => _register(
    (arena) => _library.limitLibrary(
      _live,
      arena.text(library),
      arena.length,
      arena.json({
        'data': data.toList(),
        'events': events.toList(),
        'imports': imports.toList(),
      }),
      arena.length,
    ),
  );

  /// Registers the source of a template library.
  void addSource(String library, String source) => _register(
    (arena) => _library.addSource(
      _live,
      arena.text(library),
      arena.length,
      arena.text(source),
      arena.length,
    ),
  );

  /// Registers a template library that [compile] made. It loads faster.
  void addCompiled(String library, Uint8List blob) => _register(
    (arena) => _library.addCompiled(
      _live,
      arena.text(library),
      arena.length,
      arena.bytes(blob),
      arena.length,
    ),
  );

  /// Compiles the source of a template library.
  Uint8List compile(String source) => _library.call(
    (arena) => _library.compile(arena.text(source), arena.length),
  );

  /// Registers [function], which templates call as `library::name`.
  ///
  /// [parameters] gives the type of each parameter: `number`, `string`,
  /// `boolean`, `list` or `any`. If [function] throws, the template shows an
  /// error. It runs in the middle of a render, so it can't use the engine.
  void setFunction(
    String library,
    String name,
    Map<String, String> parameters,
    Object? Function(Map<String, Object?> arguments) function,
  ) {
    final callback = _nativeFunction(_library, function);
    _callbacks.all.add(callback);
    _register(
      (arena) => _library.setFunction(
        _live,
        arena.text(library),
        arena.length,
        arena.text(name),
        arena.length,
        arena.json(parameters),
        arena.length,
        callback.nativeFunction,
        0,
      ),
    );
  }

  /// Opens a surface that shows [widget] of [library].
  ///
  /// It uses what the engine has now, until [CraftSurface.reload].
  CraftSurface open(String library, String widget) =>
      CraftSurface._(this, library, widget);

  /// Frees the engine.
  @override
  // Calling it twice does nothing, so the second time skips super.dispose.
  void dispose() {
    if (_disposed) return;
    _checkNotRunning();
    _disposed = true;
    _library.engineFinalizer.detach(this);
    _library.engineFree(_pointer);
    _callbacks.release();
    super.dispose();
  }
}

/// One template on screen. `docs/patch-format.md` describes the patches.
class CraftSurface implements Finalizable {
  CraftSurface._(CraftEngine engine, String library, String widget)
    : _library = engine._library,
      _callbacks = engine._callbacks,
      _pointer = using((arena) {
        final input = _Input(arena);
        return engine._library.surfaceOpen(
          engine._live,
          input.text(library),
          input.length,
          input.text(widget),
          input.length,
        );
      }) {
    if (_pointer == nullptr) {
      throw const CraftException('The surface could not be opened');
    }
    _callbacks.users++;
    _library.surfaceFinalizer.attach(this, _pointer.cast(), detach: this);
  }

  final _Library _library;
  _Callbacks _callbacks;
  final Pointer<_Surface> _pointer;
  bool _disposed = false;

  Pointer<_Surface> get _live =>
      _disposed ? throw StateError('The surface is disposed') : _pointer;

  /// Sets the template's arguments.
  ///
  /// `{'$onHost': 'id'}` as an argument stands for a handler of the app's, and
  /// `{'$hostWidget': 'id'}` for one of its widgets.
  void setArguments(Map<String, Object?> arguments) => _library.call(
    (arena) =>
        _library.setArguments(_live, arena.json(arguments), arena.length),
  );

  /// Sets what `data.…` reads in the template.
  void setData(Object? data) => _library.call(
    (arena) => _library.setData(_live, arena.json(data), arena.length),
  );

  /// Sets the size and platform. Returns whether to [render] again.
  bool setMedia(
    double width,
    double height, {
    String platform = '',
    bool reducedMotion = false,
  }) => _library.callJson(
    (arena) => _library.setMedia(
      _live,
      width,
      height,
      arena.text(platform),
      arena.length,
      reducedMotion ? 1 : 0,
    ),
  ) as bool;

  /// Renders, and returns the patch.
  Map<String, Object?> render() =>
      _library.callJson((_) => _library.render(_live)) as Map<String, Object?>;

  /// Runs a handler, and returns the reaction.
  Map<String, Object?> fire(
    int handler, [
    Map<String, Object?> arguments = const {},
  ]) => _library.callJson(
    (arena) =>
        _library.fire(_live, handler, arena.json(arguments), arena.length),
  ) as Map<String, Object?>;

  /// Makes a builder's view for one item, and returns the patch.
  ///
  /// [key] is a string or an integer, and [item] is as it was in the patch.
  Map<String, Object?> build(int builder, Object key, Object? item) =>
      _library.callJson(
        (arena) => _library.build(
          _live,
          builder,
          arena.json(key),
          arena.length,
          arena.json(item),
          arena.length,
        ),
      ) as Map<String, Object?>;

  /// Lets go of an item that is out of view, and returns the patch.
  Map<String, Object?> release(int builder, Object key) => _library.callJson(
    (arena) => _library.release(_live, builder, arena.json(key), arena.length),
  ) as Map<String, Object?>;

  /// Uses what [engine] has now.
  ///
  /// The local state of templates whose library was registered again starts
  /// over. That of others stays.
  void reload(CraftEngine engine) {
    _library.call((_) => _library.reload(_live, engine._live));
    final old = _callbacks;
    _callbacks = engine._callbacks;
    _callbacks.users++;
    old.release();
  }

  /// Frees the surface.
  void dispose() {
    if (_disposed) return;
    _checkNotRunning();
    _disposed = true;
    _library.surfaceFinalizer.detach(this);
    _library.surfaceFree(_pointer);
    _callbacks.release();
  }
}

/// The app's functions. The engine and its surfaces share them, and the last
/// one to go closes them.
class _Callbacks {
  final all = <NativeCallable<_HostFunction>>[];
  int users = 1;

  void release() {
    if (--users > 0) return;
    for (final callback in all) {
      callback.close();
    }
  }
}

/// Makes [function] callable from Rust.
///
/// This is outside the engine's class so that the callback, which lives until
/// it is closed, doesn't keep an engine that was never disposed alive.
NativeCallable<_HostFunction> _nativeFunction(
  _Library craft,
  Object? Function(Map<String, Object?> arguments) function,
) {
  Pointer<_Result> run(int context, Pointer<Uint8> input, int length) {
    var ok = 1;
    String output;
    _inHostFunction = true;
    try {
      final arguments = jsonDecode(utf8.decode(input.asTypedList(length)));
      output = jsonEncode(function(arguments as Map<String, Object?>));
    } catch (error) {
      // An exception can't cross into Rust, whatever it is.
      ok = 0;
      output = '$error';
    } finally {
      _inHostFunction = false;
    }
    return using((arena) {
      final input = _Input(arena);
      return craft.resultNew(ok, input.text(output), input.length);
    });
  }

  return NativeCallable<_HostFunction>.isolateLocal(run)
    ..keepIsolateAlive = false;
}

/// Copies input to native memory. C takes a pointer and then its length, and
/// Dart evaluates arguments in order, so [length] is that of the last pointer.
class _Input {
  _Input(this._arena);

  final Arena _arena;
  int length = 0;

  Pointer<Uint8> bytes(List<int> bytes) {
    length = bytes.length;
    final pointer = _arena<Uint8>(max(1, length));
    pointer.asTypedList(length).setAll(0, bytes);
    return pointer;
  }

  Pointer<Uint8> text(String text) => bytes(utf8.encode(text));

  Pointer<Uint8> json(Object? value) => text(jsonEncode(value));
}

/// Whether a function of the app's is running. The engine is then in the middle
/// of a render, and a second call into it would corrupt its memory.
bool _inHostFunction = false;

void _checkNotRunning() {
  if (_inHostFunction) {
    throw StateError('A Craft function called the engine that is running it');
  }
}

final class _Engine extends Opaque {}

final class _Surface extends Opaque {}

final class _Result extends Struct {
  @Uint32()
  external int ok;
  external Pointer<Uint8> data;
  @Size()
  external int length;
}

// Short names, so that the functions below fit on a line.
typedef _Eng = Pointer<_Engine>;
typedef _Srf = Pointer<_Surface>;
typedef _Res = Pointer<_Result>;
typedef _Txt = Pointer<Uint8>;

typedef _HostFunction = Pointer<_Result> Function(
  UintPtr context,
  Pointer<Uint8> input,
  Size size,
);

/// The functions of craft.h.
class _Library {
  _Library(this._library);

  /// The library at [path]. It stays loaded, and so do its finalizers, which
  /// only run while something refers to them.
  factory _Library.load(String? path) => _loaded[path] ??= _Library(
    path == null ? _open() : DynamicLibrary.open(path),
  );

  static final _loaded = <String?, _Library>{};

  static DynamicLibrary _open() {
    // An iOS app can't ship a loose library, so there it is linked in.
    if (Platform.isIOS) return DynamicLibrary.process();
    if (Platform.isMacOS) return DynamicLibrary.open('libcraft.dylib');
    if (Platform.isWindows) return DynamicLibrary.open('craft.dll');
    return DynamicLibrary.open('libcraft.so');
  }

  final DynamicLibrary _library;

  /// Makes a call that gives a result, and frees and unpacks that.
  Uint8List call(Pointer<_Result> Function(_Input input) body) {
    _checkNotRunning();
    return using((arena) {
      final pointer = arena.using(body(_Input(arena)), resultFree);
      final result = pointer.ref;
      final bytes = Uint8List.fromList(result.data.asTypedList(result.length));
      if (result.ok == 0) throw CraftException(utf8.decode(bytes));
      return bytes;
    });
  }

  Object? callJson(Pointer<_Result> Function(_Input input) body) =>
      jsonDecode(utf8.decode(call(body)));

  late final resultNew = _library
      .lookupFunction<
        _Res Function(Uint32, _Txt, Size),
        _Res Function(int, _Txt, int)
      >('craft_result_new');

  late final resultFree = _library
      .lookupFunction<Void Function(_Res), void Function(_Res)>(
        'craft_result_free',
      );

  late final engineNew = _library
      .lookupFunction<_Eng Function(), _Eng Function()>('craft_engine_new');

  late final engineFree = _library
      .lookupFunction<Void Function(_Eng), void Function(_Eng)>(
        'craft_engine_free',
      );

  late final setLimits = _library
      .lookupFunction<
        _Res Function(_Eng, _Txt, Size),
        _Res Function(_Eng, _Txt, int)
      >('craft_engine_set_limits');

  late final setBuildingBlocks = _library
      .lookupFunction<
        _Res Function(_Eng, _Txt, Size, _Txt, Size),
        _Res Function(_Eng, _Txt, int, _Txt, int)
      >('craft_engine_set_building_blocks');

  late final trustLibrary = _library
      .lookupFunction<
        _Res Function(_Eng, _Txt, Size),
        _Res Function(_Eng, _Txt, int)
      >('craft_engine_trust_library');

  late final limitLibrary = _library
      .lookupFunction<
        _Res Function(_Eng, _Txt, Size, _Txt, Size),
        _Res Function(_Eng, _Txt, int, _Txt, int)
      >('craft_engine_limit_library');

  late final addSource = _library
      .lookupFunction<
        _Res Function(_Eng, _Txt, Size, _Txt, Size),
        _Res Function(_Eng, _Txt, int, _Txt, int)
      >('craft_engine_add_source');

  late final addCompiled = _library
      .lookupFunction<
        _Res Function(_Eng, _Txt, Size, _Txt, Size),
        _Res Function(_Eng, _Txt, int, _Txt, int)
      >('craft_engine_add_compiled');

  late final setFunction = _library
      .lookupFunction<
        _Res Function(
          _Eng,
          _Txt,
          Size,
          _Txt,
          Size,
          _Txt,
          Size,
          Pointer<NativeFunction<_HostFunction>>,
          UintPtr,
        ),
        _Res Function(
          _Eng,
          _Txt,
          int,
          _Txt,
          int,
          _Txt,
          int,
          Pointer<NativeFunction<_HostFunction>>,
          int,
        )
      >('craft_engine_set_function');

  late final compile = _library
      .lookupFunction<_Res Function(_Txt, Size), _Res Function(_Txt, int)>(
        'craft_compile',
      );

  late final surfaceOpen = _library
      .lookupFunction<
        _Srf Function(_Eng, _Txt, Size, _Txt, Size),
        _Srf Function(_Eng, _Txt, int, _Txt, int)
      >('craft_surface_open');

  late final surfaceFree = _library
      .lookupFunction<Void Function(_Srf), void Function(_Srf)>(
        'craft_surface_free',
      );

  late final setArguments = _library
      .lookupFunction<
        _Res Function(_Srf, _Txt, Size),
        _Res Function(_Srf, _Txt, int)
      >('craft_surface_set_arguments');

  late final setData = _library
      .lookupFunction<
        _Res Function(_Srf, _Txt, Size),
        _Res Function(_Srf, _Txt, int)
      >('craft_surface_set_data');

  late final setMedia = _library
      .lookupFunction<
        _Res Function(_Srf, Double, Double, _Txt, Size, Uint32),
        _Res Function(_Srf, double, double, _Txt, int, int)
      >('craft_surface_set_media');

  late final reload = _library
      .lookupFunction<_Res Function(_Srf, _Eng), _Res Function(_Srf, _Eng)>(
        'craft_surface_reload',
      );

  late final render = _library
      .lookupFunction<_Res Function(_Srf), _Res Function(_Srf)>(
        'craft_surface_render',
      );

  late final fire = _library
      .lookupFunction<
        _Res Function(_Srf, Uint32, _Txt, Size),
        _Res Function(_Srf, int, _Txt, int)
      >('craft_surface_fire');

  late final build = _library
      .lookupFunction<
        _Res Function(_Srf, Uint32, _Txt, Size, _Txt, Size),
        _Res Function(_Srf, int, _Txt, int, _Txt, int)
      >('craft_surface_build');

  late final release = _library
      .lookupFunction<
        _Res Function(_Srf, Uint32, _Txt, Size),
        _Res Function(_Srf, int, _Txt, int)
      >('craft_surface_release');

  /// These free what is garbage collected without a dispose.
  late final engineFinalizer = NativeFinalizer(
    _library.lookup('craft_engine_free'),
  );
  late final surfaceFinalizer = NativeFinalizer(
    _library.lookup('craft_surface_free'),
  );
}
