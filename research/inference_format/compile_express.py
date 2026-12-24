# Copyright 2024 Google LLC
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     https://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Compiles Express screens to A2UI: compile_express.py FOLDER... writes NAME.json beside NAME.a2ui.

A screen is an `<a2ui>` block and, where it needs code, a `<script>` block after it.
"""

import json
from pathlib import Path
import re
import sys

from a2ui.core import Catalog
from a2ui.inference_formats import to_message_dicts
from a2ui.inference_formats.express import ExpressCompiler

ROOT = Path(__file__).resolve().parents[2]
CATALOG = json.loads((ROOT / "catalogs/foundation/v0_1/catalog.json").read_text())
ADDED = json.loads((Path(__file__).parent / "prototype/components.json").read_text())


def compile_screen(source: str, compiler: ExpressCompiler) -> dict:
    """Returns the messages, the script and any error."""
    # A script inside the block belongs to the HTML of a Frame.
    screen, end, rest = source.partition("</a2ui>")
    script = re.search(r"<script>(.*?)</script>", rest, re.S)
    screen += end
    result = {"script": script.group(1) if script else None}
    try:
        result["messages"] = to_message_dicts(
            compiler.compile(screen, surface_id="screen")
        )
    except Exception as error:  # The writing test counts any failure.
        result["error"] = f"{type(error).__name__}: {error}"
    return result


def main() -> None:
    more = json.loads(
        (Path(__file__).parent / "writing/more_functions.json").read_text()
    )
    for folder in sys.argv[1:]:
        # Folders named "more_..." test Express with a larger catalog, and without code.
        added = more if Path(folder).name.startswith("more_") else {}
        catalog = json.loads(json.dumps(CATALOG))
        catalog["functions"] |= added
        catalog["$defs"]["anyFunction"]["oneOf"] += [
            {"$ref": f"#/functions/{n}"} for n in added
        ]
        # The prototype's app adds three components: prototype/components.json.
        catalog["components"] |= ADDED["components"]
        catalog["$defs"]["anyComponent"]["oneOf"] += [
            {"$ref": f"#/components/{n}"} for n in ADDED["components"]
        ]
        compiler = ExpressCompiler([Catalog.from_json(catalog)])
        for path in sorted(Path(folder).glob("*.a2ui")):
            result = compile_screen(path.read_text(), compiler)
            path.with_suffix(".json").write_text(json.dumps(result, indent=1) + "\n")
            if "error" in result:
                print(f"{path}: {result['error'][:300]}")


if __name__ == "__main__":
    main()
