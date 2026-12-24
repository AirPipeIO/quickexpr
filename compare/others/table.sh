#!/usr/bin/env bash
# table.sh <binary> <what> [ir]: a row per case, a column per engine
bin=$1; what=$2; mode=$3
engines="quickexpr evalexpr fasteval fasteval-unsafe meval exmex rhai cel zen"
printf "%-7s" $what; for e in $engines; do printf "%17s" $e; done; echo
ir() { valgrind --tool=callgrind --callgrind-out-file=/dev/null $bin $1 $2 $what $3 2>&1 | sed -n 's/.*Collected : //p'; }
for c in tiny four hypot long ints cmp rule roles; do printf "%-7s" $c
  for e in $engines; do
    if [ "$mode" = ir ]; then a=$(ir $e $c 100); b=$(ir $e $c 1100); [ -n "$a" ] && [ "$a" != "$b" ] && printf "%17s" $(((b-a)/1000)) || printf "%17s" -
    else r=$($bin $e $c $what 2>/dev/null); printf "%17s" "${r:--}"; fi
  done; echo; done
