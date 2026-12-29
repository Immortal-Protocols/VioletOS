#version 450
layout(location=0) out vec4 outColor;
layout(push_constant) uniform Push{vec4 scene;vec4 inputData;vec4 state;vec4 extra;}pc;
float box(vec2 p,vec2 b){vec2 q=abs(p)-b;return length(max(q,0))+min(max(q.x,q.y),0);}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5);}
void main(){
 vec2 uv=gl_FragCoord.xy/pc.scene.xy;float a=pc.scene.x/pc.scene.y,t=pc.scene.z;
 vec3 col=mix(vec3(.006,.025,.035),vec3(.02,.045,.10),uv.y);
 float ribbon=uv.x-.5-.18*sin(uv.y*4.+t*.13)-.08*sin(uv.y*13.-t*.1);
 col+=exp(-abs(ribbon)*16.)*vec3(.02,.12,.10)*(.55+.45*sin(uv.y*60.+t));
 col+=exp(-abs(ribbon-.13)*30.)*vec3(.10,.035,.16);
 vec2 star=uv*vec2(39,80),id=floor(star),q=fract(star)-.5;
 col+=exp(-dot(q,q)*800.)*step(.85,hash(id))*vec3(.35,.6,.65);
 float rim=box((uv-vec2(.5,.50))*vec2(a,1),vec2(a*.47,.38));
 col+=exp(-abs(rim)*600.)*vec3(.1,.23,.27);
 int mask=int(pc.state.x+.5);
 // The brick glow is local: find its nearest grid cell instead of shading
 // all eight bricks at every pixel. Only the nearest faint halo is retained.
 if(uv.x>.06&&uv.x<.94&&uv.y>.19&&uv.y<.43){
  int cx=clamp(int(floor((uv.x-.17)/.22+.5)),0,3);
  int cy=clamp(int(floor((uv.y-.25)/.12+.5)),0,1);
  int i=cx+cy*4;
  if((mask&(1<<i))==0){
   vec2 c=vec2(.17+float(cx)*.22,.25+float(cy)*.12);
   vec2 p=(uv-c)*vec2(a,1);
   float dist=box(p,vec2(.068*a-.007,.021))-.007;
   vec3 hue=mix(vec3(.10,.7,.56),vec3(.40,.18,.67),float(i)/7.);
   col+=exp(-max(dist,0.)*230.)*hue*.10;
   // Normals and specular only contribute inside the brick silhouette.
   if(dist<.001){
    vec3 n=normalize(vec3(p.x/.04,p.y/.03,sqrt(max(.1,1.-dot(p*15.,p*15.)))));
    float spec=max(0.,dot(n,vec3(-.379049,-.530669,.758098)));
    float s2=spec*spec,s4=s2*s2,s8=s4*s4;
    spec=s8*s8*s4;
    vec3 body=hue*(.22+.65*max(0.,n.z))+spec*vec3(1.,.9,.7);
    col=mix(col,body,1.-smoothstep(-.001,.001,dist));
   }
   col+=exp(-abs(dist+.003)*1500.)*vec3(.5,.75,.6)*.3;
  }
 }
 vec2 p=(uv-vec2(pc.inputData.x,.87))*vec2(a,1);
 float paddle=box(p,vec2(.13*a-.005,.006))-.005;
 col=mix(col,vec3(.65,.40,.17),1.-smoothstep(0.,.001,paddle));
 col+=exp(-abs(paddle)*800.)*vec3(.8,.52,.22)*.4;
 vec2 b=(uv-pc.inputData.yz)*vec2(a,1);float radius=length(b);
 vec2 velocity=pc.extra.xy*vec2(a,1);
 float tail=clamp(-dot(b,velocity)/max(dot(velocity,velocity),.01),0.,.12);
 col+=exp(-length(b+velocity*tail)*350.)*exp(-tail*22.)*vec3(.2,.8,.6)*.4;
 if(radius<.015){
  float shine=max(0.,1.-length(b/.014-vec2(-.3,-.3)));
  float shine2=shine*shine;
  vec3 ball=vec3(.35,.9,.7)*(1.-radius*15.)+shine2*shine2*shine;
  col=mix(col,ball,1.-smoothstep(.013,.014,radius));
 }
 col+=exp(-abs(radius-.014)*550.)*vec3(.15,.8,.6)*.6;
 // atan is only useful close to the orbit; elsewhere its glow is invisible.
 if(radius<.055){
  float orbit=length(b*vec2(1.,.85))-.027-.004*sin(t*3.);
  float dash=step(.3,fract(atan(b.y,b.x)*2.55+t));
  col+=exp(-abs(orbit)*1400.)*dash*vec3(.3,.65,1.)*.8;
 }
 float field=exp(-abs(uv.x-pc.inputData.x)*18.)*exp(-abs(uv.y-.86)*45.);
 col+=field*vec3(.035,.08,.12);
 col+=pc.state.z*vec3(.02,.06,.04);
 if(pc.inputData.w>.5)col*=vec3(.7,.4,.6);
 outColor=vec4(1.-exp(-col*1.6),1);
}
