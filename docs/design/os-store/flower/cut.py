import json,math
import os
HERE=os.path.dirname(os.path.abspath(__file__))+'/'
# cuts flower no. 339 of the owner's tool (339.json: the pen's strokes) into stem, heart, leaves and petals, large and as a sign: writes parts.json and the canvas's flower339.js
D={d['i']:d for d in json.load(open(HERE+'339.json')) if 's' in d}
S=D[339]['s']['S']; P=lambda k:list(zip(S[k]['P'][0::2],S[k]['P'][1::2])); X0,Y0=50.6,129.2
def smooth(p,n,closed=False):
    q=[]; m=len(p); g=lambda i:p[i%m] if closed else p[max(0,min(m-1,i))]
    for i in range(m if closed else m-1):
        a,b,c,d=g(i-1),g(i),g(i+1),g(i+2)
        for s in range(8):
            t=s/8; q.append(tuple(.5*(2*b[k]+(c[k]-a[k])*t+(2*a[k]-5*b[k]+4*c[k]-d[k])*t*t+(3*b[k]-a[k]-3*c[k]+d[k])*t**3) for k in(0,1)))
    q.append(p[0] if closed else p[-1]); L=[0]
    for a,b in zip(q,q[1:]): L.append(L[-1]+math.dist(a,b))
    o=[];j=0
    for i in range(n):
        s=L[-1]*i/(n-1)
        while j<len(L)-2 and L[j+1]<s: j+=1
        f=(s-L[j])/max(1e-9,L[j+1]-L[j]); o.append((q[j][0]+(q[j+1][0]-q[j][0])*f,q[j][1]+(q[j+1][1]-q[j][1])*f))
    return o
out=lambda p:[[round(x-X0,2),round(Y0-y,2)] for x,y in p]
heart=smooth(P(3)[:-1],25,True); hc=(47.4,43.4)
def petal(p):
    e=min(heart,key=lambda h:math.dist(h,p[0])); return smooth(([e] if math.dist(e,p[0])>1.5 else [])+p,30)
s7=list(reversed(P(7)[3:])); stem=[s7[0],s7[1],s7[2],s7[4],s7[7],s7[10],s7[12],s7[14],s7[15]]
leaf=P(9)
big={'stem':out(smooth(stem,40)),'heart':out(heart),'leaves':[out(smooth(list(reversed(leaf[:20])),32)),out(smooth(leaf[19:],28))],
 'petals':[out(petal(p)) for p in (list(P(0)[:18]),list(P(1)[:-1]),list(P(6)),list(reversed(P(8))),list(P(2)[2:]))]}
# (the owner, 28 December: "just tiny leaves": the drawing's own, small, where they grow out of the stem; one a little higher than the other)
for i,(k,up) in enumerate(((.36,4),(.42,-3))):
    x0,y0=big['leaves'][i][0] if i==0 else big['leaves'][i][0]
    big['leaves'][i]=[[round(x0+(x-x0)*k,2),round(y0+up+(y-y0)*k*1.15,2)] for x,y in big['leaves'][i]]
cx,cy=big['stem'][-1]; H=.98; top=53
thin=lambda p,n:[p[round(i*(len(p)-1)/(n-1))] for i in range(n)]; head=lambda p,z=H:[[round((x-cx)*z-1.5,2),round((y-cy)*z+top,2)] for x,y in p]
def leaf2(sd):
    # as a sign a leaf is one short stroke, bent a little: a leaf with two sides would be a blot
    L,a,y=(10.5,34,13) if sd>0 else (9.5,26,8.5); a=math.radians(a); o=[]
    for i in range(7):
        x=L*i/6; o.append([round(sd*x*math.cos(a)+.4,2),round(y+x*math.sin(a)+1.3*math.sin(math.pi*i/6),2)])
    return o
small={'high':0,'full':True,'stem':[[round(x*.62,2),round(y*top/cy,2)] for x,y in thin(big['stem'],12)],'heart':thin(head(big['heart'],.5),13),'leaves':[leaf2(1),leaf2(-1)],'petals':[thin(head(p),18) for p in big['petals']]}
small['high']=round(max(y for p in small['petals'] for x,y in p),1)
json.dump({'big':big,'small':small},open(HERE+'parts.json','w')); j=lambda o:json.dumps(o).replace(' ','')
open(HERE+'../../../../companion/mac/taste/os-store/v24/flower339.js','w').write('// The flower that grows while Violet builds: no. 339 of the owner\'s own "Infinite flowers", cut into its parts. Its foot is (0, 0), up is up; it is 120 high.\nconst F339 = '+j(big)+'\n// The small one, for the top edge: the same head over a shorter stem, two plain leaves\nconst SMALL339 = '+j(small)+'\n'); print(small['high'],min(x for p in small['petals'] for x,_ in p),max(x for p in small['petals'] for x,_ in p))
