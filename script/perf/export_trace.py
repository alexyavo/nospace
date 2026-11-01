#!/usr/bin/env python3
"""Export CPU/signpost tables from a local Instruments trace for analyze_trace.py.
The trace and XML can contain private process data; retain only the summary in git.
"""
import argparse
import os
from pathlib import Path
import subprocess

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('trace', type=Path)
a = p.parse_args()
env = dict(os.environ, DEVELOPER_DIR='/Applications/Xcode.app/Contents/Developer')
for schema, suffix in [('os-signpost', 'signposts'), ('time-profile', 'cpu')]:
    output = a.trace.with_name(a.trace.stem + '-' + suffix + '.xml')
    subprocess.run([
        'xcrun', 'xctrace', 'export', '--input', str(a.trace),
        '--xpath', f'/trace-toc/run[@number="1"]/data/table[@schema="{schema}"]',
        '--output', str(output),
    ], env=env, check=True)
    print(output)
