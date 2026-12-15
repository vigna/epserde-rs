#!/usr/bin/env python3
"""Figure: the query cost of a zero-copy rkyv archive relative to an
ε-serde image of the same structure.

Both are memory-mapped images of the identical unaligned structure, so the
comparison isolates the cost of the format itself rather than of serializing
at all.

USAGE.  It draws from a `samples.json` produced by `extract_samples.py`:

    ./plot_rkyv_overhead.py samples.json -o rkyv_overhead

With several files it draws one panel for each, side by side on a common
scale, so that the machines can be compared at a glance:

    ./plot_rkyv_overhead.py blew.json epyc.json nexus.json \\
        --title "Intel Core i7-12700KF" --title "AMD EPYC 9R45" \\
        --title "Intel Xeon E-2388G" -o rkyv_ef

Options:

    --width 7.0               the width in inches (default 3.4; with
                              several files, 7.0)
    --title TEXT              the title of a panel (once for each file)
    --bar-width 0.4           thinner bars (default 0.6)
    --color                   colour instead of grayscale
    --op rank --op succ       a subset of the operations
    --baseline-arm unaligned  measure against memory instead of ε-serde
    --font "Some Family"      a text face other than STIX Two Text

TYPOGRAPHY.  The figure is set in STIX Two Text, for both text and math, at
8pt, with the operation names in Inconsolata.  Include the result at natural
size, with no scaling, or the type will no longer be 8pt.

Glyphs are embedded as TrueType (``pdf.fonttype = 42``) rather than Type 3,
which some publishers reject.

STIX Two Text must be available, either installed system-wide or as part of
TeX Live (package ``stix2-otf``), whose OpenType files the script finds with
``kpsewhich`` when the face is not installed.  If matplotlib does not see a
newly installed face, clear the font cache:
``rm ~/.cache/matplotlib/fontlist-*.json``.
"""

import argparse
import json
import re
import statistics as st
import subprocess
import sys
from pathlib import Path

import matplotlib

matplotlib.use("pdf")
import matplotlib.font_manager as fm  # noqa: E402
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

OPS = ["get", "succ", "pred", "rank"]
ARMS = ["aligned", "unaligned", "eps", "rkyv"]

#: How each representation is named in prose.
ARM_PROSE = {"aligned": "aligned", "unaligned": "unaligned",
             "eps": "$\\varepsilon$-serde", "rkyv": "rkyv"}

#: Text face.
SERIF = ["STIX Two Text"]

#: Typewriter face of the operation names, which are Rust methods; if it is
#: not installed, the tick labels stay in the text face.
MONO = ["Inconsolata", "Inconsolata LGC"]

#: OpenType files of those faces as TeX Live names them, used when the faces
#: are not installed system-wide but come with TeX (e.g., MacPorts, MacTeX).
TEX_FONTS = [
    "STIXTwoText-Regular.otf", "STIXTwoText-Italic.otf",
    "STIXTwoText-Bold.otf", "STIXTwoText-BoldItalic.otf",
]

#: Width of a figure with several panels, in inches (178mm).
TEXTWIDTH = 7.0

#: Default width: two figures side by side on a line, 0.2in apart.
HALF_WIDTH = (TEXTWIDTH - 0.2) / 2

#: Default width of the bars of an operation together, as a fraction of the
#: distance between operations.
BAR_WIDTH = 0.6

#: Fraction of its slot a bar fills; the rest separates it from its neighbour.
BAR_FILL = 0.8

#: criterion parameter labels, e.g. `1M_l=8` or `1G_l=8_t=4`.
PARAM_RE = re.compile(r"^(\d+[KMG]?)_l=(\d+)(?:_t=(\d+))?$")


