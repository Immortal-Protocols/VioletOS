import os,sys,runpy,random,tempfile
from pathlib import Path
from cases import names,buttons
level=int(sys.argv[1]);w=Path.cwd();sys.path.insert(0,str(w/'pylib'))
os.environ['VIOLET_FAKE']='1'
import violet
rng=random.Random(8309+level);labels=buttons[level];frames=[]
class Recorder(violet.Screen):
 def fill(self,*a,**kw):self.words=[];return super().fill(*a,**kw)
 def text(self,x,y,s,*a,**kw):
  if 0<=x<720 and 0<=y<1600:self.words.append(str(s))
  return super().text(x,y,s,*a,**kw)
 def show(self,*a,**kw):frames.append(self.words.copy());return super().show(*a,**kw)
violet.Screen=Recorder; count=track=sent=0;nextid=1;pending=[];playing=False
def status():
 if level==0:return 'Count '+str(count)
 if level==1:return ['Dawn','Drift','Echo'][track]+' '+('playing' if playing else 'paused')
 return f'Next {nextid} | Head {pending[0] if pending else 0} | Pending {len(pending)} | Sent {sent}'
def verify():
 expected=status()
 if not frames or (expected not in ' '.join(frames[-1]) or any(x not in frames[-1] for x in labels)):raise AssertionError(f'expected visible {expected} and {labels}; saw {frames[-1] if frames else []}')
def update(b):
 global count,track,sent,nextid,playing
 if level==0:count=max(0,count+(1 if b=='Add' else -1))
 elif level==1:
  if b=='Toggle':playing=not playing
  else:track=(track+(1 if b=='Next' else -1))%3
 elif b=='Add':pending.append(nextid);nextid+=1
 elif b=='Undo' and pending:pending.pop()
 elif b=='Send' and pending:pending.pop(0);sent+=1
def events(*a,**kw):
 global observed
 yield violet.Event('focus',value=1);verify();observed+=1
 for b in seq:
  x,y= (350,400+250*labels.index(b)) if b in labels else (715,1550)
  yield violet.Event('down',x,y);yield violet.Event('up',x,y)
  if b in labels:update(b)
  verify();observed+=1
violet.events=events
sessions=[[['Undo','Add','Add'],['Undo','Undo','Undo']],[['Back','Toggle','Next','Next'],['Toggle','Back','Back']],[['Send','Add','Add','Fail'],['Add','Undo','Send','Fail'],['Send','Send','Add']]][level]
with tempfile.TemporaryDirectory(dir=w/'target') as d:
 os.environ['VIOLET_FAKE_DATA']=d
 for seq in sessions+[[rng.choice(labels+['outside']) for _ in range(12)],[]]:
  frames.clear();playing=False;observed=0
  runpy.run_path(str(w/'python'/names[level]/'main.py'),run_name='__main__')
  assert observed==1+len(seq), f'event loop processed {observed} of {1+len(seq)} checkpoints'
print('PASS independent controls, displayed state, transitions and relaunch')
