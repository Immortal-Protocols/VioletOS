#version 450
layout(location=0) out vec4 outColor;
layout(push_constant) uniform Push {vec4 scene;vec4 inputData;vec4 state;vec4 extra;} pc;
float box(vec2 p,vec2 b){vec2 q=abs(p)-b;return length(max(q,0))+min(max(q.x,q.y),0);}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
vec3 glow(float d,vec3 c,float scale){return c*(exp(-abs(d)*scale)*.9+exp(-abs(d)*scale*.18)*.13);}
void main(){
 vec2 uv=gl_FragCoord.xy/pc.scene.xy;float aspect=pc.scene.x/pc.scene.y;
 vec2 p=(uv-.5)*vec2(aspect,1);float t=pc.scene.z;
 vec3 col=mix(vec3(.009,.013,.035),vec3(.045,.018,.10),uv.y);
 // Moving stars, with independent layers.
 for(int layer=0;layer<2;layer++){
  float sc=layer==0?42.:75.;vec2 st=uv*vec2(1,2.1)*sc+vec2(0,-t*(layer==0?2.:5.));
  vec2 cell=floor(st),f=fract(st)-.5;float seed=hash(cell+float(layer)*73.);
  float star=exp(-length(f)*70.)*step(.80,seed);
  col+=star*mix(vec3(.18,.35,.65),vec3(.7,.9,1),seed);
 }
 // Perspective runway below the vanishing point.
 float horizon=.24;
 if(uv.y<horizon){
  vec2 sky=(uv-vec2(.5,.172))*vec2(aspect,1.);
  col+=vec3(.95,.075,.3)*exp(-length(sky)*8.)+vec3(.23,.055,.42)*smoothstep(.0,.2,uv.y);
  float stripe=step(.01+smoothstep(.13,.26,uv.y)*.49,fract(uv.y*84.));
  float sun=1.-smoothstep(.078,.080,length(sky));
  col=mix(col,mix(vec3(3.,1.23,.18),vec3(2.,.02,.27),smoothstep(.11,.22,uv.y)),sun*stripe);
  for(int i=0;i<3;i++){
    float cell=uv.x*(20.+8.*float(i))+float(i)+t*(.24+.11*float(i));
    float height=(.025+.080*hash(vec2(floor(cell),float(i))))*(.32+1.65*abs(uv.x-.5))*(1.-.2*float(i));
    if(uv.y>horizon-height){
      col=vec3(.105,.025,.19)/(1.+float(i)*2.);
      if(fract(cell)<.08||uv.y<horizon-height+.001)col+=vec3(.24,.01,.23);
      if(fract(uv.y*126.)<.24&&fract(cell*3.)<.48&&hash(vec2(floor(cell),floor(uv.y*126.)))>.6)col+=vec3(.18,.41,.83);
    }
  }
 }
 col+=glow(uv.y-horizon,vec3(.8,.05,.45),500.);float z=max(uv.y-horizon,.003);
 float track=(uv.x-.5)/z;
 float gx=abs(fract(track*2.5+.5)-.5);
 float gy=abs(fract(1./z*.77+pc.inputData.y*4.)-.5);
 float grid=(exp(-gx*120.)+exp(-gy*100.))*smoothstep(.24,.43,uv.y)*.42;
 col+=grid*vec3(.5,.21,.98);
 float side=abs(abs(p.x)-aspect*.45);
 col+=glow(side,vec3(.05,.3,.6),450.)*.4;
 // Gates are solid slabs with the gap matching collision width.
 for(int i=0;i<3;i++){
  float cx=i==0?pc.state.x:i==1?pc.state.z:pc.extra.x;
  float y=i==0?pc.state.y:i==1?pc.state.w:pc.extra.y;
  if(y<.10||y>.97)continue;
  float d=min(box((uv-vec2((cx-.17)*.5,y))*vec2(aspect,1),vec2((cx-.17)*aspect*.5,.012)),
              box((uv-vec2((cx+.17+1.)*.5,y))*vec2(aspect,1),vec2((1.-cx-.17)*aspect*.5,.012)));
  vec3 hue=mix(vec3(.02,.85,1.),vec3(.68,.20,1.),float(i)*.5);
  col=mix(col,hue*.23,1.-smoothstep(-.002,.001,d));
  col+=glow(d,hue,650.);
  float line=box((uv-vec2(cx,y))*vec2(aspect,1),vec2(.17*aspect,.001));
  col+=exp(-max(line,0.)*900.)*hue*.14;
 }
 // Ship, separated wing shapes, bright cockpit and exhaust.
 vec2 s=(uv-vec2(pc.inputData.x,.82))*vec2(aspect,1);
 float body=max(abs(s.x)*.9-s.y*.32-.009,s.y-.02);
 float wing=box(vec2(s.x,s.y-abs(s.x)*.87),vec2(.024,.006));
 float ship=min(body,wing);
 col+=glow(ship,vec3(.16,.82,1),750.);
 col=mix(col,mix(vec3(.17,.52,.95),vec3(.97,1.,1.),step(.012,abs(s.x))),1.-smoothstep(-.001,.001,ship));
 float cockpit=box(s-vec2(0,-.006),vec2(.004,.010));
 col=mix(col,vec3(.02,.18,.3),1.-smoothstep(0.,.001,cockpit));
 float flame=exp(-abs(abs(s.x)-.012)*350.)*exp(-max(s.y-.02,0.)*75.)*step(.02,s.y);
 col+=flame*vec3(.5,.2,1)*(1.+.2*sin(t*42.));
 // A subtle speed pulse follows each successful gate.
 col+=pc.extra.z*vec3(.03,.12,.14);
 if(pc.inputData.w>.5)col=mix(col,vec3(.35,.015,.08),.4);
 col*=1.-.35*pow(length((uv-.5)*vec2(1.,.8)),1.8);
 outColor=vec4(1.-exp(-col*1.35),1);
}