# ---------------------------------------------------------------- input
def load(source):
    """Per-launch times of each benchmark from a `samples.json` of raw timings.

    The time of a benchmark in a launch is the mean of its per-iteration
    times, which is criterion's mean point estimate.
    """
    path = Path(source)
    if not path.is_file():
        sys.exit(f"error: no such file: {path}\n"
                 f"  Produce one with:  extract_samples.py target/criterion -o {path}")
    obj = json.loads(path.read_text())
    if not isinstance(obj, dict):
        sys.exit(f"error: {path} is not a samples file (expected an object keyed "
                 f"`group/arm/param`).\n"
                 f"  Produce one with:  extract_samples.py target/criterion -o {path}")
    rows = []
    for key, v in obj.items():
        group, arm, param = key.split("/")
        m = PARAM_RE.match(param)
        if not m:
            continue
        # A file with a single launch has its timings directly under the key.
        runs = v["runs"] if "runs" in v else {"": v}
        rows.append({
            "group": group, "arm": arm, "n": m.group(1), "l": int(m.group(2)),
            "t": int(m.group(3)) if m.group(3) else None,
            "times": {name: st.mean(t / i for t, i in zip(r["times"], r["iters"]))
                      for name, r in runs.items()},
        })
    if not rows:
        sys.exit(f"error: {path} holds no recognisable benchmarks")
    return rows


def index_of(rows):
    return {(r["group"], r["arm"], r["n"], r["l"]): r["times"]
            for r in rows if r["t"] is None}


def n_value(label):
    units = {"K": 1 << 10, "M": 1 << 20, "G": 1 << 30}
    return (int(label[:-1]) * units[label[-1].upper()]
            if label and label[-1].upper() in units else int(label))


def scale_label(label):
    v = n_value(label)
    return f"$n = 2^{{{v.bit_length() - 1}}}$" if v and not (v & (v - 1)) else f"$n = {label}$"


def overhead(index, op, n, l, subject, baseline):
    """Percentage by which `subject` is slower than `baseline`, and the number
    of launches it has been computed on.

    The time of a benchmark is the median over its launches: a launch fixes the
    placement of code, stack and memory, and the median is taken over those
    placements. Only the launches containing both benchmarks are considered, so
    that the two medians are taken over the same placements.
    """
    g = f"ef_{op}_unchecked"
    s, b = index[(g, subject, n, l)], index[(g, baseline, n, l)]
    common = s.keys() & b.keys()
    if not common:
        sys.exit(f"error: no launch contains both {subject} and {baseline} "
                 f"for {g}, n = {n}, l = {l}")
    return ((st.median(s[r] for r in common) / st.median(b[r] for r in common) - 1) * 100,
            len(common))


# ---------------------------------------------------------------- style
def tex_fonts():
    """Registers with matplotlib the files of TEX_FONTS that the TeX
    installation provides, as located by kpsewhich."""
    try:
        out = subprocess.run(["kpsewhich", *TEX_FONTS],
                             capture_output=True, text=True).stdout
    except OSError:  # no TeX installation
        return
    for path in out.splitlines():
        fm.fontManager.addfont(path)


def pick_serif(override):
    candidates = [override] if override else SERIF
    # Faces installed system-wide first, then those that come with TeX.
    for from_tex in (False, True):
        if from_tex:
            tex_fonts()
        available = {f.name for f in fm.fontManager.ttflist}
        for name in candidates:
            if name in available:
                return name
    sys.exit(
        f"error: none of {candidates} is available to matplotlib, either "
        f"installed or from TeX.\n"
        f"  Install it, or the TeX Live package stix2-otf, then run\n"
        f"    rm ~/.cache/matplotlib/fontlist-*.json\n"
        f"  or pass --font to name a face you do have."
    )


def pick_mono():
    available = {f.name for f in fm.fontManager.ttflist}
    return next((n for n in MONO if n in available), None)


def style(serif, font_size):
    plt.rcParams.update({
        "font.family": "serif",
        "font.serif": [serif],
        # Setting the text face for math too keeps the few mathematical
        # labels consistent with the body.
        "mathtext.fontset": "custom",
        "mathtext.rm": serif,
        "mathtext.it": f"{serif}:italic",
        "mathtext.bf": f"{serif}:bold",
        # Unused here, but an unset cal face makes mathtext warn on every run.
        "mathtext.cal": f"{serif}:italic",
        "axes.unicode_minus": False,
        "pdf.fonttype": 42,
        "font.size": font_size,
        "axes.linewidth": 0.5,
        "xtick.major.width": 0.5, "ytick.major.width": 0.5,
        "xtick.major.size": 2.0, "ytick.major.size": 2.0,
        "xtick.direction": "out", "ytick.direction": "out",
        "legend.frameon": False, "legend.handlelength": 1.2,
        "legend.handleheight": 0.7, "legend.columnspacing": 1.0,
        "legend.borderpad": 0.0, "legend.borderaxespad": 0.3,
    })


