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

import 'dart:js_interop';
import 'dart:typed_data';

import '../engines/dart/bench.dart';

@JS('craftNow')
external double _now();
@JS('craftPrint')
external void _print(String line);
@JS('craftLabel')
external String get _label;
@JS('craftFixture')
external JSArrayBuffer _fixture(String name);

Uint8List _load(String name) =>
    Uint8List.fromList(_fixture(name).toDart.asUint8List());

void main() => runBench(
  _label,
  _load('template'),
  (n) => _load('data_$n'),
  () => _now(),
  (l) => _print(l),
);
