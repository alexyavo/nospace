#!/usr/bin/env python3
"""Temporarily test a separate Release executable, keeping the installed server available.
The installed app's hotkeys are released, then it is suspended; finally restores it.
The candidate uses a copy of the user's config with startup shell commands disabled.
"""
import argparse,hashlib,json,os,re,signal,subprocess,time,tomllib
from pathlib import Path
from measure import Client,Probe,measure,same_rects

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--output',type=Path,required=True)
p.add_argument('--count',type=int,default=40)
p.add_argument('--pairs',default='Z:Q')
p.add_argument('--hidden-windows',type=int,default=0)
p.add_argument('--trace',action='store_true')
p.add_argument('--stall-hidden',action='store_true')
p.add_argument('--extra-workspaces',type=int,default=0)
p.add_argument('--direct-floor',action='store_true')
p.add_argument('--pause-seconds',type=float,default=.25)
p.add_argument('--native-hide-control',action='store_true')
p.add_argument('--library',type=Path,default=Path('/tmp/nospace-perf/probe.dylib'))
a=p.parse_args()
if a.native_hide_control and not (a.direct_floor and a.hidden_windows):p.error('--native-hide-control requires --direct-floor and --hidden-windows')
def interrupted(signum,frame): raise KeyboardInterrupt()
signal.signal(signal.SIGTERM,interrupted)
a.output.parent.mkdir(parents=True,exist_ok=True)
probe=Probe(a.library)
old=Client()
old_pid=int(subprocess.check_output(['pgrep','-x','nospace'],text=True).strip())
original_mode=old.command('list-modes','--current')
original_ws=old.command('list-workspaces','--focused')
original_window=old.command('list-windows','--focused','--format','%{window-id}')
visible=[r.split('|')[:2] for r in old.command('list-workspaces','--all','--format','%{workspace}|%{monitor-id}|%{workspace-is-visible}').splitlines() if r.endswith('|true')]
occupied=sorted(set(old.command('list-windows','--all','--format','%{workspace}').splitlines()))
ids=[int(x)for x in old.command('list-windows','--all','--format','%{window-id}').splitlines()]
rects=probe.rects(ids);cursor=probe.cursor()
config_path=Path(old.command('config','--config-path'))
config=config_path.read_text()
config=re.sub(r'(?ms)^after-startup-command\s*=\s*\[.*?^\]', 'after-startup-command = []', config)
config=re.sub(r'^after-startup-command\s*=.*$', 'after-startup-command = []',config,flags=re.M)
if a.extra_workspaces:
 names=tomllib.loads(config).get('persistent-workspaces',[])+[f'NoSpaceEmpty{i}' for i in range(a.extra_workspaces)]
 replacement='persistent-workspaces = '+json.dumps(names)
 config,n=re.subn(r'(?ms)^persistent-workspaces\s*=\s*\[.*?\]',lambda _:replacement,config)
 if not n:config=replacement+'\n'+config
 if tomllib.loads(config)['persistent-workspaces']!=names:raise RuntimeError('Cannot prepare persistent workspace stress config')
