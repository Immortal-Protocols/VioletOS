#version 450
layout(location=0) out vec4 outColor;
layout(push_constant) uniform Push{vec4 scene;vec4 inputData;vec4 state;vec4 extra;}pc;
float box(vec2 p,vec2 b){vec2 q=abs(p)-b;return length(max(q,0))+min(max(q.x,q.y),0);}
float hash(vec2 p){
 vec3 a=fract(p.xyx*vec3(.1031,.11369,.13787));
 a+=dot(a,a.yzx+19.19);
 return fract((a.x+a.y)*a.z);
}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
float terrain(float x){if(x>250.&&x<470.)return 1280.;return 1310.+38.*sin(x*.018)+22.*sin(x*.041);}
float line(vec2 p,vec2 a,vec2 b,float w){vec2 v=b-a;return length(p-a-v*clamp(dot(p-a,v)/dot(v,v),0.,1.))-w;}
void main(){
 vec2 uv=gl_FragCoord.xy/pc.scene.xy,px=uv*vec2(720,1600);float t=pc.scene.z;
 float par=(pc.inputData.x-.5)*.022;
 // Rich predawn space with broad indigo and rose clouds.
 vec3 col=vec3(0);
 if(uv.y<.65){
 col=mix(vec3(.016,.023,.065),vec3(.19,.055,.15),pow(uv.y,.8));
 float clouds=noise(vec2(uv.x*3.+uv.y*2.,uv.y*5.));
 col+=(clouds*clouds*clouds)*vec3(.035,.04,.10);
 col+=exp(-length((uv-vec2(.22,.44))*vec2(1.,2.))*4.)*vec3(.035,.075,.11);
 for(int layer=0;layer<2;layer++){
  vec2 st=(uv+vec2(par*.2,0))*vec2(37.,80.)*(1.+float(layer)*.65);
  vec2 id=floor(st),q=fract(st)-.5;float h=hash(id+float(layer)*7.);
  float point=max(0.,1.-dot(q,q)*360.);
  col+=point*step(.55,h)*mix(vec3(.40,.65,1.),vec3(1.,.7,.4),h)*(1.+.16*sin(t*.8+h*25.));
 }
 // The cratered globe has a lit crescent and soft atmospheric limb.
 vec2 mp=(uv-vec2(.76+par*.3,.26))*vec2(.45,1);
 float rad=.082,md=length(mp)-rad;
 if(md<.008){
  vec2 q=mp/rad;float z=sqrt(max(0.,1.-dot(q,q)));
  vec3 n=vec3(q,z),light=normalize(vec3(-.7,-.4,.65));
  float lit=max(0.,dot(n,light));
  float texture=noise(q*12.)*.6+noise(q*34.)*.25;
  vec2 cells=q*9.;vec2 id=floor(cells),f=fract(cells)-.5;
  float crater=exp(-pow((length(f)-.21-hash(id)*.12)*16.,2.))*.16;
  vec3 rock=vec3(.36,.43,.53)*( .5+texture-crater);
  vec3 moon=rock*(.09+lit*1.4);
  col=mix(col,moon,1.-smoothstep(-.0005,.0008,md));
  col+=exp(-abs(md)*850.)*vec3(.12,.23,.4)*.35;
 }
 }
 if (uv.y>.55) {
 // Three distant mountain layers scroll slightly with lateral flight.
 for(int layer=0;layer<3;layer++){
  float k=float(layer),x=uv.x+par*(.4+k*.3);
  float ridge=.60+k*.065+.024*sin(x*(12.+k*5.)+k*2.)+.012*sin(x*(39.+k*7.));
  vec3 rock=mix(vec3(.16,.13,.26),vec3(.085,.075,.16),k*.4);
  rock+=hash(floor(vec2(x*145.,uv.y*290.)))*.012;
  col=mix(col,rock,smoothstep(ridge,ridge+.0015,uv.y));
  col+=exp(-abs(uv.y-ridge)*1300.)*vec3(.28,.17,.36)*.28;
 }
 float gr=terrain(px.x)/1600.;
 if(uv.y>gr){
  float tex=noise(px*.065)*.55+noise(px*.19)*.25;
  col=vec3(.12,.10,.19)+tex*vec3(.12,.085,.12);
  col*=.6+.4*exp(-(uv.y-gr)*10.);
 }
 col+=exp(-abs(uv.y-gr)*1500.)*vec3(.52,.32,.48);
 // Raised precision landing deck and lights.
 vec2 deck=(px-vec2(360,1280))/720.;
 float pad=box(deck,vec2(.145,.006));
 col=mix(col,vec3(.11,.28,.32),1.-smoothstep(0.,.001,pad));
 col+=exp(-abs(pad)*900.)*vec3(.1,.7,.9)*.7;
 {
  float i=clamp(round((px.x-270.)/45.),0.,4.);
  vec2 beacon=(px-vec2(270.+float(i)*45.,1276.))/720.;
  col+=exp(-length(beacon)*1000.)*vec3(.22,1.,.65)*2.;
 }
 }
 float guide=exp(-abs(uv.x-.5)*30.)*exp(-abs(uv.y-.76)*28.);
 col+=guide*vec3(.025,.08,.085);
 // The lander uses physical pixel coordinates, keeping it legible at every resolution.
 vec2 s=px-pc.inputData.xy*vec2(720,1600);
 if(dot(s,s)<170.*170.){
 float an=pc.inputData.z;s=mat2(cos(an),-sin(an),sin(an),cos(an))*s;
 float cabin=max(abs(s.x)*.75+s.y*.26-15.,-s.y-18.);
 float tank=box(s-vec2(0,8),vec2(19,7));
 float struts=min(line(s,vec2(-13,10),vec2(-28,23),2.),line(s,vec2(13,10),vec2(28,23),2.));
 float feet=min(box(s-vec2(-28,23),vec2(7,2)),box(s-vec2(28,23),vec2(7,2)));
 float hull=min(cabin,tank);
 col=mix(col,vec3(.58,.65,.75)+vec3(.24)*clamp(-s.y/25.,0.,1.),1.-smoothstep(-.4,.6,hull));
 col=mix(col,vec3(.94,.65,.29),1.-smoothstep(-.4,.6,min(struts,feet)));
 float window=box(s-vec2(0,-7),vec2(6,6));
 col=mix(col,vec3(.025,.15,.25),1.-smoothstep(-.3,.5,window));
 col+=exp(-abs(window)*1.5)*vec3(.05,.3,.4)*.4;
 float nozzle=box(s-vec2(0,18),vec2(6,4));
 col=mix(col,vec3(.16,.17,.25),1.-smoothstep(-.4,.6,nozzle));
 float flame=exp(-abs(s.x)/(4.+max(s.y-21.,0.)*.14))*exp(-max(s.y-21.,0.)*.055)*step(21.,s.y)*pc.inputData.w;
 col+=flame*vec3(.65,.32,1.2)*(1.+.1*sin(t*62.));
 col+=exp(-length(s)*.025)*pc.inputData.w*vec3(.02,.015,.05);
 }
 // Thin segmented fuel gauge, deliberately outside the play area.
 float fuel=box((uv-vec2(.045,.5))*vec2(.45,1),vec2(.003,.15));
 col+=exp(-abs(fuel)*1300.)*vec3(.1,.25,.4);
 if(uv.x>.040&&uv.x<.050&&uv.y>.65-.30*pc.state.x&&uv.y<.65)
  col+=vec3(.12,.7,.85)*step(.18,fract(uv.y*90.));
 if(pc.state.y>.5)col+=vec3(.10,.015,.035)*(1.-pc.state.z)+vec3(.01,.12,.08)*pc.state.z;
 outColor=vec4(1.-exp(-col*1.5),1);
}
