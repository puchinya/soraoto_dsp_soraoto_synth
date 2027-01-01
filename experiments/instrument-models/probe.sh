#!/bin/sh
# Measures the winds side by side: ./probe.sh [kind ...]
S=${TMPDIR:-/tmp}/instrument-models; mkdir -p "$S"
run() { ./target/release/probe_wind "$1" "$2" > "$S/$1.txt" 2>&1 & }
want="$*"
while read -r k n; do case " $want " in "  "|*" $k "*) run "$k" "$n"; list="$list $k";; esac; done <<L
Clarinet 50,58,67,74,84
AltoSax 49,58,70,80
TenorSax 44,53,65,75
Oboe 58,67,76,86
Bassoon 34,43,55,67
Flute 60,69,76,88
Piccolo 74,84,96
Recorder 72,79,88
Shakuhachi 62,69,77
PanFlute 67,76,86
Trumpet 54,62,70,79
Trombone 40,50,58,67
Horn 41,53,65,74
Tuba 28,36,46,55
Pipe 36,60,84
StoppedPipe 36,60,84
L
wait
for k in $list; do echo "== $k"; cut -c1-140 "$S/$k.txt"; done
