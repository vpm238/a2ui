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

// Scenario driver, Dart port of ../js/bench.mjs.
import 'dart:typed_data';

import 'engine.dart';

double _measure(double Function() now, double ms, void Function() body) {
  final warm = now() + ms / 2;
  while (now() < warm) {
    body();
  }
  final samples = <double>[];
  final end = now() + ms;
  while (now() < end) {
    final t = now();
    body();
    samples.add((now() - t) * 1000);
  }
  samples.sort();
  return samples[samples.length ~/ 2];
}

void runBench(
  String label,
  Uint8List template,
  Uint8List Function(String) dataFor,
  double Function() now,
  void Function(String) emit, {
  double ms = 600,
}) {
  for (final size in ['small', 'large']) {
    final data = dataFor(size);
    final t0 = now();
    final e = CraftEngine(template, data);
    e.render();
    final first = (now() - t0) * 1000;
    final hashes = [e.hash()], ops = [e.cmd.count];
    void record() {
      e.render();
      hashes.add(e.hash());
      ops.add(e.cmd.count);
    }

    e.setItem(3, 'likes', 999);
    record();
    e.setMedia(840, 1200, 'tablet', 2, true);
    record();

    final decode = _measure(now, ms, () => CraftEngine(template, data));
    e.setMedia(390, 844, 'phone', 3, false);
    final mount = _measure(now, ms, () {
      e.reset();
      e.render();
    });
    var k = 0;
    final update = _measure(now, ms, () {
      e.setItem(3, 'likes', k++);
      e.render();
    });
    var wide = false;
    final resize = _measure(now, ms, () {
      wide = !wide;
      if (wide) {
        e.setMedia(840, 1200, 'tablet', 2, true);
      } else {
        e.setMedia(390, 844, 'phone', 3, false);
      }
      e.render();
    });
    final times = [
      first,
      decode,
      mount,
      update,
      resize,
    ].map((x) => x.toStringAsFixed(1));
    emit(
      '$label,$size,${times.join(',')},${ops.join('/')},'
      '${hashes.map((h) => h.toRadixString(16)).join('/')}',
    );
  }
}
