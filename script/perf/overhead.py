#!/usr/bin/env python3
"""Controlled marginal cost experiment on the running app.
Adds only windows owned by fixture.swift. Uses empty E as staging and temporary workspaces.
Run after measure.py, never concurrently with its latency experiment.
"""
import argparse
import json
from pathlib import Path
import signal
import subprocess
import time
from measure import Client,Probe,idle,measure,summarize,CLOCK,same_rects

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--library',type=Path,required=True)
p.add_argument('--fixture',type=Path,required=True)
p.add_argument('--output',type=Path,required=True)
a=p.parse_args()
def interrupted(signum, frame): raise KeyboardInterrupt()
signal.signal(signal.SIGTERM, interrupted)
probe=Probe(a.library)
pid=int(subprocess.check_output(['pgrep','-x','nospace'],text=True).strip())
c=Client()
original_ws=c.command('list-workspaces','--focused')
original_window=c.command('list-windows','--focused','--format','%{window-id}')
original_visible=c.command('list-workspaces','--all','--format','%{workspace}|%{workspace-is-visible}')
visible=[s.split('|')[0] for s in original_visible.splitlines() if s.endswith('|true')]
original_windows=c.command('list-windows','--all','--format','%{window-id}')
original_ids=[int(s) for s in original_windows.splitlines()]
original_rects=probe.rects(original_ids)
cursor=probe.cursor()
assert c.command('list-windows','--workspace','E','--count')=='0', 'Staging workspace E must be empty'
assert 'NoSpaceBench' not in original_visible, 'Temporary workspace names already exist'
control=a.output.with_suffix('.control'); control.write_text('0')
result={'pid':pid,'stages':[],'original_ws':original_ws,'original_window':original_window,'original_visible':visible,'original_rects':original_rects}
fixture=None

def save(): a.output.write_text(json.dumps(result,indent=2)+'\n')
def restore():
    for ws in visible: c.command('workspace',ws)
    c.command('workspace',original_ws)
    if original_window: c.command('focus','--window-id',original_window)
    probe.lib.perf_restore_cursor(*cursor)

def windows():
    rows=c.command('list-windows','--all','--format','%{window-id} %{app-pid} %{workspace}','--json')
    return json.loads(rows)

def stage(name,latency=False):
    print('Stage',name,flush=True)
    restore()
    rows=windows()
    count_ws=int(c.command('list-workspaces','--all','--count'))
    time.sleep(4)
    s=dict(name=name,windows=len(rows),workspaces=count_ws,fixture_windows=sum(w['app-pid']==fixture.pid for w in rows) if fixture else 0)
    s['idle']=idle(probe,pid,12)
    # One no-op still exercises NoSpace's normal light + scheduled heavy refresh path.
    before=probe.stats(pid); start=CLOCK(); roundtrips=[]
    for _ in range(40):
        t=CLOCK(); c.command('true'); roundtrips.append((CLOCK()-t)*1000); time.sleep(.1)
    time.sleep(.5)
    after=probe.stats(pid)
    s['refresh']=dict(roundtrip_ms=summarize(roundtrips),cpu_ms_per_command=1000*(after['user_s']+after['system_s']-before['user_s']-before['system_s'])/40,
                      seconds=CLOCK()-start,active_footprint_bytes=after['footprint_bytes'])
    time.sleep(3)
    vmmap=subprocess.check_output(['vmmap','-summary',str(pid)],text=True)
    a.output.with_name(a.output.stem+'-'+name+'-vmmap.txt').write_text(vmmap)
    # Keep the exact malloc-zone line: allocated bytes can differ from resident high-water pages.
    s['malloc_zone']=[line for line in vmmap.splitlines() if line.startswith('DefaultMallocZone_')]
    if latency:
        out=a.output.with_name(a.output.stem+'-'+name+'-latency.json')
        d=measure(probe,pid,30,[['Z','Q']],out,5)
        s['latency_geometry_ms']=summarize([t['geometry_ms'] for t in d['trials'] if t['geometry_ms'] is not None])
    result['stages'].append(s); save()
    print(json.dumps({k:v for k,v in s.items() if k not in ('idle',)}),flush=True)

def set_count(n):
    c.command('workspace','E')
    control.write_text(str(n))
    deadline=CLOCK()+15
    while CLOCK()<deadline:
        time.sleep(.3)
        rows=[w for w in windows() if w['app-pid']==fixture.pid]
        if len(rows)==n: break
    else: raise RuntimeError(f'Fixture registration timeout {len(rows)}/{n}')
    for w in rows:
        c.command('move-node-to-workspace','--window-id',str(w['window-id']),'NoSpaceBench0')
    restore()
    return rows

save()
try:
    stage('baseline')
    fixture=subprocess.Popen([str(a.fixture),str(control)],stdout=a.output.with_suffix('.fixture.log').open('w'),stderr=subprocess.STDOUT)
    time.sleep(2)
    result['fixture_pid']=fixture.pid
    stage('app_0')
    set_count(1); stage('windows_1')
    set_count(8); stage('windows_8')
    rows=set_count(32); stage('windows_32_compact',True)
    for i,w in enumerate(rows): c.command('move-node-to-workspace','--window-id',str(w['window-id']),f'NoSpaceBench{i}')
    stage('windows_32_spread',True)
    for w in rows: c.command('move-node-to-workspace','--window-id',str(w['window-id']),'NoSpaceBench0')
    stage('windows_32_recompact')
    set_count(0); stage('app_0_after')
finally:
    control.write_text('quit')
    if fixture:
        try: fixture.wait(timeout=5)
        except subprocess.TimeoutExpired: fixture.terminate(); fixture.wait(timeout=5)
    restore(); time.sleep(2)
    result['restored_rects']=probe.rects(original_ids)
    result['restored_geometry_matches']=same_rects(result['restored_rects'],original_rects)
    result['remaining_fixture_windows']=[w for w in windows() if fixture and w['app-pid']==fixture.pid]
    result['remaining_workspaces']=c.command('list-workspaces','--all')
    save()
    c.close()
