#!/usr/bin/env python3
"""Measure the installed NoSpace process; uses existing config and restores visible workspaces.
Build probe.m as an optimized dylib, then run this script with --library and --output.
Synthetic Option-key down -> WindowServer geometry is NOT physical key -> display scanout.
CPU percentages are fractions of one core. Memory units in raw output are bytes.
"""
import argparse
import ctypes as C
import json
import math
import os
from pathlib import Path
import socket
import signal
import statistics
import struct
import subprocess
import threading
import time

CLOCK = time.perf_counter
KEYS = {'1':18,'2':19,'3':20,'4':21,'Q':12,'W':13,'E':14,'R':15,'A':0,'S':1,'D':2,'Z':6,'X':7,'C':8,'V':9}

class Client:
    def __init__(self):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(5)
        self.sock.connect(f'/tmp/alexyavo.nospace-{os.environ["USER"]}.sock')
        self.sock.sendall(struct.pack('<I', 1))
        assert self.read(4) == struct.pack('<I', 1)
    def read(self, n):
        result = b''
        while len(result) < n:
            block = self.sock.recv(n-len(result))
            if not block: raise EOFError('NoSpace disconnected')
            result += block
        return result
    def send(self, args):
        data = json.dumps(dict(args=args, stdin='', windowId=None, workspace=None)).encode()
        self.sock.sendall(struct.pack('<I',len(data))+data)
    def receive(self):
        return json.loads(self.read(struct.unpack('<I', self.read(4))[0]))
    def command(self, *args):
        self.send(list(args)); ans = self.receive()
        if ans['exitCode']: raise RuntimeError(ans)
        return ans['stdout'].strip()
    def close(self):
        try: self.sock.shutdown(socket.SHUT_RDWR)
        except OSError: pass
        self.sock.close()

class Probe:
    def __init__(self, path):
        self.lib = C.CDLL(str(path))
        self.lib.perf_stats.argtypes = [C.c_int, C.POINTER(C.c_double)]
        self.lib.perf_rects.argtypes = [C.POINTER(C.c_uint32), C.c_int, C.POINTER(C.c_double)]
        self.lib.perf_key.argtypes = [C.c_int,C.c_int]
        self.lib.perf_restore_cursor.argtypes = [C.c_double,C.c_double]
        self.lib.perf_focused_window.restype = C.c_uint32
        self.lib.perf_prepare_direct.argtypes = [C.c_int, C.POINTER(C.c_uint32)]
        self.lib.perf_direct_switch.argtypes = [C.c_int, C.POINTER(C.c_double)]
    def stats(self, pid):
        out=(C.c_double*7)()
        if self.lib.perf_stats(pid,out): raise RuntimeError(f'Cannot sample pid {pid}')
        return dict(zip(['user_s','system_s','footprint_bytes','resident_bytes','wakeups','write_bytes','threads'],out))
    def rects(self, ids):
        ids=list(ids); out=(C.c_double*(4*len(ids)))()
        n=self.lib.perf_rects((C.c_uint32*len(ids))(*ids),len(ids),out)
        if n != len(ids): raise RuntimeError(f'Window disappeared: {n}/{len(ids)}')
        return {str(w): list(out[i*4:i*4+4]) for i,w in enumerate(ids)}
    def cursor(self):
        out=(C.c_double*2)(); self.lib.perf_cursor(out); return list(out)

def percentile(xs, p):
    xs=sorted(xs)
    return xs[max(0, math.ceil(len(xs)*p)-1)] if xs else None

def summarize(xs):
    return dict(n=len(xs),median=statistics.median(xs),p95=percentile(xs,.95),p99=percentile(xs,.99),min=min(xs),max=max(xs)) if xs else {}

def idle(probe,pid,seconds):
    start=CLOCK(); samples=[dict(t=0,**probe.stats(pid))]
    for i in range(seconds):
        time.sleep(1); samples.append(dict(t=CLOCK()-start,**probe.stats(pid)))
    first,last=samples[0],samples[-1]
    return dict(seconds=last['t'],cpu_pct=100*(last['user_s']+last['system_s']-first['user_s']-first['system_s'])/last['t'],
                wakeups_per_second=(last['wakeups']-first['wakeups'])/last['t'],
                footprint_bytes=summarize([r['footprint_bytes'] for r in samples]),
                resident_bytes=summarize([r['resident_bytes'] for r in samples]),samples=samples)

def same_rects(actual,expected):
    return all(all(abs(a-b)<=1 for a,b in zip(actual[w],r)) for w,r in expected.items())

