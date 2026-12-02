import json,os,runpy,sys,tempfile
from pathlib import Path
base=Path(__file__).resolve().parent
w=base/'codex-game'
sys.path.insert(0,str(w/'pylib'))
os.environ['VIOLET_FAKE']='1'
import violet
frames=[]
class Recorder(violet.Screen):
    def fill(self,*args,**kwargs):
        self.labels=[]
        return super().fill(*args,**kwargs)
    def text_center(self,x,y,width,text,*args,**kwargs):
        self.labels.append(str(text).strip())
        return super().text_center(x,y,width,text,*args,**kwargs)
    def show(self,*args,**kwargs):
        frames.append(list(self.labels))
        return super().show(*args,**kwargs)
violet.Screen=Recorder
with tempfile.TemporaryDirectory(dir=base) as d:
    os.environ['VIOLET_FAKE_DATA']=d
    for taps,scores,bests in [('180,750;500,750;500,750',[0,0,1,2,0],[0,0,1,2,2]),('',[0,0],[2,2])]:
        os.environ['VIOLET_FAKE_EVENTS']=taps;frames.clear()
        runpy.run_path(str(w/'python/tapgame/main.py'),run_name='__main__')
        def numbers(label):return [int(next(s for s in frame if s.startswith(label)).split()[-1]) for frame in frames]
        assert numbers('Score')==scores,(frames,scores)
        assert numbers('Best')==bests,(frames,bests)
        assert json.loads((Path(d)/'best').read_text())==2
print('PASS fake screen and actual event loop: left/right, wrong tap resets displayed score, best survives relaunch')
