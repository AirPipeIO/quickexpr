#!/usr/bin/env bash
# The instructions for compiling and for evaluating each expression once, counted by valgrind. They are the same at
# every run on one machine, whatever else it is doing, so they show a change that times would hide.
#
#   cargo build --release && ./run.sh target/release/quickexpr-instructions [case...]
set -euo pipefail
program=$1; shift
cases=${*:-$("$program")}

count() {
  valgrind --tool=callgrind --callgrind-out-file=/dev/null "$program" "$1" "$2" "$3" 2>&1 | sed -n 's/.*Collected : //p'
}

printf '%-10s%12s%12s\n' "" compile evaluate
for case in $cases; do
  row=()
  for what in compile eval; do
    times=1000
    case $case:$what in small300:* | chain:* | deep:* | match:compile | replace:compile) times=20 ;; esac
    row+=($((($(count "$case" "$what" $((100 + times))) - $(count "$case" "$what" 100)) / times)))
  done
  printf '%-10s%12s%12s\n' "$case" "${row[@]}"
done