config_copy=a.output.with_suffix('.toml'); config_copy.write_text(config)
socket=Path(f'/tmp/alexyavo.nospace-{os.environ["USER"]}.sock')
saved=socket.with_name(socket.name+f'.profile-{os.getpid()}')
candidate=None; fixture=None; recorder=None; renamed=False; paused=False; suspended=False
state_path=Path.home()/'Library/Application Support/nospace/state.json'
state_backup=state_path.read_bytes() if state_path.exists() else None
summary=dict(binary=str(a.binary.resolve()),binary_sha256=hashlib.sha256(a.binary.read_bytes()).hexdigest(),original_ws=original_ws,visible=visible,original_window=original_window,original_rects=rects)
try:
 print('Pausing installed NoSpace for candidate test',flush=True)
 # An unconfigured mode has no keybindings. Unlike enable off, it does not unhide
 # every user window. Suspend the old server so it cannot react to candidate AX writes.
 old.command('mode','nospace-profiling-paused');paused=True
 time.sleep(2.2) # Let the original process persist the current layout before freezing it.
 state_backup=state_path.read_bytes() if state_path.exists() else None
 os.kill(old_pid,signal.SIGSTOP);suspended=True
 socket.rename(saved);renamed=True
 log=a.output.with_suffix('.app.log').open('w')
 candidate=subprocess.Popen([str(a.binary.resolve()),'--config-path',str(config_copy.resolve())],stdout=log,stderr=subprocess.STDOUT)
 summary['candidate_pid']=candidate.pid
 deadline=time.monotonic()+12
 while time.monotonic()<deadline:
  if candidate.poll() is not None: raise RuntimeError(f'Candidate exited {candidate.returncode}; see {log.name}')
  if socket.exists():
   try:
    c=Client();c.command('list-workspaces','--all');c.close();break
   except (OSError,RuntimeError):pass
  time.sleep(.2)
 else:raise RuntimeError(f'Candidate did not start; see {log.name}')
 time.sleep(3)
 print('Candidate running',candidate.pid,flush=True)
 if a.trace:
  trace=a.output.with_suffix('.trace')
  env=dict(os.environ,DEVELOPER_DIR='/Applications/Xcode.app/Contents/Developer')
  recorder=subprocess.Popen(['xcrun','xctrace','record','--template','Time Profiler','--instrument','os_signpost','--attach',str(candidate.pid),'--time-limit','35s','--output',str(trace),'--no-prompt'],env=env,stdout=a.output.with_suffix('.trace.log').open('w'),stderr=subprocess.STDOUT)
  time.sleep(3)
 measure(probe,candidate.pid,a.count,[s.split(':') for s in a.pairs.split(',')],a.output,3,direct=a.direct_floor,pause_seconds=a.pause_seconds)
 if recorder:
  recorder.wait(timeout=45)
  if recorder.returncode:raise RuntimeError('Instruments failed; see trace log')
 if a.hidden_windows:
  c=Client()
  assert c.command('list-windows','--workspace','E','--count')=='0'
  assert 'NoSpaceBench' not in c.command('list-workspaces','--all')
  control=a.output.with_suffix('.control');control.write_text('0')
  fixture=subprocess.Popen(['/tmp/nospace-perf/WindowFixture.app/Contents/MacOS/WindowFixture',str(control)],stdout=a.output.with_suffix('.fixture.log').open('w'),stderr=subprocess.STDOUT)
  time.sleep(2)
  c.command('workspace','E');control.write_text(str(a.hidden_windows))
  deadline=time.monotonic()+20
  while time.monotonic()<deadline:
   time.sleep(.3)
   rows=json.loads(c.command('list-windows','--all','--format','%{window-id} %{app-pid}','--json'))
   rows=[r for r in rows if r['app-pid']==fixture.pid]
   if len(rows)==a.hidden_windows:break
  else:raise RuntimeError('Fixture registration timeout')
  for r in rows:c.command('move-node-to-workspace','--window-id',str(r['window-id']),'NoSpaceBench0')
  c.command('workspace',original_ws)
  for stage in ['compact','spread']:
   if stage=='spread':
    for i,r in enumerate(rows):c.command('move-node-to-workspace','--window-id',str(r['window-id']),f'NoSpaceBench{i}')
   measure(probe,candidate.pid,a.count,[['Z','Q']],a.output.with_name(a.output.stem+'-'+stage+'.json'),3,direct=a.direct_floor,pause_seconds=a.pause_seconds)
  if a.stall_hidden:
   # Stop only our disposable fixture, after calibration; always resume it before
   # cleanup and restoration commands, even if the measurement raises.
   measure(probe,candidate.pid,a.count,[['Z','Q']],a.output.with_name(a.output.stem+'-stalled.json'),3,
           before_trials=lambda: os.kill(fixture.pid,signal.SIGSTOP),
           after_trials=lambda: os.kill(fixture.pid,signal.SIGCONT))
  if a.native_hide_control:
   def visibility(command):
    control.write_text(command);time.sleep(.6)
   measure(probe,candidate.pid,a.count,[['Z','Q']],a.output.with_name(a.output.stem+'-native-hidden.json'),3,
           direct=True,before_trials=lambda: visibility('hide'),after_trials=lambda: visibility('show'))
  control.write_text('quit');fixture.wait(timeout=5);fixture=None
  time.sleep(2)
  measure(probe,candidate.pid,a.count,[['Z','Q']],a.output.with_name(a.output.stem+'-after.json'),3,direct=a.direct_floor,pause_seconds=a.pause_seconds)
  c.close()
finally:
 if recorder and recorder.poll() is None:
  recorder.send_signal(signal.SIGINT)
  try:recorder.wait(timeout=15)
  except subprocess.TimeoutExpired:recorder.terminate();recorder.wait(timeout=5)
 if fixture and fixture.poll() is None:
  os.kill(fixture.pid,signal.SIGCONT)
  control.write_text('quit')
  try:fixture.wait(timeout=5)
  except subprocess.TimeoutExpired:fixture.terminate();fixture.wait(timeout=5)
 if candidate and candidate.poll() is None:
  candidate.terminate()
  try:candidate.wait(timeout=5)
  except subprocess.TimeoutExpired:candidate.kill();candidate.wait()
 if renamed:saved.replace(socket)
 if state_backup is not None:state_path.write_bytes(state_backup)
 if suspended:os.kill(old_pid,signal.SIGCONT)
 if paused:
  old.command('mode',original_mode)
  # Startup can change the sizes of hidden windows. Reapply the original manager's
  # layout to each occupied workspace before restoring the visible monitor mapping.
  for ws in occupied:old.command('workspace',ws);time.sleep(.7)
  for ws,monitor in visible:
   old.command('focus-monitor',monitor)
   time.sleep(1)
   old.command('summon-workspace',ws)
   time.sleep(1)
  old.command('workspace',original_ws)
  time.sleep(.7)
  if original_window:old.command('focus','--window-id',original_window)
  probe.lib.perf_restore_cursor(*cursor)
  time.sleep(1)
 summary['restored_rects']=probe.rects(ids)
 summary['restored_geometry_matches']=same_rects(summary['restored_rects'],rects)
 summary['restored_workspace']=old.command('list-workspaces','--focused')
 old.close()
 a.output.with_suffix('.restoration.json').write_text(json.dumps(summary,indent=2)+'\n')
 print('Installed NoSpace restored:',summary['restored_geometry_matches'],flush=True)