def measure(probe, pid, count, pairs, output, idle_seconds, before_trials=None, after_trials=None, pause_seconds=.25, direct=False):
    client=Client()
    windows=json.loads(client.command('list-windows','--all','--format','%{window-id} %{workspace} %{app-name} %{app-pid}','--json'))
    # Do not store window titles in the benchmark artifact.
    windows=[{k:v for k,v in w.items() if k in ('window-id','workspace','app-name','app-pid')} for w in windows]
    workspaces=client.command('list-workspaces','--all','--format','%{workspace}|%{monitor-name}|%{workspace-is-visible}')
    bindings=json.loads(client.command('config','--get','mode.main.binding','--json'))
    monitor_by_ws={row.split('|')[0]:row.split('|')[1] for row in workspaces.splitlines()}
    for a,b in pairs:
        if monitor_by_ws.get(a)!=monitor_by_ws.get(b):
            raise RuntimeError('Each pair must share a monitor')
        for ws in (a,b):
            if ws not in KEYS or bindings.get('alt-'+ws.lower()) not in ('workspace '+ws,'workspace --cycle-windows '+ws):
                raise RuntimeError('Shortcut must contain only the expected workspace command: '+ws)
    original_ws=client.command('list-workspaces','--focused')
    original_window=client.command('list-windows','--focused','--format','%{window-id}')
    visible=[r.split('|')[0] for r in workspaces.splitlines() if r.endswith('|true')]
    visible_monitors=[r.split('|')[:2] for r in client.command('list-workspaces','--all','--format','%{workspace}|%{monitor-id}|%{workspace-is-visible}').splitlines() if r.endswith('|true')]
    cursor=probe.cursor()
    version=subprocess.check_output([os.path.expanduser('~/.local/bin/nospace'),'--version'],text=True,stderr=subprocess.DEVNULL).strip()
    data=dict(version=version,windows=windows,workspaces=workspaces,original_ws=original_ws,original_window=original_window,visible=visible,
              pid=pid,direct_AX_floor=direct,started=time.strftime('%Y-%m-%dT%H:%M:%S%z'),trials=[],calibration={},events=[])
    all_ids=[w['window-id'] for w in windows]
    data['original_rects']=probe.rects(all_ids)
    def save(): output.write_text(json.dumps(data,indent=2)+'\n')
    save()
    subscriber=None
    events=[]
    pressed_key=None
    try:
        print('Sampling baseline...',flush=True)
        time.sleep(3)
        data['idle']=idle(probe,pid,idle_seconds); save()
        if not pairs: return data
        if probe.lib.perf_permissions() != 3: raise RuntimeError('Existing accessibility/event-posting permission is required')
        subscriber=Client(); subscriber.sock.settimeout(None); subscriber.send(['subscribe','--no-send-initial','binding-triggered','focused-workspace-changed'])
        def read_events():
            while True:
                try:
                    event=subscriber.receive(); t=CLOCK()
                    events.append(dict(t=t,**event))
                except (OSError,EOFError): return
        threading.Thread(target=read_events,daemon=True).start()
        durations=[]
        for _ in range(100):
            t=CLOCK(); probe.rects(all_ids); durations.append((CLOCK()-t)*1000)
        data['probe_ms']=summarize(durations)
        for a,b in pairs:
            print(f'Calibrating {a} <-> {b}',flush=True)
            expected={}
            expected_focus={}
            selected=[w['window-id'] for w in windows if w['workspace'] in (a,b)]
            if not selected: raise RuntimeError(f'No windows in {a}/{b}')
            # Four visits warm apps and allow stable final layouts to be observed.
            for ws in [a,b,a,b]:
                # Use the same keyboard-event route for calibration and timed trials.
                probe.lib.perf_key(KEYS[ws],1);time.sleep(.02)
                probe.lib.perf_key(KEYS[ws],0);time.sleep(.6)
                expected[ws]=probe.rects(selected)
                if client.command('list-workspaces','--focused')!=ws:
                    raise RuntimeError('Shortcut did not select calibration workspace: '+ws)
                expected_focus[ws]=int(client.command('list-windows','--focused','--format','%{window-id}'))
                deadline=CLOCK()+2
                while CLOCK()<deadline:
                    actual_focus=probe.lib.perf_focused_window()
                    if actual_focus==expected_focus[ws]:break
                    time.sleep(.02)
                else:raise RuntimeError(f'Native focus did not settle during calibration: {ws}, expected {expected_focus[ws]}, actual {actual_focus}')
            if same_rects(expected[a],expected[b]): raise RuntimeError('Pair has no visible geometry change')
            data['calibration'][f'{a}-{b}']=expected
            if direct:
                assert len(selected)==2 and len({w['app-pid'] for w in windows if w['window-id'] in selected})==1
                assert all(expected[a][str(w)][2:]==expected[b][str(w)][2:] for w in selected), 'Direct floor only supports position changes'
                app_pid=next(w['app-pid'] for w in windows if w['window-id']==selected[0])
                assert probe.lib.perf_prepare_direct(app_pid,(C.c_uint32*2)(*selected))==0
            if direct:os.kill(pid,signal.SIGSTOP)
            if before_trials:before_trials()
            before=probe.stats(pid); started=CLOCK()
            for i in range(count):
                target=a if i%2==0 else b
                start_event=len(events)
                pressed_key=None if direct else KEYS[target]
                t0=CLOCK()
                if direct:
                    points=[x for w in selected for x in expected[target][str(w)][:2]]
                    assert probe.lib.perf_direct_switch(selected.index(expected_focus[target]),(C.c_double*4)(*points))==0
                else:probe.lib.perf_key(pressed_key,1)
                release=direct; complete=None; first_move=None; previous_poll=t0; gap=[]
                source=b if target==a else a
                lower_ms=0
                while CLOCK()-t0<2:
                    now=CLOCK()
                    if not release and now-t0>=.020:
                        probe.lib.perf_key(KEYS[target],0); release=True
                    read_start=CLOCK()
                    actual=probe.rects(selected); now=CLOCK()
                    gap.append((now-previous_poll)*1000); previous_poll=now
                    if first_move is None and not same_rects(actual,expected[source]): first_move=(now-t0)*1000
                    if same_rects(actual,expected[target]): complete=(now-t0)*1000; break
                    lower_ms=(read_start-t0)*1000
                    time.sleep(.001)
                if not release: probe.lib.perf_key(KEYS[target],0)
                focus_confirmed=None
                focus_check_started=(CLOCK()-t0)*1000
                while CLOCK()-t0<2:
                    if probe.lib.perf_focused_window()==expected_focus[target]:
                        focus_confirmed=(CLOCK()-t0)*1000; break
                    time.sleep(.002)
                time.sleep(pause_seconds)
                trial=dict(pair=f'{a}-{b}',target=target,geometry_ms=complete,geometry_lower_ms=lower_ms,first_move_ms=first_move,poll_gap_ms=summarize(gap))
                trial.update(focus_check_started_ms=focus_check_started,focus_confirmed_ms=focus_confirmed)
                relevant=[e for e in events[start_event:] if e['t']>=t0]
                for name,field,value in [('binding-triggered','binding','alt-'+target.lower()),('focused-workspace-changed','workspace',target)]:
                    matching=[e for e in relevant if e.get('_event')==name and e.get(field)==value]
                    trial[name+'_ms']=(matching[0]['t']-t0)*1000 if matching else None
                data['trials'].append(trial)
                if complete is None or focus_confirmed is None:
                    trial['actual_rects']=actual
                    trial['actual_workspace']=client.command('list-workspaces','--focused')
                    save(); raise RuntimeError(f'Geometry or native focus timeout: {trial}')
                if (i+1)%10==0: print(f'{a}-{b}: {i+1}/{count}, latest {complete:.1f} ms',flush=True)
            after=probe.stats(pid); elapsed=CLOCK()-started
            data.setdefault('active',{})[f'{a}-{b}']=dict(seconds=elapsed,before=before,after=after,
                cpu_ms_per_switch=1000*(after['user_s']+after['system_s']-before['user_s']-before['system_s'])/count)
            save()
            if after_trials:after_trials()
            if direct:os.kill(pid,signal.SIGCONT)
        data['events']=events
    finally:
        if after_trials:after_trials()
        if direct:os.kill(pid,signal.SIGCONT)
        if pressed_key is not None: probe.lib.perf_key(pressed_key,0)
        for ws,monitor in visible_monitors:
            client.command('focus-monitor',monitor)
            client.command('summon-workspace',ws)
        client.command('workspace',original_ws)
        if original_window: client.command('focus','--window-id',original_window)
        probe.lib.perf_restore_cursor(*cursor)
        time.sleep(.8)
        data['restored_rects']=probe.rects(all_ids)
        data['restored_geometry_matches']=same_rects(data['restored_rects'],data['original_rects'])
        data['restored_workspace']=client.command('list-workspaces','--focused')
        save()
        if subscriber: subscriber.close()
        client.close()
    for pair in sorted({t['pair'] for t in data['trials']}):
        selected=[t for t in data['trials'] if t['pair']==pair]
        print(pair,json.dumps({k:summarize([t[k] for t in selected if t.get(k) is not None]) for k in ('geometry_ms','first_move_ms','binding-triggered_ms','focused-workspace-changed_ms')}),flush=True)
    return data

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--library',type=Path,required=True)
    p.add_argument('--output',type=Path,required=True)
    p.add_argument('--count',type=int,default=40)
    p.add_argument('--idle-seconds',type=int,default=30)
    p.add_argument('--pairs',default='Z:Q,3:A,W:2')
    args=p.parse_args()
    if args.count < 1 or args.idle_seconds < 1:
        p.error('--count and --idle-seconds must be positive')
    def interrupted(signum, frame): raise KeyboardInterrupt()
    signal.signal(signal.SIGTERM, interrupted)
    pid=int(subprocess.check_output(['pgrep','-x','nospace'],text=True).strip())
    measure(Probe(args.library),pid,args.count,[s.split(':') for s in args.pairs.split(',') if s],args.output,args.idle_seconds)
