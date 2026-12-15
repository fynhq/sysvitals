#!/usr/bin/env python3
"""Point a packaged NSH runner's data/log directories at SysVitals' own roots.

`nsh package` writes `app.json` (Windows: `<out>/nsh/app.json`; macOS:
`<out>/SysVitalsPanel.app/Contents/Resources/nsh/app.json`) from nsh.json,
whose `dataDir` / `logDir` are one static value per app. SysVitals keeps its
data under different platform roots, so the packaging jobs patch the generated
app.json per platform instead of letting NSH create a second directory tree.
"""

import json
import sys

TARGETS = {
    "windows": {
        "dataDir": "${homeDir}/AppData/Roaming/SysVitals/data",
        "logDir": "${homeDir}/AppData/Roaming/SysVitals/data/logs",
    },
    "macos": {
        "dataDir": "${homeDir}/Library/Application Support/SysVitals",
        "logDir": "${homeDir}/Library/Application Support/SysVitals/logs",
    },
}


def main() -> int:
    if len(sys.argv) != 3 or sys.argv[2] not in TARGETS:
        print(f"usage: {sys.argv[0]} <app.json> <windows|macos>", file=sys.stderr)
        return 2
    path, platform = sys.argv[1], sys.argv[2]
    with open(path, encoding="utf-8") as f:
        info = json.load(f)
    if not isinstance(info, dict):
        print(f"{path}: expected a JSON object", file=sys.stderr)
        return 1
    info.update(TARGETS[platform])
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(info, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(f"patched {path} for {platform}: dataDir={info['dataDir']} logDir={info['logDir']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
