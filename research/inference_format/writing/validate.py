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

"""Checks A2UI messages against the v1.0 schemas: validate.py FOLDER/messages.json...

The app's own functions are added to the foundation catalog, as an app would.
"""

import json
from pathlib import Path
import sys

from jsonschema import Draft202012Validator
from referencing import Registry, Resource

ROOT = Path(__file__).resolve().parents[3]
SCHEMAS = ROOT / "specification/v1_0/json"
CATALOG = json.loads((ROOT / "catalogs/foundation/v0_1/catalog.json").read_text())
MORE = json.loads((Path(__file__).parent / "more_functions.json").read_text())


def own_function(name: str) -> dict:
    """An app function that takes any arguments. `send(name)` calls one too."""
    return {
        "type": "object",
        "properties": {"@call": {"const": name}, "args": {"type": "object"}},
        "required": ["@call"],
        "returnType": "any",
        "allowedCallers": "rendererOrAgent",
    }


def validator(names: set[str]) -> Draft202012Validator:
    catalog = json.loads(json.dumps(CATALOG))
    for name in sorted(names - set(catalog["functions"])):
        catalog["functions"][name] = MORE.get(name) or own_function(name)
        catalog["$defs"]["anyFunction"]["oneOf"].append({"$ref": f"#/functions/{name}"})
    catalog["$id"] = "https://a2ui.org/specification/v1_0/catalog.json"
    schemas = [json.loads(p.read_text()) for p in SCHEMAS.glob("*.json")]
    registry = Registry().with_resources(
        (s["$id"], Resource.from_contents(s)) for s in [*schemas, catalog]
    )
    envelope = next(s for s in schemas if s["$id"].endswith("/agent_to_renderer.json"))
    return Draft202012Validator(envelope, registry=registry)


def calls(value: object) -> set[str]:
    """The names of all functions in a message."""
    if isinstance(value, list):
        return set().union(*map(calls, value))
    if isinstance(value, dict):
        own = {value["@call"]} if isinstance(value.get("@call"), str) else set()
        return own.union(*map(calls, value.values()))
    return set()


def main() -> None:
    for path in sys.argv[1:]:
        screens = json.loads(Path(path).read_text())
        total, wrong = 0, {}
        for name, messages in screens.items():
            check = validator({c for c in calls(messages) if not c.startswith("@")})
            for message in messages:
                total += 1
                error = next(check.iter_errors(message), None)
                if error and name not in wrong:
                    while error.context:
                        error = max(error.context, key=lambda e: len(e.absolute_path))
                    wrong[name] = f"{list(error.absolute_path)}: {error.message[:160]}"
        print(f"{path}: {total} messages, {len(wrong)} screens with a wrong one")
        for name, why in wrong.items():
            print(f"  {name}: {why}")


if __name__ == "__main__":
    main()
