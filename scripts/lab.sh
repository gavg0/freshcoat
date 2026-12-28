#!/bin/zsh
# Tries a page in a window of its own, driven by commands instead of a mouse. Works for every crate with an examples/lab.rs,
# which is called <crate>-lab in its Cargo.toml: `scripts/lab.sh studio start`. The commands are listed in crates/ui/src/lab/drive.rs.
#
#   lab.sh <crate> start [size]           builds it and opens it behind everything else, 1440x900 unless told otherwise
#   lab.sh <crate> do "click 40 40" ...   sends commands
#   lab.sh <crate> snap name [count gap]  has it write its own frame, once or that many times so many seconds apart
#   lab.sh <crate> pace seconds ...       sends commands and prints how even the frames of the next seconds were
#   lab.sh <crate> log                    what it said so far
#   lab.sh <crate> stop
#
# Everything it writes lies in target/lab/<crate>. FRESHCOAT_LAB_EXAMPLE=film opens the example named film instead, which lies in
# target/lab/<crate>-film. FRESHCOAT_LAB_NAME=mine takes target/lab/mine-<crate>, for two labs of one crate at once.
set -e
ROOT=${0:A:h:h}
CRATE=${${1:-}#freshcoat-}
[[ -n $CRATE && -d $ROOT/crates/$CRATE ]] || { sed -n '2,13p' $0; exit 1 }
EXAMPLE=${FRESHCOAT_LAB_EXAMPLE:-$CRATE-lab}
LAB=$ROOT/target/lab/${FRESHCOAT_LAB_NAME:+$FRESHCOAT_LAB_NAME-}$CRATE
[[ $EXAMPLE == $CRATE-lab ]] || LAB=$LAB-$EXAMPLE
PACKAGE=freshcoat-$CRATE
[[ $CRATE == app ]] && PACKAGE=freshcoat
mkdir -p $LAB/shots $LAB/support
send() { for line in "$@"; do print -r -- "$line" >> $LAB/commands; done }
# The number in an old pid file may be another program by now.
is_open() { [[ -f $LAB/pid && $(ps -o comm= -p $(<$LAB/pid) 2>/dev/null) == $LAB/lab ]] }
need_open() { is_open || { print -u2 "$CRATE is not open: lab.sh $CRATE start"; tail -5 $LAB/log 2>/dev/null >&2; exit 1 } }

case ${2:-} in
  start)
    # From here, or rustup takes another compiler than the pinned one and builds everything a second time.
    cd $ROOT
    cargo build --quiet -p $PACKAGE --example $EXAMPLE
    $0 $CRATE stop
    : > $LAB/commands; : > $LAB/photos
    # A copy goes on running while the next one is built. A new file each time: macOS kills a program whose file was written
    # over.
    rm -f $LAB/lab; cp $ROOT/target/debug/examples/$EXAMPLE $LAB/lab
    FRESHCOAT_LAB=$LAB FRESHCOAT_SUPPORT_DIR=$LAB/support nohup $LAB/lab -NSAppSleepDisabled YES > $LAB/log 2>&1 &
    print $! > $LAB/pid
    sleep 1.5
    [[ -n ${3:-} ]] && send "size ${3%x*} ${3#*x}"
    need_open; print "open, pid $(<$LAB/pid)" ;;
  stop) if is_open; then kill $(<$LAB/pid) 2>/dev/null || true; sleep 0.3; fi; rm -f $LAB/pid ;;
  do) need_open; send "${@:3}" ;;
  snap)
    need_open
    name=${3:-shot}; count=${4:-1}; gap=${5:-0.1}
    last=$LAB/shots/$name.png
    (( count > 1 )) && last=$LAB/shots/$name-$(printf %02d $((count - 1))).png
    rm -f $last
    print -r -- "$name $count $gap" >> $LAB/photos
    # Its frames are written in the background, the last one last.
    for ((i = 0; i < 20 * (10 + count * gap); i++)); do [[ -f $last ]] && break; sleep 0.05; done
    [[ -f $last ]] || { print -u2 "no picture came"; tail -5 $LAB/log >&2; exit 1 }
    print $last ;;
  pace)
    need_open
    send stats "${@:4}"; sleep $3; send stats; sleep 0.4
    grep '^stats' $LAB/log | tail -1 ;;
  log) cat $LAB/log ;;
  *) sed -n '2,13p' $0; exit 1 ;;
esac
