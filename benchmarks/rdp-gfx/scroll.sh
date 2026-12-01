#!/bin/sh
# Prints 100 lines a second (one every 10 ms) until the file named by $1 exists.
i=0
while [ ! -e "$1" ]; do
  i=$((i + 1))
  echo "$i The quick brown fox jumps over the lazy dog 0123456789 $(date +%T.%N)"
  sleep 0.01
done
