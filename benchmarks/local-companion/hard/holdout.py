from cases import *
import os,sys,tempfile,runpy,random
from pathlib import Path
w=Path.cwd();lv=int(sys.argv[1]);sys.path.insert(0,str(w/'pylib'));os.environ['VIOLET_FAKE']='1'
import violet
def check(test,reason):
 if not test:raise AssertionError(reason)
class Crash(BaseException):pass
real_save=violet.save
def save(k,v):
 if fault[0]:
  fault[0]=False
  (Path(os.environ['VIOLET_FAKE_DATA'])/violet._file(k)).write_text('{"partial":')
  raise Crash()
 real_save(k,v)
violet.save=save
def no_audio(*a,**kw):raise AssertionError('audio prohibited')
violet.beep=violet.play=no_audio
class Display(violet.Screen):
 def fill(self,*a,**kw):self.labels=[];self.boxes={};return super().fill(*a,**kw)
 def text(self,x,y,s,size=40,color=violet.INK,bold=False,bg=None):
  self.labels.append((str(s),x,y,violet.text_width(s,size,bold)))
  return super().text(x,y,s,size,color,bold,bg)
 def button(self,x,y,w,h,label,*a,**kw):
  self.boxes[label]=(x,y,w,h)
  return super().button(x,y,w,h,label,*a,**kw)
 def show(self,*a,**kw):frames.append((self.labels[:],self.boxes.copy()));return super().show(*a,**kw)
violet.Screen=Display
def verify():
 check(bool(frames),'no frame presented');ls,bs=frames[-1];words=[e[0] for e in ls];expected=status(lv,s)
 check(expected in words,f'expected {expected!r}; displayed {words}')
 for i,label in enumerate(buttons[lv]):
  check(label in bs,f'missing button {label}');x,y,width,h=bs[label]
  check((x,y,width,h)==(80,400+240*i,560,140),f'{label} geometry {bs[label]}')
 for word,x,y,width in ls:check(0<=x and x+width<=721 and 0<=y<1600,f'clipped label {word!r}')
def events(*a,**kw):
 yield violet.Event('focus',value=1);verify()
 for b in seq:
  x,y=(360,470+240*b) if b>=0 else (710,1500)
  yield violet.Event('down',x,y);yield violet.Event('up',x,y)
  if b>=0:step(lv,s,b)
  verify()
 finished.append(True)
violet.events=events
def launch(actions,crash=False):
 global seq,frames,finished,fault
 seq=actions;frames=[];finished=[];fault=[crash]
 try:runpy.run_path(str(w/'target/python'/names[lv]),run_name='__main__')
 except Crash:
  check(crash,'unexpected crash');return
 check(not crash,'fault injection never reached save');check(bool(finished),'did not consume events')
for legacy in [False,True] if lv==2 else [False]:
 with tempfile.TemporaryDirectory(dir=w/'tmp') as d:
  os.environ['VIOLET_FAKE_DATA']=d;s=initial(lv,legacy)
  if legacy:real_save('old',dict(next=9,queue=[5,7],delivered=[5]))
  launch([]);launch([0]);launch([0],True);launch([]);launch([0]);launch([0],True);launch([]);launch([0])
  sessions=[[[0,0,0,2,2,3,-1],[1,1,3,3]],[[0,0,0,0,2,2,2,2],[3,3,1,3,1,2]],[[1,1],[2,2,0,1],[3,2,0,3,-1]]][lv]
  for a in sessions:launch(a)
  rng=random.Random(8392+lv)
  for _ in range(8):launch([rng.randrange(-1,4) for _ in range(9)])
  launch([])
print('PASS packaged behavior, UI, restart and torn write')
