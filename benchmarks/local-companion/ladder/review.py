import os,runpy,sys,tempfile
from pathlib import Path
from cases import buttons,names
w=Path.cwd();lv=names.index(w.name);sys.path.insert(0,str(w/'pylib'));os.environ['VIOLET_FAKE']='1'
import violet
class Screen(violet.Screen):
 def button(self,x,y,w,h,label,*a,**kw):
  if label in buttons[lv]:seen[label]=(x,y,w,h)
  return super().button(x,y,w,h,label,*a,**kw)
 def text(self,x,y,s,size=40,color=violet.INK,bold=False,bg=None):
  if x<0 or x+violet.text_width(s,size,bold)>720:clipped.add(str(s))
  return super().text(x,y,s,size,color,bold,bg)
seen={};clipped=set();audio=[];violet.Screen=Screen
violet.beep=lambda *a,**kw:audio.append(1)
with tempfile.TemporaryDirectory(dir=w/'target') as d:
 os.environ['VIOLET_FAKE_DATA']=d;os.environ['VIOLET_FAKE_EVENTS']=';'.join('350,'+str(400+250*i) for i in range(len(buttons[lv])))
 runpy.run_path(str(w/'python'/w.name/'main.py'),run_name='__main__')
print(dict(buttons=seen,clipped=sorted(clipped),audio_calls=len(audio)))
