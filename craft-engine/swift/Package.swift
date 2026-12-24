// swift-tools-version: 6.0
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

import PackageDescription

// The Rust library and the generated `CraftEngine` are in build/, which a script makes: see
// README.md. Apple's platforms get the library as an XCFramework, with a version for each. Linux
// gets the one for this computer, which is enough for the tests.
#if os(macOS)
  let library = Target.binaryTarget(name: "craftFFI", path: "build/craftFFI.xcframework")
  let linkerSettings: [LinkerSetting] = []
#else
  let library = Target.systemLibrary(name: "craftFFI", path: "build/craftFFI")
  let linkerSettings: [LinkerSetting] = [
    .unsafeFlags(["-L\(Context.packageDirectory)/build/lib"]),
    .linkedLibrary("craft_uniffi"),
  ]
#endif

let package = Package(
  name: "CraftUI",
  platforms: [.iOS(.v17), .macOS(.v14), .watchOS(.v10), .tvOS(.v17), .visionOS(.v1)],
  products: [.library(name: "CraftUI", targets: ["CraftUI", "CraftEngine"])],
  targets: [
    library,
    .target(
      name: "CraftEngine",
      dependencies: ["craftFFI"],
      path: "build/CraftEngine",
      linkerSettings: linkerSettings
    ),
    .target(name: "CraftUI", dependencies: ["CraftEngine"]),
    .testTarget(name: "CraftUITests", dependencies: ["CraftUI", "CraftEngine"]),
  ]
)
