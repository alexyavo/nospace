#!/usr/bin/env python3
"""Summarize raw measurement JSON; preserve endpoint names and per-run conditions."""
import argparse
import json
from pathlib import Path
from measure import summarize

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('runs', nargs='+', type=Path)
p.add_argument('--output', required=True, type=Path)
a = p.parse_args()
results = {}
for path in a.runs:
    data = json.loads(path.read_text())
    if not data.get('trials'):
        continue
    pairs = {}
    for pair in sorted({row['pair'] for row in data['trials']}):
        rows = [row for row in data['trials'] if row['pair'] == pair]
        pairs[pair] = {
            key: summarize([row[key] for row in rows if row.get(key) is not None])
            for key in ['geometry_ms', 'geometry_lower_ms', 'focus_confirmed_ms', 'first_move_ms',
                        'binding-triggered_ms', 'focused-workspace-changed_ms']
        }
        pairs[pair]['cpu_ms_per_switch'] = data.get('active', {}).get(pair, {}).get('cpu_ms_per_switch')
    results[path.stem] = dict(
        windows=len(data['windows']), workspaces=len(data['workspaces'].splitlines()),
        direct_AX_floor=data.get('direct_AX_floor', False), pairs=pairs,
        idle_cpu_pct_one_core=data['idle']['cpu_pct'],
        idle_footprint_MiB=data['idle']['footprint_bytes']['median'] / 2**20,
        restored_geometry_matches=data.get('restored_geometry_matches'),
    )
a.output.write_text(json.dumps(results, indent=2) + '\n')
