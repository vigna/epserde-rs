#!/usr/bin/env python3
"""Extract raw timings from a criterion tree into a single `samples.json`.

    ./extract_samples.py runs/blew/criterion -o blew.json

criterion writes its results under a directory (the `criterion` directory of
a run of `measure.py`, or `target/criterion`) which is not checked in. This
pulls out every individual timing of every launch and writes them to one
file, which is what the figure is drawn from.

Each launch is a saved baseline. `measure.py` names them `s<seed>-<launch>`,
and those are the ones read by default; `--baseline` selects others with a
shell-style pattern (e.g., `--baseline full` for a baseline saved by hand).

The output maps `group/arm/param` to the `times` and `iters` criterion
recorded in each launch, e.g.

    {"ef_rank_unchecked/rkyv/1G_l=8":
        {"runs": {"s1-1": {"iters": [...], "times": [...], ...}, ...}}}

Dividing `times` by `iters` elementwise gives nanoseconds per operation.
"""

import argparse
import fnmatch
import json
import sys
from pathlib import Path


def main():
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tree", nargs="?", default="target/criterion",
                    help="the criterion directory (default: %(default)s)")
    ap.add_argument("--baseline", default="s*-*", metavar="PATTERN",
                    help="which saved baselines to read (default: %(default)s)")
    ap.add_argument("-o", "--out", default="samples.json",
                    help="output file (default: %(default)s)")
    args = ap.parse_args()

    tree = Path(args.tree)
    if not tree.is_dir():
        sys.exit(f"error: no such criterion directory: {tree}")

    out = {}
    for p in sorted(tree.glob("*/*/*/*/sample.json")):
        baseline = p.parent.name
        if not fnmatch.fnmatchcase(baseline, args.baseline):
            continue
        key = "/".join(p.parts[-5:-2])          # group/arm/param
        d = json.loads(p.read_text())
        out.setdefault(key, {"runs": {}})["runs"][baseline] = {
            "iters": d["iters"], "times": d["times"],
            "sampling_mode": d.get("sampling_mode")}

    if not out:
        present = sorted({q.name for q in tree.glob("*/*/*/*") if q.is_dir()})
        sys.exit(f"error: no baseline matching '{args.baseline}' under {tree}\n"
                 f"  baselines present: {', '.join(present) or 'none'}")

    dst = Path(args.out)
    dst.write_text(json.dumps(out, separators=(",", ":")))
    runs = sorted({r for v in out.values() for r in v["runs"]})
    timings = sum(len(r["times"]) for v in out.values() for r in v["runs"].values())
    print(f"read   {tree} (baselines '{args.baseline}')")
    print(f"wrote  {dst}: {len(out)} benchmarks, {len(runs)} launches, "
          f"{timings:,} timings, {dst.stat().st_size:,} bytes")
    partial = {k: len(v["runs"]) for k, v in out.items() if len(v["runs"]) != len(runs)}
    if partial:
        print(f"warning: {len(partial)} benchmarks are not in every launch, e.g., "
              f"{next(iter(partial))} is in {next(iter(partial.values()))}")


if __name__ == "__main__":
    main()
