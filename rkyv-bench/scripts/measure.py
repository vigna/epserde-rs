#!/usr/bin/env python3
"""Measure the Elias–Fano benchmark over several builds and several launches.

    scripts/measure.py runs/blew

A timing depends on details that have nothing to do with the code under test:
where the linker happens to place each function, and where the kernel places
the stack and the memory of each process. One build launched once fixes all of
them at an arbitrary value, and differences of several percent between two
representations can appear or disappear with it.

This script does not fix them: it samples them. It builds the benchmark
several times, each time asking the linker to lay out the functions in a
different pseudorandom order (`--shuffle-sections` of lld, which changes
addresses but no instruction), and it launches each build several times, each
launch pinned to a core, in an empty environment, with its own temporary
directory. Every launch saves a criterion baseline named `s<seed>-<launch>`;
`extract_samples.py` collects them, and the figure is drawn from the median
over the launches.

The output directory receives

    bin/s<seed>         the executables
    criterion/          the criterion tree with all the baselines
    logs/               the output of each build and of each launch
    run.log             machine, toolchain, commit and the progress of the run
    identity.json       machine, toolchain, source and options of the run

and, during the builds, a temporary cargo target directory `target-*`.
Launches already in the output directory are skipped, so an interrupted run
is resumed by the same command; creating the file `STOP` there ends the run
after the current launch. If some launch fails the others are performed
anyway, but the exit status is nonzero; the same command will repeat the
failed launches. A run cannot be resumed if the machine, the toolchain, the
crate, or the options have changed (except for the number of builds, launches
and jobs), as its timings would not be comparable.

It needs Linux, `taskset`, and lld as the linker (the default of the Rust
toolchain on x86-64 Linux), on a machine that is doing nothing else. The
build must record `-C target-cpu=native`, which comes from
`.cargo/config.toml`: the script checks it.

The defaults measure the four unchecked query groups on the in-memory
structure, the ε-serde image and the rkyv archive. `--root`, `--bench`,
`--features`, `--filter` and `--env` adapt the script to another criterion
benchmark.
"""

import argparse
import concurrent.futures
import datetime
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

#: The query groups compared by default.
GROUPS = "ef_get_unchecked,ef_succ_unchecked,ef_pred_unchecked,ef_rank_unchecked"

#: The representations compared by default, as a criterion filter.
ARMS = "_unchecked/(unaligned|eps|rkyv)/"

#: Seconds between the end of the builds and the first launch.
SETTLE = 60

RUSTFLAGS_RE = re.compile(r'"rustflags":\[[^\]]*\]')
EXECUTABLE_RE = re.compile(r"Executable .*\((.*)\)\s*$", re.MULTILINE)


