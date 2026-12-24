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

import Testing

// These are internal: they are how the package's own building blocks read their props.
@testable import CraftUI

struct PropValuesTests {
  @Test func readsSizes() {
    #expect(Extent(.string("fill")) == .fill)
    #expect(Extent(.string("hug")) == .hug)
    #expect(Extent(.int(12)) == .fixed(12))
    #expect(Extent(.int(-1)) == nil)
    #expect(Extent(nil) == nil)
  }

  @Test func readsInsets() {
    #expect(Insets(.int(4))?.start == 4)
    let badge = Insets(.list([.int(2), .int(10)]))
    #expect(badge?.top == 2 && badge?.end == 10 && badge?.bottom == 2 && badge?.start == 10)
    let sides = Insets(.list([.int(1), .int(2), .int(3), .int(4)]))
    #expect(sides?.top == 1 && sides?.end == 2 && sides?.bottom == 3 && sides?.start == 4)
    #expect(Insets(.list([.int(1)])) == nil)
    #expect(Insets(.list([.int(1), .string("x")])) == nil)
  }

  @Test func readsColors() {
    let color = HexColor("#80FF0000")
    #expect(color?.red == 1 && color?.green == 0 && color?.alpha == 128.0 / 255)
    #expect(HexColor("#00FF00")?.alpha == 1)
    #expect(HexColor("red") == nil)
    #expect(HexColor("#+FF0000") == nil)
    #expect(HexColor("#123") == nil)
  }

  @Test func readsBorders() {
    let border = BorderLine(.object(["width": .int(1), "color": .string("#FFDADCE0")]))
    #expect(border?.width == 1 && border?.color != nil)
    #expect(BorderLine(.int(2))?.width == 2)
    #expect(BorderLine(.int(0)) == nil)
  }

  @Test func keysRowsByIdOrPosition() {
    func item(_ id: CraftValue) -> CraftValue { .object(["id": id]) }
    #expect(rowKeys([item(.string("a")), item(.int(7))]) == [.string("a"), .int(7)])
    #expect(rowKeys([item(.int(7)), item(.int(7))]) == [.int(0), .int(1)])
    #expect(rowKeys([item(.int(7)), .string("x")]) == [.int(0), .int(1)])
  }
}
