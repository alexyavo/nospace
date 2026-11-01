#!/bin/bash
# Build the measurement probes and disposable window fixture, without changing NoSpace.
set -euo pipefail
src_dir="$(cd "$(dirname "$0")" && pwd)"
perf_dir="${1:-/tmp/nospace-perf}"
mkdir -p "$perf_dir/WindowFixture.app/Contents/MacOS" "$perf_dir/module-cache"
xcrun clang -O2 -fobjc-arc -dynamiclib -framework AppKit -framework ApplicationServices \
    "$src_dir/probe.m" -o "$perf_dir/probe.dylib"
xcrun swiftc -O -module-cache-path "$perf_dir/module-cache" \
    "$src_dir/fixture.swift" -o "$perf_dir/WindowFixture.app/Contents/MacOS/WindowFixture"
cat > "$perf_dir/WindowFixture.app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.nospace.perf-fixture</string>
<key>CFBundleName</key><string>NoSpace Benchmark</string>
<key>CFBundleExecutable</key><string>WindowFixture</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
printf 'Built benchmark tools in %s\n' "$perf_dir"