# ---------------------------------------------------------------- main
def main():
    here = Path(__file__).resolve().parent
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("source", nargs="*", default=[str(here / "samples.json")],
                    help="samples.json files of raw timings, one for each panel "
                         "(default: samples.json here)")
    ap.add_argument("--title", action="append", dest="titles", metavar="TEXT",
                    help="the title of a panel; give one for each file")
    ap.add_argument("-o", "--out", default=str(here / "rkyv_overhead"),
                    help="output path without extension")
    ap.add_argument("--op", action="append", choices=OPS, dest="ops",
                    help="restrict to these operations (repeatable)")
    ap.add_argument("--subject", choices=ARMS, default="rkyv",
                    help="the representation whose cost is plotted")
    ap.add_argument("--baseline-arm", choices=ARMS, default="eps", dest="ref",
                    help="the representation it is measured against")
    ap.add_argument("--width", type=float,
                    help=f"inches (default {HALF_WIDTH:.1f}, two figures on a line, "
                         f"or {TEXTWIDTH:.1f} with several files)")
    ap.add_argument("--height", type=float, default=1.8, help="inches")
    ap.add_argument("--bar-width", type=float, default=BAR_WIDTH,
                    help="width of the bars of an operation together, as a fraction "
                         "of the distance between operations (default: %(default)s)")
    ap.add_argument("--font-size", type=float, default=8.0,
                    help="points (default: %(default)s)")
    ap.add_argument("--font", help="text face to use instead of STIX Two Text")
    ap.add_argument("--color", action="store_true")
    args = ap.parse_args()

    several = len(args.source) > 1
    titles = args.titles or [None] * len(args.source)
    if len(titles) != len(args.source):
        ap.error("--title must be given once for each file")
    width = args.width or (TEXTWIDTH if several else HALF_WIDTH)

    serif = pick_serif(args.font)
    mono = pick_mono()
    style(serif, args.font_size)

    fig, axes = plt.subplots(1, len(args.source), figsize=(width, args.height),
                             sharey=True, squeeze=False)
    tops, bottoms, report = [], [], []
    sources = [load(source) for source in args.source]
    # A size has the same fill in all panels, also if some panel lacks it
    sizes = sorted({n for rows in sources for _, arm, n, _ in index_of(rows)
                    if arm in (args.subject, args.ref)}, key=n_value)
    fills = ["#9ec5f4", "#2a78d6"] if args.color else ["#d4d4d4", "#585858"]
    if len(sizes) > len(fills):  # more sizes than the two-tone scheme covers
        fills = [str(v) for v in np.linspace(0.85, 0.3, len(sizes))]
    fill_of = dict(zip(sizes, fills))
    handles = {}
    for ax, source, rows, title in zip(axes[0], args.source, sources, titles):
        index = index_of(rows)
        # The widths measured for each operation and size on both
        # representations: they might depend on the size.
        widths = {}
        wanted = list(dict.fromkeys(args.ops or OPS))
        for op in wanted:
            for group, arm, n, l in index:
                if (group == f"ef_{op}_unchecked" and arm == args.subject
                        and (group, args.ref, n, l) in index):
                    widths.setdefault((op, n), []).append(l)
        ops = [o for o in wanted if any(op == o for op, _ in widths)]
        scales = sorted({n for _, n in widths}, key=n_value)
        if not widths:
            sys.exit(f"error: {source} contains no unchecked query measured on both "
                     f"{args.subject} and {args.ref}")
        missing = [o for o in args.ops or [] if o not in ops]
        if missing:
            sys.exit(f"error: {source} contains no measurement on both {args.subject} "
                     f"and {args.ref} for {', '.join(missing)}")


        x = np.arange(len(ops))
        bw = args.bar_width / len(scales)
        top = bottom = 0.0
        table, launches = [], set()

        for k, n in enumerate(scales):
            pos, means, lo, hi = [], [], [], []
            for i, op in enumerate(ops):
                ls = sorted(widths.get((op, n), []))
                if not ls:
                    continue
                vs, counts = zip(*(overhead(index, op, n, l, args.subject, args.ref)
                                   for l in ls))
                launches.update(counts)
                m = st.mean(vs)
                means.append(m)
                lo.append(m - min(vs))
                hi.append(max(vs) - m)
                table.append((f"       {n:>3} {op:5} {m:+6.1f}%  [{min(vs):+.1f}, {max(vs):+.1f}]",
                              ls))
                pos.append(x[i] + (k - (len(scales) - 1) / 2) * bw)
            # A small gap between neighbouring bars keeps their labels apart.
            handles[n] = ax.bar(pos, means, bw * BAR_FILL, label=scale_label(n),
                                color=fill_of[n], edgecolor="black", linewidth=0.5,
                                zorder=3)
            ax.errorbar(pos, means, yerr=[lo, hi], fmt="none", ecolor="black",
                        elinewidth=0.5, capsize=1.5, capthick=0.5, zorder=4)
            for p, m, l, h in zip(pos, means, lo, hi):
                # In a narrow panel the labels of two bars of similar height
                # would overlap, so there they are written vertically. The
                # labels of negative bars are below them.
                up = m >= 0
                ax.annotate(f"{m:.1f}", (p, m + h if up else m - l),
                            textcoords="offset points",
                            xytext=(0, 2 if up else -2), ha="center",
                            **({"rotation": 90} if several else {}),
                            **({"va": "bottom" if up else "top"}
                               if several or not up else {}),
                            fontsize=args.font_size - 1.5, zorder=5)
            top = max(top, max(m + h for m, h in zip(means, hi)))
            bottom = min(bottom, min(m - l for m, l in zip(means, lo)))

        ax.set_xticks(x)
        ax.set_xticklabels(ops, **({"fontfamily": mono} if mono else {}))
        ax.set_xlim(-0.55, len(ops) - 0.45)
        ax.yaxis.grid(True, color="#d8d8d8", linewidth=0.4, zorder=0)
        ax.set_axisbelow(True)
        for side in ("top", "right"):
            ax.spines[side].set_visible(False)
        ax.tick_params(length=2.0, pad=2)
        if title:
            ax.set_title(title, fontsize=args.font_size, pad=3)
        tops.append(top)
        bottoms.append(bottom)
        report.append((source, len(rows), launches, ops, scales, table))

    first = axes[0][0]
    first.set_ylabel(f"{ARM_PROSE[args.subject]} overhead\nover {ARM_PROSE[args.ref]} (%)")
    # The vertical labels of several panels need more room beyond the bars.
    top, bottom = max(tops), min(bottoms)
    margin = (top - bottom) * (0.30 if several else 0.20)
    if bottom < 0:
        for ax in axes[0]:
            ax.axhline(0, color="black", linewidth=0.5, zorder=3)
    # The margin above is always present, as the legend is there
    first.set_ylim(bottom - margin if bottom < 0 else 0, top + margin or 1)
    # With several panels the legend goes where the bars are lowest.
    legend = axes[0][tops.index(min(tops))] if several else first
    legend.legend(handles=[handles[n] for n in sorted(handles, key=n_value)],
                  ncol=len(handles), loc="upper right" if several else "upper left",
                  fontsize=args.font_size - 0.5)

    fig.tight_layout(pad=0.2, w_pad=0.8)
    pdf, png = f"{args.out}.pdf", f"{args.out}.png"
    fig.savefig(pdf)
    fig.savefig(png, dpi=400)

    for source, n_rows, launches, ops, scales, table in report:
        count = "-".join(str(c) for c in sorted({min(launches), max(launches)}))
        print(f"read   {source} ({n_rows} measurements, "
              f"median of {count} launch{'es' if count != '1' else ''})")
        # If the bars average different widths, they are printed for each bar
        same = all(ls == table[0][1] for _, ls in table)
        print(f"plot   {args.subject} against {args.ref}; "
              f"{len(ops)} ops x {len(scales)} sizes, averaged over "
              + (f"l in {table[0][1]}" if same else "different sets of widths"))
        for line, ls in table:
            print(line + ("" if same else f"  l in {ls}"))
    print(f"font   {serif} at {args.font_size}pt"
          + (f"; operation names in {mono}" if mono else
             "; operation names in the text face (Inconsolata not installed)"))
    print(f"size   {width:.3f} x {args.height:.3f} in")
    print(f"wrote  {pdf}\nwrote  {png}")


if __name__ == "__main__":
    main()
