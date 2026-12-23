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

import 'workload.dart';

double _measure(double Function() now, double ms, void Function() body) {
  final warm = now() + ms / 2;
  while (now() < warm) {
    body();
  }
  final samples = <double>[];
  final end = now() + ms;
  while (now() < end || samples.length < 5) {
    final t = now();
    body();
    samples.add((now() - t) * 1000);
  }
  samples.sort();
  return samples[samples.length ~/ 2];
}

/// Prints label, cards, cold load+render, load, mount, update, resize (µs), nodes, checksum.
void runCraftBench(
  String label,
  double Function() now,
  void Function(String) emit, {
  double ms = 500,
}) {
  final blobs = encodeTemplates();
  for (final count in [5, 50]) {
    final t0 = now();
    final s = CraftSession(blobs, count)..render();
    final cold = (now() - t0) * 1000;
    final nodes = s.patch.nodes;
    final sum = checksum(s);
    s
      ..update()
      ..resize();
    final sum2 = checksum(s);
    s.resize();
    final load = _measure(now, ms, () => CraftSession(blobs, 0));
    final mount = _measure(now, ms, () => CraftSession(blobs, count).render());
    final update = _measure(now, ms, s.update);
    final resize = _measure(now, ms, s.resize);
    final t = [
      cold,
      load,
      mount,
      update,
      resize,
    ].map((x) => x.toStringAsFixed(0)).join(',');
    emit('$label,$count,$t,$nodes,$sum/$sum2');
  }
}
