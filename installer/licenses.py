"""ソフトに入る部品の使用許諾を集めて、crates/gd-app/src/licenses.json を作る。

使い方：python3 installer/licenses.py
部品（Cargo.lock）を変えたら、もう一度動かす。忘れると、検査 `licenses` が知らせる。
"""
import glob
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXTRA = os.path.join(ROOT, "installer", "licenses")
OUT = os.path.join(ROOT, "crates", "gd-app", "src", "licenses.json")

# 選べる時に、先に選ぶ順
ORDER = ["MIT", "Zlib", "ISC", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "0BSD", "Unicode-3.0", "Apache-2.0", "MIT-0", "Unlicense", "CC0-1.0", "OFL-1.1", "Ubuntu-font-1.0"]
# 許諾の文の見分け方
MARKS = {
    "MIT": "permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated",
    "Zlib": "altered source versions must be plainly marked",
    "ISC": "permission to use, copy, modify, and/or distribute this software",
    "BSD-2-Clause": "redistributions in binary form must reproduce",
    "BSD-3-Clause": "redistributions in binary form must reproduce",
    "BSL-1.0": "boost software license",
    "Unicode-3.0": "unicode license v3",
    "Apache-2.0": "apache license version 2.0",
    "Unlicense": "free and unencumbered software released into the public domain",
    "CC0-1.0": "cc0 1.0 universal",
    "OFL-1.1": "sil open font license version 1.1",
    "Ubuntu-font-1.0": "ubuntu font licence version 1.0",
}


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = [x.rstrip() for x in f.read().lstrip("\ufeff").replace("\r\n", "\n").replace("\f", "").split("\n")]
    return "\n".join(lines).strip("\n")


def extra(name):
    return read(os.path.join(EXTRA, name + ".txt"))


def kinds(text):
    flat = re.sub(r"[\s*]+", " ", text).lower()
    return {k for k, m in MARKS.items() if m in re.sub(r'["\u201c\u201d]|,(?= version)|- (?=version)', "", flat) or m in flat}


def choices(expr):
    """「AかつB」の並びごとに、選べる物の組を返す。"""
    parts = [p.strip(" ()") for p in re.split(r"\bAND\b", expr)]
    return [[x.strip(" ()") for x in re.split(r"\bOR\b|/", p)] for p in parts]


def lock_mark():
    """Cargo.lockの、外の部品の名前と版から作る印。検査と同じ計算にする。"""
    with open(os.path.join(ROOT, "Cargo.lock"), encoding="utf-8") as f:
        blocks = f.read().split("[[package]]")[1:]
    names = []
    for b in blocks:
        if "\nsource = " in b:
            get = lambda k: re.search(rf'^{k} = "(.*)"$', b, re.M)[1]
            names.append(f"{get('name')} {get('version')}\n")
    h = 0xCBF29CE484222325
    for c in "".join(sorted(names)).encode():
        h = ((h ^ c) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def main():
    cargo = lambda *a: subprocess.run(["cargo", *a, "--locked"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    target = "x86_64-pc-windows-msvc"
    tree = cargo("tree", "-p", "gd-app", "--target", target, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
    used = {tuple(x.split()[:2]) for x in tree.splitlines() if x.strip()}
    meta = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
    texts, parts, bad = [], [], []

    def add(name, version, license, home, found):
        ids = []
        for t in found:
            if t not in texts:
                texts.append(t)
            i = texts.index(t)
            if i not in ids:
                ids.append(i)
        parts.append({"name": name, "version": version, "license": license, "home": home, "texts": ids})

    std = subprocess.run(["rustc", "--version"], check=True, capture_output=True, text=True).stdout.split()[1]
    add("Rust 標準ライブラリ", std, "MIT", "https://www.rust-lang.org", [extra("rust-std")])
    for p in sorted(meta["packages"], key=lambda p: (p["name"].lower(), p["version"])):
        if not p["source"] or (p["name"], "v" + p["version"]) not in used:
            continue
        name, at = p["name"], os.path.dirname(p["manifest_path"])
        files = [f for f in sorted(glob.glob(at + "/*") + glob.glob(at + "/LICENSES/*")) if os.path.isfile(f) and re.match(r"(?i).*(licen[sc]e|copying|copyright|notice|ofl|ufl)|(mit|apache.*|bsd.*|zlib.*)(\.txt|\.md)$", os.path.basename(f))]
        found = {f: read(f) for f in files if not f.endswith((".rs", ".html")) and "GPL" not in os.path.basename(f)}
        if re.match(r"e(gui|frame|color|math|paint)", name):
            found["egui"] = extra("egui")
        if name == "epaint_default_fonts":
            found.update({f: read(f) for f in sorted(glob.glob(at + "/fonts/*.txt"))})
        if name.startswith("accesskit"):
            found["accesskit"] = extra("accesskit")
        if name == "clipboard-win":
            found["boost"] = extra("boost")
        picked, take = [], []
        for one in choices(p["license"] or ""):
            have = [k for k in ORDER if k in one and any(k in kinds(t) for t in found.values())]
            # 文が付いていない時は、著作権の行を求めないApache-2.0を選ぶ
            pick = have[0] if have else "Apache-2.0" if "Apache-2.0" in one else None
            if pick is None:
                bad.append(f"{name} {p['version']}：{p['license']}（文が見つからない）")
                continue
            picked.append(pick)
            take += [t for t in found.values() if pick in kinds(t)] or [extra("apache")]
        # 著作権の一覧と、断り書きも付ける
        take += [t for t in found.values() if not kinds(t)]
        if name == "epaint_default_fonts":
            take += found.values()
        if name.startswith("accesskit"):
            picked.append("BSD-3-Clause")
            take.append(extra("accesskit-chromium"))
        add(name, p["version"], " と ".join(dict.fromkeys(picked)), p["repository"] or p["homepage"] or f"https://crates.io/crates/{name}", take)
    if bad:
        sys.exit("許諾の文を決められない部品があります。installer/licenses に文を足してください。\n" + "\n".join(bad))
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump({"lock": lock_mark(), "parts": parts, "texts": texts}, f, ensure_ascii=False, indent=1)
        f.write("\n")
    print(f"{len(parts)}個の部品、{len(texts)}個の文、{os.path.getsize(OUT) // 1024}KB")


main()
