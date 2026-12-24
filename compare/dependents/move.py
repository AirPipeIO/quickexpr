#!/usr/bin/env python3
"""Move programs that use evalexpr over to quickexpr, and run their own tests before and after.

    python3 -I compare/dependents/move.py <new folder> [crate...]

Each crate is downloaded from crates.io in the version given here, and checked. `moved/` has what is changed in it, as
`diff -n` writes it: the numbers of the lines that go, and the lines that come in their place.
"""

import hashlib, io, os, re, subprocess, sys, tarfile

HERE = os.path.dirname(os.path.abspath(__file__))
CRATES = {
    # name: (version, licence, SHA-256 of the download, what `cargo test` runs)
    "agent-guard-core": ("0.2.10", "MIT", "178c4ada07ab7223d91ca17d235d19938248ab5a4ba24221e1b2eed4210a9aa3", []),
    "clasp-bridge": (
        "4.5.0",
        "MIT OR Apache-2.0",
        "f236529c04420a600528588cf9e369fb37d46f5c8dac0d62c79480cfc6ae0a48",
        # The other tests need devices and servers.
        ["--lib", "--no-default-features"],
    ),
    "laze": ("0.1.39", "Apache-2.0", "3db8b9c23f641bfd8dacb5a01558d4b01889549abb17f058e9004d18f2b5fbe6", []),
    "lodviz_core": ("0.3.0", "MIT", "cf24f89f9af7096c20fe84e22e63e408669f42d6d466eac581fec84d9cecb637", []),
}


def download(name, version, checksum, folder):
    url = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
    data = subprocess.run(["curl", "-sSfL", "-A", "curl", url], check=True, capture_output=True).stdout
    if hashlib.sha256(data).hexdigest() != checksum:
        sys.exit(f"{url} is not what it was")
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        archive.extractall(folder, filter="data")
    return os.path.join(folder, f"{name}-{version}")


def change(folder, changes):
    """Apply the output of `diff -n` for several files, each after a line `== path`."""
    for part in re.split(r"^== ", changes, flags=re.M)[1:]:
        path, _, commands = part.partition("\n")
        path = os.path.join(folder, path)
        old, new, done = open(path, encoding="utf-8").read().split("\n"), [], 0
        lines = iter(commands.split("\n"))
        for command in lines:
            if not command:
                break
            at, count = map(int, command[1:].split())
            # The lines up to that one stay.
            keep = at - 1 if command[0] == "d" else at
            new += old[done:keep]
            done = max(done, keep)
            if command[0] == "d":
                done += count
            else:
                new += [next(lines) for _ in range(count)]
        with open(path, "w", encoding="utf-8") as file:
            file.write("\n".join(new + old[done:]))


def depend(folder):
    """Put quickexpr in the place of evalexpr."""
    path = os.path.join(folder, "Cargo.toml")
    text = open(path, encoding="utf-8").read()
    ours = f'[dependencies.quickexpr]\npath = "{os.path.dirname(os.path.dirname(HERE))}"\n\n'
    text, found = re.subn(r"^\[dependencies\.evalexpr\]\n(?:[^\[\n].*\n)*\n?", ours, text, flags=re.M)
    assert found == 1
    with open(path, "w", encoding="utf-8") as file:
        file.write(text)


def test(folder, arguments, target):
    """The names of the tests, each with its result."""
    command = ["cargo", "test", "--no-fail-fast", *arguments]
    environment = {**os.environ, "CARGO_TARGET_DIR": target}
    run = subprocess.run(command, cwd=folder, env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    results = re.findall(r"^test (.+?)(?: - should panic)? \.\.\. (\w+)", run.stdout, flags=re.M)
    if not results:
        print(run.stdout[-4000:])
        sys.exit(f"{folder}: no tests ran")
    return sorted(results)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    root = os.path.abspath(sys.argv[1])
    os.makedirs(root)
    same = True
    for name in sys.argv[2:] or CRATES:
        version, _, checksum, arguments = CRATES[name]
        folder = download(name, version, checksum, root)
        target = os.path.join(os.environ.get("CARGO_TARGET_DIR", root), "dependents")
        before = test(folder, arguments, target)
        change(folder, open(f"{HERE}/moved/{name}-{version}.diff", encoding="utf-8").read())
        depend(folder)
        after = test(folder, arguments, target)
        passed = [sum(result == "ok" for _, result in results) for results in (before, after)]
        print(f"{name} {version}: {passed[0]} of {len(before)} tests pass with evalexpr, {passed[1]} of {len(after)} with quickexpr")
        for test_, (old, new) in {**{t: (r, "gone") for t, r in before}, **{t: (dict(before).get(t, "new"), r) for t, r in after}}.items():
            if old != new:
                same = False
                print(f"  {test_}: {old}, then {new}")
    sys.exit(not same)


if __name__ == "__main__":
    main()
