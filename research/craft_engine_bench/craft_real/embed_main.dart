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

// The surface a SwiftUI or Compose host would call. No event loop, no I/O.
import 'dart:ffi';
import 'dart:typed_data';

import 'workload.dart';

late CraftSession _session;
late Map<String, Uint8List> _blobs;

@pragma('vm:entry-point', 'call')
void prepare() => _blobs = encodeTemplates();

@pragma('vm:entry-point', 'call')
void open(int count) => _session = CraftSession(_blobs, count);

int _ping(int x) => x;
int _render() => _session.render();
int _update() => _session.update();
int _resize() => _session.resize();

/// Copies the last patch into host memory.
int _copy(Pointer<Uint8> out, int capacity) {
  final n = _session.patch.length;
  if (n <= capacity) out.asTypedList(n).setRange(0, n, _session.patch.bytes);
  return n;
}

/// Direct function pointers: the host calls these without name lookup or handles.
@pragma('vm:entry-point', 'call')
int entry(int which) => switch (which) {
  0 => Pointer.fromFunction<Int64 Function(Int64)>(_ping, -1).address,
  1 => Pointer.fromFunction<Int64 Function()>(_render, -1).address,
  2 => Pointer.fromFunction<Int64 Function()>(_update, -1).address,
  3 => Pointer.fromFunction<Int64 Function()>(_resize, -1).address,
  _ => Pointer.fromFunction<Int64 Function(Pointer<Uint8>, Int64)>(
    _copy,
    -1,
  ).address,
};

void main() {}
