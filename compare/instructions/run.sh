#!/usr/bin/env bash
# instructions for one compile and one evaluation of each case: ir.sh <binary>
bin=$1; ir() { valgrind --tool=callgrind --callgrind-out-file=/dev/null $bin $1 $2 $3 2>&1 | sed -n 's/.*Collected : //p'; }
printf "%-10s %10s %10s\n" case compile eval
for c in $($bin); do for w in compile eval; do n=1000; case $c in small300|chain|deep) n=20;; match|replace) [ $w = compile ] && n=20;; esac
 a=$(ir $c $w 100); b=$(ir $c $w $((100+n))); r[${#r[@]}]=$(((b-a)/n)); done; printf "%-10s %10s %10s\n" $c ${r[0]} ${r[1]}; r=(); done
