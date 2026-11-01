#!/usr/bin/env python3
"""Summarize xctrace XML exports without exporting process environments or window titles."""
import argparse,collections,json,xml.etree.ElementTree as E
from pathlib import Path
from measure import summarize
p=argparse.ArgumentParser();p.add_argument('prefix',type=Path);a=p.parse_args()
result={}

def resolve(e,refs):
 while 'ref'in e.attrib:e=refs[e.attrib['ref']]
 return e

def load(path):
 root=E.parse(path).getroot();refs={e.attrib['id']:e for e in root.iter() if'id'in e.attrib}
 return root,refs

root,refs=load(str(a.prefix)+'-signposts.xml')
# The default template and added os_signpost instrument can export duplicate events.
events=[];seen=set()
for node in root.findall('node'):
 for row in node.findall('row'):
  v=[resolve(e,refs) for e in row]
  if len(v)<12 or v[9].text!='alexyavo.nospace':continue
  event=(int(v[0].text),v[1].attrib.get('fmt'),v[3].text,v[5].text,v[6].text,v[11].attrib.get('fmt',''))
  if event not in seen:seen.add(event);events.append(event)
events.sort()
by_name=collections.Counter(e[4]for e in events if e[2]=='Begin')
by_thread=collections.Counter(e[1]for e in events if e[2]=='Begin' and e[4]in('get(_:)','set(_:_:)'))
# Existing signposts use exclusive IDs; pair per thread/name, noting any unmatched events.
pending=collections.defaultdict(list);durations=collections.defaultdict(list);metadata=collections.Counter();unmatched=0
intervals=[]; queued={}; queue_delays=collections.defaultdict(list)
for t,thread,kind,ident,name,msg in events:
 key=(thread,ident,name)
 if kind=='Event' and name in ('frameQueued','nativeFocusQueued'):queued[ident]=t
 if kind=='Begin':
  pending[key].append((t,msg));metadata[(name,msg)]+=1
  if name in ('applyFrame','nativeFocus') and ident in queued:queue_delays[name].append((t-queued[ident])/1e6)
 elif kind=='End':
  if not pending[key]:unmatched+=1;continue
  start,msg=pending[key].pop();durations[name].append((t-start)/1e6);intervals.append((start,t,name,msg))
result['signposts']={'begins':dict(by_name),'AX_by_thread':dict(by_thread),'durations_ms':{k:summarize(v) for k,v in durations.items()},'unmatched_ends':unmatched,'open_intervals':sum(map(len,pending.values())),'metadata':[{ 'name':k[0],'message':k[1],'count':v} for k,v in metadata.most_common(30)]}
hotkeys=[i for i in intervals if i[2].startswith('runLightSession') and 'event: hotkeyBinding' in i[3]]
result['hotkey_sessions']={'n':len(hotkeys),'duration_ms':summarize([(b-a)/1e6 for a,b,_,_ in hotkeys])}
result['AX_originated_by_hotkey_including_reconciliation']=dict(collections.Counter(e[1] for e in events if e[2]=='Begin' and e[4] in ('get(_:)','set(_:_:)') and 'event: hotkeyBinding' in e[5]))
result['queue_delay_ms']={k:summarize(v) for k,v in queue_delays.items()}
result['AX_during_hotkey_sessions_by_thread']=dict(collections.Counter(e[1] for e in events if e[2]=='Begin' and e[4] in ('get(_:)','set(_:_:)') and any(a<=e[0]<=b for a,b,_,_ in hotkeys)))
result['hotkey_phases_ms']={name:summarize([(b-a)/1e6 for a,b,n,_ in intervals if n==name and any(start<=a<=b<=end for start,end,_,_ in hotkeys)]) for name in ('commandLayout','switchCommandsApplied','nativeFocus')}
root,refs=load(str(a.prefix)+'-cpu.xml')
categories=collections.Counter();inclusive=collections.Counter();total=0;main=0
for row in root.findall('.//row'):
 v=[resolve(e,refs)for e in row]
 if len(v)<7:continue
 weight=int(v[5].text);total+=weight
 frames=[resolve(f,refs) for f in v[6].findall('frame')]
 names=[f.attrib.get('name','')for f in frames]
 thread=v[1].attrib.get('fmt','')
 if 'Main Thread'in thread:main+=weight
 for name in set(names):inclusive[name]+=weight
 # Disjoint categories; SwiftUI root application entrypoints alone do not count as UI work.
 if any('NSStatusItem' in n or 'MenuBarExtra' in n or 'ImageRenderer' in n or 'ViewRendererHost' in n or 'AG::Graph' in n or 'ViewGraph' in n or 'UpdateGroup.' in n for n in names):cat='UI/menu rendering'
 elif any('AXUIElement' in n or 'AXMIG' in n for n in names):cat='AX IPC/calls'
 elif any('monitorInfos' in n or 'MonitorInfo' in n or 'NSScreen' in n for n in names):cat='Monitor queries/model'
 elif any('os_signpost' in n or 'osSignpost' in n for n in names):cat='Signpost overhead'
 elif any('_LSCopyApplicationInformation' in n or 'NSRunningApplication' in n for n in names):cat='App enumeration/Launch Services'
 else:cat='Other runtime/system'
 categories[cat]+=weight
result['CPU']={'total_sample_weight_ns':total,'main_thread_pct':main/total*100,'exclusive_categories_pct':{k:v/total*100 for k,v in categories.most_common()},'top_inclusive_sample_weight_ms':[(k,v/1e6) for k,v in inclusive.most_common(35)]}
out=Path(str(a.prefix)+'-summary.json');out.write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({k:v for k,v in result.items() if k=='CPU'},indent=2))
print('Signpost begins',dict(by_name));print('AX per thread',dict(by_thread));print('Durations',result['signposts']['durations_ms'])
