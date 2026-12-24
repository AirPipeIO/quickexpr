#!/usr/bin/env bash
# Measures on another machine, which needs neither Rust nor anything else installed.
#
#   compare/vm.sh build <folder>     builds the programs and puts them in the folder, with this script
#   <folder>/vm.sh                   prints all the tables in about six minutes, on any x86_64 Linux
#
# The programs are linked with glibc and its allocator inside them, so all the crates allocate as they would in most
# programs. The one with evalexpr 14.0.0 must not be given to others: see README.md.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

if [ "${1:-}" = build ]; then
  target=x86_64-unknown-linux-gnu
  export RUSTFLAGS="-C target-feature=+crt-static"
  mkdir -p "$2"
  into=$(cd "$2" && pwd)
  cp "$here/vm.sh" "$here/others/table.sh" "$into/"
  # <folder> <name for the program> <arguments for cargo...>: what cargo built last goes into the folder.
  build() {
    local from=$1 name=$2 built
    shift 2
    built=$(cd "$here/$from" && cargo "$@" --target $target --message-format json | sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1)
    cp "$built" "$into/$name"
  }
  build . evalexpr-11 bench --no-run
  build . evalexpr-11-regex bench --no-run --features regex
  build latest evalexpr-14 bench --no-run
  build latest evalexpr-14-regex bench --no-run --features regex
  build others others build --release --bin quickexpr-others
  build others others-count build --release --bin quickexpr-others --features count
  build others stores build --release --bin stores
  exit
fi

cd "$here"
grep -m1 'model name' /proc/cpuinfo || true
uname -sr
for version in 11 14; do
  for run in 1 2 3; do
    echo; echo "evalexpr $version, run $run"
    ./evalexpr-$version --bench
  done
  echo; echo "evalexpr $version, regular expressions"
  ./evalexpr-$version-regex --bench
done
echo; echo "Other crates, nanoseconds for one"; echo
./table.sh ./others eval
echo
./table.sh ./others compile
echo
./table.sh ./others-count memory
echo; echo "nanoseconds for one, with variables by name"
./stores
