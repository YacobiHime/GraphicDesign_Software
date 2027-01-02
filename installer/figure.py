"""Webのゲームに入れる計算（figure.wasm）と、その許諾の一覧を作り直す。

使い方：python3 installer/figure.py
要る物：rustup target add wasm32-unknown-unknown

crates/gd-rig か crates/gd-figure を変えたら動かす。忘れると、検査 `figure` が知らせる。
"""
import glob
import json
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WEB = os.path.join(ROOT, "crates", "gd-export", "src", "web")

MIT = """MIT License

Copyright (c) 2027 The figure.js authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""


def mark():
    """計算の元になるファイルの印。検査と同じ計算にする。"""
    h = 0xCBF29CE484222325
    files = sorted(glob.glob(os.path.join(ROOT, "crates", "gd-rig", "src", "*.rs"))) + sorted(glob.glob(os.path.join(ROOT, "crates", "gd-figure", "src", "*.rs")))
    for f in files:
        with open(f, "rb") as x:
            for c in x.read().replace(b"\r", b""):
                h = ((h ^ c) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def main():
    target = "wasm32-unknown-unknown"
    # 作った人のパソコンのフォルダ名を、中に残さない
    home = os.environ.get("CARGO_HOME") or os.path.expanduser("~/.cargo")
    env = dict(os.environ, RUSTFLAGS=f"--remap-path-prefix={ROOT}=. --remap-path-prefix={home}=cargo")
    subprocess.run(["cargo", "build", "-q", "--locked", "--profile", "web", "-p", "gd-figure", "--target", target], cwd=ROOT, check=True, env=env)
    out = os.path.join(WEB, "figure.wasm")
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=ROOT, check=True, capture_output=True, text=True).stdout)
    shutil.copyfile(os.path.join(meta["target_directory"], target, "web", "gd_figure.wasm"), out)
    tree = subprocess.run(["cargo", "tree", "--locked", "-p", "gd-figure", "--target", target, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    names = {x.split()[0] for x in tree.splitlines() if x.strip() and not x.startswith("gd-")}
    with open(os.path.join(ROOT, "crates", "gd-app", "src", "licenses.json"), encoding="utf-8") as f:
        book = json.load(f)
    parts = [p for p in book["parts"] if p["name"] in names or p["name"] == "Rust 標準ライブラリ"]
    lost = names - {p["name"] for p in parts}
    if lost:
        sys.exit(f"許諾の一覧にない部品があります：{lost}。先に installer/licenses.py を動かしてください")
    other = [p["name"] for p in parts if not set(p["license"].split(" と ")) <= {"MIT", "Zlib", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unicode-3.0", "BSL-1.0"}]
    if other:
        sys.exit(f"MITと一緒に配れるか確かめる部品があります：{other}")
    text = ["figure.js、figure.d.ts、figure.wasm、LiveFigure.vue の使用条件", "", "絵と動き（parts.png、figure.json など）は、描いた人の物です。次の条件は掛かりません。", "", MIT, ""]
    text += ["", "=" * 70, "figure.wasm に入っている部品", "=" * 70]
    groups = {}
    for p in parts:
        groups.setdefault(tuple(p["texts"]), []).append(p)
    for ids, list_ in groups.items():
        text += ["", "-" * 70] + [f"{p['name']} {p['version']}（{p['license']}） {p['home']}" for p in list_] + ["-" * 70, ""]
        text += ["\n\n".join(book["texts"][i] for i in ids)]
    with open(os.path.join(WEB, "LICENSES.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(text).rstrip() + "\n")
    with open(os.path.join(WEB, "figure.mark"), "w", encoding="utf-8", newline="\n") as f:
        f.write(mark() + "\n")
    print(f"figure.wasm {os.path.getsize(out) // 1024}KB、部品{len(parts)}個")


main()
