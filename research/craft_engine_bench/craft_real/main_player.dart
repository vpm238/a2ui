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

import 'workload.dart';

/// The engine as production would ship it: binary libraries in, no text parser.
@JS('craftBlob')
external JSUint8Array _blob(String name);
@JS('craftPrint')
external void _print(String line);

void main() {
  final blobs = <String, Uint8List>{
    for (final n in ['ui', 'travel', 'feed']) n: _blob(n).toDart,
  };
  _print('${CraftSession(blobs, 5).render()}');
}
