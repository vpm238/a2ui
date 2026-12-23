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

import Foundation

func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }

func measure(_ ms: Double, _ body: () -> Void) -> Double {
  let warm = now() + ms / 2
  while now() < warm { body() }
  var samples: [Double] = []
  let end = now() + ms
  while now() < end {
    let t = now()
    body()
    samples.append((now() - t) * 1000)
  }
  samples.sort()
  return samples[samples.count / 2]
}

func load(_ name: String) -> [UInt8] { [UInt8](FileManager.default.contents(atPath: "\(CommandLine.arguments[1])/\(name).bin")!) }

let template = load("template")
for size in ["small", "large"] {
  let data = load("data_\(size)")
  let t0 = now()
  let e = CraftEngine(template: template, data: data)
  e.render()
  var times = [(now() - t0) * 1000]
  var ops = [e.cmd.count], hashes = [e.hash()]
  e.setItem(3, "likes", .int(999))
  e.render()
  ops.append(e.cmd.count); hashes.append(e.hash())
  e.setMedia(840, 1200, "tablet", 2, true)
  e.render()
  ops.append(e.cmd.count); hashes.append(e.hash())
  times.append(measure(600) { _ = CraftEngine(template: template, data: data) })
  e.setMedia(390, 844, "phone", 3, false)
  times.append(measure(600) { e.reset(); e.render() })
  var k = 0
  times.append(measure(600) { e.setItem(3, "likes", .int(k)); k += 1; e.render() })
  var wide = false
  times.append(measure(600) {
    wide.toggle()
    if wide { e.setMedia(840, 1200, "tablet", 2, true) } else { e.setMedia(390, 844, "phone", 3, false) }
    e.render()
  })
  print("swift,\(size),\(times.map { String(format: "%.1f", $0) }.joined(separator: ",")),"
    + "\(ops.map(String.init).joined(separator: "/")),\(hashes.map { String($0, radix: 16) }.joined(separator: "/"))")
}
