"""Guard: every TargetFilter field in every .data_champion file must be a valid TFM2 enum variant.

    python -I tools/kit/check_target_enums.py
    python -I tools/kit/check_target_enums.py <file>...

TFM2 0.8.0 rejects unknown target variants (e.g. `Tower`) when loading `.data_champion` JSON, dropping the entire
champion (and any add-on override). Checking every champion file in CI catches typos before they reach the game.
"""
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SKIP_DIRS = {"target", "vendor", "dist", ".git", "node_modules", "__pycache__"}
TARGET_KEYS = {"applied_target", "casting_target", "target", "target_filter"}
VALID_TARGETS = {
    "Ally",
    "AllyChampion",
    "AllyChampionInCC",
    "AllyNotSelf",
    "AllyOnlySelf",
    "Enemy",
    "EnemyWithoutTower",
    "EnemyChampion",
    "EnemyChampionInCC",
    "EnemyChampionRecentlyAttacked",
    "Both",
    "BothWithoutTower",
    "BothChampion",
    "None",
}


def walk(node, path, bad):
    if isinstance(node, dict):
        for k, v in node.items():
            if k in TARGET_KEYS and isinstance(v, str):
                if v not in VALID_TARGETS:
                    bad.append((f"{path}.{k}", v))
            elif isinstance(v, (dict, list)):
                walk(v, f"{path}.{k}", bad)
    elif isinstance(node, list):
        for i, v in enumerate(node):
            if isinstance(v, (dict, list)):
                walk(v, f"{path}[{i}]", bad)


def iter_files(args):
    if args:
        return args
    out = []
    for cur, dirs, files in os.walk(ROOT):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        for name in sorted(files):
            if name.endswith(".data_champion"):
                out.append(os.path.join(cur, name))
    return out


def main():
    files = iter_files(sys.argv[1:])
    failures = []
    for path in files:
        with open(path, encoding="utf-8-sig") as f:
            data = json.load(f)
        bad = []
        walk(data, "", bad)
        if bad:
            rel = os.path.relpath(path, ROOT)
            for field_path, value in bad:
                failures.append(f"{rel}{field_path}: unknown target variant {value!r}")
    if failures:
        for line in failures:
            print(line, file=sys.stderr)
        sys.exit(f"{len(failures)} invalid target variant(s) across {len(files)} .data_champion files")
    print(f"ok: {len(files)} .data_champion files use valid target enum variants")


if __name__ == "__main__":
    main()
