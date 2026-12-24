#!/usr/bin/env bash
# Tables with a row for each crate and a column for each expression, as in ../README.md.
#
#   table.sh <program> compile|eval                  nanoseconds for one: the least of ten medians, taken in turn
#   table.sh <program> compile|eval instructions     instructions for one, counted by valgrind
#   table.sh <program built with count> memory       bytes and allocations
#
# ENGINES and CASES choose some of them: ENGINES="quickexpr meval" CASES="tiny four" ./table.sh ...
set -euo pipefail
program=$1 what=$2 how=${3:-time}
{ read -r engines; read -r cases; } < <("$program")
engines=${ENGINES:-$engines} cases=${CASES:-$cases}

# What valgrind counts for so many of them.
count() {
  valgrind --tool=callgrind --callgrind-out-file=/dev/null "$program" "$1" "$2" "$what" "$3" 2>&1 | sed -n 's/.*Collected : //p'
}

# What the program says for one crate and one expression, or a dash if the crate cannot do it.
cell() {
  local rows=1 one
  # It does a thousand rows each time.
  [ "$1 $what" = "quickexpr-columns eval" ] && rows=1000
  if [ -z "$("$program" "$1" "$2" answers 2>/dev/null)" ]; then
    echo -
  elif [ "$what" = memory ]; then
    "$program" "$1" "$2" memory | cut -d ' ' -f "$3"
  elif [ "$how" = instructions ]; then
    echo $((($(count "$1" "$2" 1100) - $(count "$1" "$2" 100)) / 1000 / rows))
  else
    one=$("$program" "$1" "$2" "$what")
    awk "BEGIN { printf \"%.1f\", $one / $rows }"
  fi
}

# All must calculate the same, but for the last digits of a sum that is added up in another order.
for case in $cases; do
  for engine in $engines; do
    printf '%s %s %s\n' "$case" "$engine" "$("$program" "$engine" "$case" answers 2>/dev/null)"
  done
done | awk '
  function far(a, b) { d = a - b; if (d < 0) d = -d; return d > 1e-12 * (b < 0 ? -b : b) }
  NF == 4 && !($1 in first) { first[$1] = $3; second[$1] = $4; next }
  NF == 4 && (far($3, first[$1]) || far($4, second[$1])) { print "another answer: " $0 > "/dev/stderr"; bad = 1 }
  END { exit bad }
'

# <title> <field of the memory row>
table() {
  local engine case pass passes=1 one row
  local -A least=()
  [ "$what $how" = "eval time" ] || [ "$what $how" = "compile time" ] && passes=10
  # What else the machine does only makes a time longer. The passes are in turn, so that it does not hit one crate alone.
  for pass in $(seq $passes); do
    for engine in $engines; do
      for case in $cases; do
        one=$(cell "$engine" "$case" "${2:-}")
        least[$engine/$case]=$(printf '%s\n' "$one" ${least[$engine/$case]:-} | sort -g | head -1)
      done
    done
  done
  printf '| %-32s |' "$1"; printf ' %8s |' $cases; echo
  printf '|%s|' ---; printf '%s|' $(sed 's/[^ ]*/---:/g' <<< "$cases"); echo
  for engine in $engines; do
    row=$(printf '| %-32s |' "$engine")
    for case in $cases; do
      row+=$(printf ' %8s |' "${least[$engine/$case]}")
    done
    echo "$row"
  done
}

case $what in
  memory)
    table "Bytes a compiled expression keeps" 3; echo
    table "Allocations to compile" 1; echo
    table "Most bytes while compiling" 2; echo
    table "Allocations to evaluate" 4 ;;
  *) table "$what" ;;
esac
