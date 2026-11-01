NoSpace live performance experiments

These scripts switch the real desktop and create disposable AppKit windows. Run
one experiment at a time in an otherwise idle session. Keep builds and CPU
profilers out of latency comparison runs. The candidate controller restores the
installed manager, persisted state, monitor assignments, focus, and cursor.

Requirements: macOS, local Xcode/Command Line Tools, Python 3.11+, the installed
nospace CLI at ~/.local/bin/nospace, and existing Accessibility/event-posting
permission. The current harness uses the alexyavo.nospace socket and validates
the configured Option-key workspace bindings before posting events. Z/Q are the
default same-app pair; W/2 can test cross-app switching. Customize --pairs for
your desktop. E must be empty for the disposable-window experiments.

Build probes:
  bash script/perf/build.sh /tmp/nospace-perf

Build a comparable production binary (finish the build before measuring):
  DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift build \
    -c release --product AeroSpaceApp --disable-sandbox

Keep a copy of the unmodified binary before making changes. Do not compare a
swift-test-enabled executable against a production executable as the final A/B.
The repository's supported packaging process is still required for distribution.

Normal latency, hidden windows compacted/spread, and a cleanup control:
  python3 script/perf/run_candidate.py \
    --binary .build/out/Products/Release/AeroSpaceApp \
    --output /tmp/nospace-perf/comparison.json --count 40 --hidden-windows 32

Empty workspace scaling:
  python3 script/perf/run_candidate.py \
    --binary .build/out/Products/Release/AeroSpaceApp \
    --output /tmp/nospace-perf/empty.json --count 40 --extra-workspaces 256

Optional controls:
  --stall-hidden suspends only the disposable hidden app during timed trials.
  --direct-floor suspends the candidate during timed trials and directly moves
    two already-sized windows belonging to the same app. This measures an AX/OS
    control, not shortcut latency. It excludes key dispatch and NoSpace work.
  --native-hide-control (with --direct-floor --hidden-windows) compares offscreen
    parking with NSApplication.hide while keeping the fixture windows alive.
  --pause-seconds changes the quiet period between completed trials (default .25).

CPU/AX attribution:
  Add --trace to run_candidate.py. Instruments records the first 35 seconds of the first stage. Choose a
  trial count that fits; check the recorded hotkey count before interpreting it.
  python3 script/perf/export_trace.py /tmp/nospace-perf/comparison.trace
  python3 script/perf/analyze_trace.py /tmp/nospace-perf/comparison

Trace bundles and raw XML can contain private process environments. Keep them
local; commit the small analyzer summary instead. Never print the complete TOC.

Summary:
  python3 script/perf/summarize_runs.py /tmp/nospace-perf/comparison*.json \
    --output /tmp/nospace-perf/summary.json

Endpoints and limits:
- geometry_ms: timestamp before CGEventPost to the first WindowServer snapshot
  where every incoming/outgoing window matches the calibrated target bounds.
- geometry_lower_ms / poll_gap_ms: capture polling uncertainty and scheduling gaps.
- focus_confirmed_ms: an upper bound measured after geometry, when the foreground
  app's AXFocusedWindow has the expected window ID. It is not the exact instant
  focus changed. The probe uses a synchronous foreground PID query because this
  Python host does not pump AppKit's NSWorkspace cache, and the system-wide AX
  focused-application attribute returns no value for some apps on this machine.
- Synthetic keyboard injection is not physical-key-to-photon latency. No display
  scanout/camera endpoint is measured. CPU time sums all process threads; CPU
  percentages refer to one core. Footprint covers NoSpace, not managed apps or
  WindowServer. Fixtures and titles are not part of NoSpace's process memory.

run_candidate.py temporarily selects an unconfigured binding mode to release the
installed manager's hotkeys, suspends it, and moves its socket aside. The candidate
uses a config copy with startup shell commands disabled. Cleanup resumes the
installed process and restores the socket/configured mode. SIGTERM is handled as
KeyboardInterrupt so ordinary termination runs finally; force-killing the
controller prevents cleanup. Confirm the restoration JSON and that only the
installed process remains after a run. Its asynchronous native focus requires
settling between monitor restoration commands.

The older overhead.py measures marginal memory/CPU overhead on the installed
process. It expects the same empty E staging workspace and disposable fixture.
