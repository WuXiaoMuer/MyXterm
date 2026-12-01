#!/bin/sh
# The benchmark's RDP session (installed as xrdp's startwm.sh). No window manager: keyboard focus follows the
# pointer. The workload changes when tests/gfx_bench.rs creates a control file in /ctl/<user>/:
#   (start) a static xterm with a shell prompt: the idle phase, and the key presses of the latency phase;
#   text    a second xterm on top, scrolling 100 lines a second;
#   video   that xterm closes; ffplay shows a 1280x720 30 fps test pattern (testsrc2) at the top left;
#   end     everything stops and the session ends.
C="/ctl/$(id -un)"
xterm -geometry 120x40+0+0 &
until [ -e "$C/text" ]; do sleep 0.2; done
xterm -geometry 120x40+0+0 -e /bin/sh /bench/scroll.sh "$C/video" &
until [ -e "$C/video" ]; do sleep 0.2; done
SDL_AUDIODRIVER=dummy SDL_VIDEODRIVER=x11 SDL_RENDER_DRIVER=software \
  ffplay -loglevel error -an -noborder -left 0 -top 0 -f lavfi -i testsrc2=size=1280x720:rate=30 &
until [ -e "$C/end" ]; do sleep 0.2; done
kill $(jobs -p) 2>/dev/null || true