class Run:
    def __init__(self, args):
        self.args = args
        self.root = Path(args.root).resolve()
        self.out = Path(args.out).resolve()
        for d in ("bin", "logs"):
            (self.out / d).mkdir(parents=True, exist_ok=True)

    def log(self, message):
        now = datetime.datetime.now(datetime.timezone.utc)
        line = f"[{now:%Y-%m-%d %H:%M:%S}Z] {message}"
        print(line, flush=True)
        with open(self.out / "run.log", "a") as f:
            f.write(line + "\n")

    def output(self, *cmd):
        """The output of a command, or `unknown`."""
        try:
            return subprocess.run(cmd, cwd=self.root, capture_output=True,
                                  text=True, check=True).stdout.strip()
        except (OSError, subprocess.CalledProcessError):
            return "unknown"

    def header(self):
        a = self.args
        cpu = next((line.split(":", 1)[1].strip()
                    for line in open("/proc/cpuinfo") if line.startswith("model name")),
                   "unknown")
        thp = Path("/sys/kernel/mm/transparent_hugepage/enabled")
        governor = Path(f"/sys/devices/system/cpu/cpu{a.core}/cpufreq/scaling_governor")
        lock = self.root / "Cargo.lock"
        dirty = self.output("git", "status", "--porcelain", "--untracked-files=no")
        self.log(f"host {platform.node()}; {cpu}; Linux {platform.release()}; "
                 f"transparent huge pages {thp.read_text().strip() if thp.exists() else 'unknown'}; "
                 f"governor {governor.read_text().strip() if governor.exists() else 'unknown'}")
        self.log(f"{self.output('rustc', '-V')}; commit {self.output('git', 'rev-parse', 'HEAD')}"
                 f"{' with local changes' if dirty not in ('', 'unknown') else ''}; Cargo.lock "
                 f"{hashlib.sha256(lock.read_bytes()).hexdigest()[:16] if lock.exists() else 'absent'}")
        self.log(f"bench {a.bench}, features {a.features or 'none'}; {a.builds} builds x "
                 f"{a.launches} launches; core {a.core}; filter {a.filter}; "
                 f"environment {' '.join(a.env)}; warm-up {a.warm_up_time} s, "
                 f"measurement {a.measurement_time} s; temporary files in {tempfile.gettempdir()}")

    def identity(self):
        """What all the timings in an output directory must have in common."""
        a = self.args
        lock = self.root / "Cargo.lock"
        return {
            "host": platform.node(),
            "rustc": self.output("rustc", "-V"),
            # The content of the crate, rather than the commit, so that
            # unrelated changes do not matter
            "source": self.output("git", "rev-parse", "HEAD:./"),
            "local changes": hashlib.sha256(
                self.output("git", "diff", "HEAD", "--", ".").encode()).hexdigest()[:16],
            "Cargo.lock": (hashlib.sha256(lock.read_bytes()).hexdigest()[:16]
                           if lock.exists() else "absent"),
            "root": str(self.root),
            "bench": a.bench,
            "features": a.features,
            "core": a.core,
            "filter": a.filter,
            "environment": sorted(a.env),
            "warm-up time": a.warm_up_time,
            "measurement time": a.measurement_time,
        }

    def check_identity(self):
        """Checks that the output directory is empty, or that it contains the
        results of a run with the same identity."""
        path = self.out / "identity.json"
        identity = self.identity()
        if path.exists():
            previous = json.loads(path.read_text())
            changed = [f"  {k}: {previous.get(k)!r} -> {v!r}"
                       for k, v in identity.items() if previous.get(k) != v]
            if changed:
                sys.exit(f"error: {self.out} contains a different run, which cannot "
                         "be resumed:\n" + "\n".join(changed)
                         + "\n  Use another output directory")
        elif any((self.out / "bin").iterdir()) or any((self.out / "logs").iterdir()):
            sys.exit(f"error: {self.out} contains a run without {path.name}, which "
                     "cannot be resumed\n  Use another output directory")
        else:
            path.write_text(json.dumps(identity, indent=2) + "\n")

    # ------------------------------------------------------------ builds
    def build(self, seed):
        """Builds the benchmark with the functions laid out by `seed`.

        Returns an error message, or `None`."""
        exe = self.out / "bin" / f"s{seed}"
        if exe.exists():
            return None
        target = self.target / f"s{seed}"
        shuffle = f"link-arg=-Wl,--shuffle-sections=.text*={seed}"
        cmd = ["cargo", "bench", "--config", f'build.rustflags=["-C","{shuffle}"]',
               "--bench", self.args.bench, "--no-run"]
        if self.args.features:
            cmd += ["--features", self.args.features]
        env = {k: v for k, v in os.environ.items() if k not in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS")}
        env["CARGO_TARGET_DIR"] = str(target)
        p = subprocess.run(cmd, cwd=self.root, env=env, capture_output=True, text=True)
        (self.out / "logs" / f"build-s{seed}.log").write_text(p.stdout + p.stderr)
        found = EXECUTABLE_RE.findall(p.stderr)
        if p.returncode != 0 or not found:
            return f"build s{seed} failed: see logs/build-s{seed}.log"
        flags = {m for f in (target / "release").rglob("*.json")
                 for m in RUSTFLAGS_RE.findall(f.read_text(errors="replace"))}
        if len(flags) != 1 or "target-cpu=native" not in next(iter(flags)) or shuffle not in next(iter(flags)):
            return f"build s{seed}: unexpected recorded rustflags {sorted(flags)}"
        built = self.root / found[-1]  # An absolute path stays as it is.
        shutil.copy2(built, exe.with_suffix(".tmp"))
        exe.with_suffix(".tmp").rename(exe)
        shutil.rmtree(target)
        digest = hashlib.sha256(exe.read_bytes()).hexdigest()[:16]
        self.log(f"built s{seed}: sha256 {digest}, {next(iter(flags))}")
        return None

    def build_all(self):
        seeds = range(1, self.args.builds + 1)
        if all((self.out / "bin" / f"s{seed}").exists() for seed in seeds):
            return
        # A new directory, so that it can be safely deleted
        self.target = Path(tempfile.mkdtemp(prefix="target-", dir=self.out))
        try:
            with concurrent.futures.ThreadPoolExecutor(self.args.jobs) as pool:
                errors = [e for e in pool.map(self.build, seeds) if e]
        finally:
            shutil.rmtree(self.target, ignore_errors=True)
        for e in errors:
            self.log(e)
        if errors:
            sys.exit(1)
        # Let the machine cool down after the builds.
        time.sleep(SETTLE)

    # ---------------------------------------------------------- launches
    def launch(self, seed, launch):
        """Launches a build, unless the launch has already been completed.

        Returns whether the launch was successful."""
        name = f"s{seed}-{launch}"
        ok = self.out / "logs" / f"{name}.ok"
        if ok.exists():
            return True
        a = self.args
        tmp = tempfile.mkdtemp(prefix="ef-bench-")
        env = {"HOME": os.environ.get("HOME", "/"), "TMPDIR": tmp,
               "CRITERION_HOME": str(self.out / "criterion")}
        env.update(e.split("=", 1) for e in a.env)
        cmd = [self.taskset, "-c", str(a.core), str(self.out / "bin" / f"s{seed}"),
               "--bench", "--noplot", "--save-baseline", name,
               "--warm-up-time", str(a.warm_up_time),
               "--measurement-time", str(a.measurement_time)]
        if a.filter:
            cmd.append(a.filter)
        load = Path("/proc/loadavg").read_text().split()[0]
        start = time.time()
        try:
            with open(self.out / "logs" / f"{name}.log", "w") as f:
                rc = subprocess.run(cmd, env=env, stdout=f, stderr=subprocess.STDOUT).returncode
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
        timings = (self.out / "logs" / f"{name}.log").read_text(errors="replace").count("time:")
        if rc == 0 and timings > 0:
            ok.touch()
        self.log(f"launch {name}: {'ok' if ok.exists() else f'FAILED (exit code {rc})'}, "
                 f"{timings} timings in {time.time() - start:.0f} s, load before {load}")
        return ok.exists()
    def launch_all(self):
        """Performs all launches.

        Returns whether no launch failed; launches that were not performed
        because of the STOP file are not failures."""
        a = self.args
        self.taskset = shutil.which("taskset")
        if not self.taskset:
            sys.exit("error: taskset not found")
        failed = []

        def status():
            done = sum((self.out / "logs" / f"s{seed}-{launch}.ok").exists()
                       for launch in range(1, a.launches + 1)
                       for seed in range(1, a.builds + 1))
            return (f"{done} of {a.builds * a.launches} launches"
                    f"{'; failed: ' + ', '.join(failed) if failed else ''}")

        for launch in range(1, a.launches + 1):
            # Alternate the order, so that no build is always measured
            # after the same one.
            seeds = range(1, a.builds + 1) if launch % 2 else range(a.builds, 0, -1)
            for seed in seeds:
                if (self.out / "STOP").exists():
                    self.log(f"stopped by the STOP file: {status()}")
                    return not failed
                if not self.launch(seed, launch):
                    failed.append(f"s{seed}-{launch}")
        self.log(f"end of the run: {status()}")
        return not failed


def main():
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out", help="the output directory")
    ap.add_argument("-b", "--builds", type=int, default=10,
                    help="number of builds, each with its own layout (default: %(default)s)")
    ap.add_argument("-l", "--launches", type=int, default=2,
                    help="launches of each build (default: %(default)s)")
    ap.add_argument("-c", "--core", type=int, default=2,
                    help="the core the launches are pinned to (default: %(default)s)")
    ap.add_argument("-j", "--jobs", type=int, default=2,
                    help="builds running at the same time (default: %(default)s)")
    ap.add_argument("--configs",
                    help="the configurations, as in EF_BENCH_CONFIGS (default: all)")
    ap.add_argument("--warm-up-time", type=float, default=1,
                    help="criterion's warm-up time in seconds (default: %(default)s)")
    ap.add_argument("--measurement-time", type=float, default=3,
                    help="criterion's measurement time in seconds (default: %(default)s)")
    ap.add_argument("--root", default=str(Path(__file__).resolve().parent.parent / "elias_fano"),
                    help="the crate to build (default: the Elias–Fano benchmark)")
    ap.add_argument("--bench", default="bench_elias_fano",
                    help="the benchmark (default: %(default)s)")
    ap.add_argument("--features", default="rkyv,epserde,mmap",
                    help="the features (default: %(default)s)")
    ap.add_argument("--filter", default=ARMS,
                    help="the criterion filter (default: %(default)s)")
    ap.add_argument("--env", action="append", metavar="NAME=VALUE",
                    help=f"a variable for the launches; can be repeated "
                         f"(default: EF_BENCH_GROUPS={GROUPS})")
    args = ap.parse_args()
    if args.env is None:
        args.env = [f"EF_BENCH_GROUPS={GROUPS}"]
    if args.configs:
        args.env.append(f"EF_BENCH_CONFIGS={args.configs}")
    if any("=" not in e for e in args.env):
        ap.error("--env needs NAME=VALUE")

    run = Run(args)
    run.check_identity()
    run.header()
    run.build_all()
    if not run.launch_all():
        sys.exit(1)


if __name__ == "__main__":
    main()
