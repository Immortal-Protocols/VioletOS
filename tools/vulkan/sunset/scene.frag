#version 450
layout(location=0) out vec4 outColor;
layout(push_constant) uniform Push {vec4 scene;vec4 inputData;vec4 state;vec4 extra;} pc;
float box(vec2 p,vec2 b){vec2 q=abs(p)-b;return length(max(q,0))+min(max(q.x,q.y),0);}
float roundbox(vec2 p,vec2 b,float r){return box(p,b-r)-r;}
vec3 halo(float d,vec3 c){return c*(exp(-abs(d)*700.)+.14*exp(-abs(d)*100.));}
void main(){
 vec2 uv=gl_FragCoord.xy/pc.scene.xy;float a=pc.scene.x/pc.scene.y;
 vec2 p=(uv-.5)*vec2(a,1);float t=pc.scene.z;
 vec3 col=mix(vec3(.015,.016,.045),vec3(.025,.055,.10),uv.y);
 float vign=1.-.55*dot(uv-.5,uv-.5);
 // Diagonal, moving fine geometry behind the playfield.
 vec2 grid=vec2(p.x+p.y*.3,p.y)*24.;
 vec2 g=abs(fract(grid)-.5);
 col+=vec3(.018,.045,.075)*(exp(-min(g.x,g.y)*100.));
 float wall=box(p-vec2(0,.01),vec2(a*.475,.40));
 col+=halo(wall,vec3(.05,.2,.4))*.5;
 // Eight physical targets. Smooth chamfered prism silhouettes, lit facets.
 int mask=int(pc.state.x+.5);
 for(int i=0;i<8;i++){
  if((mask&(1<<i))!=0)continue;
  vec2 c=vec2(.17+float(i%4)*.22,.25+float(i/4)*.12);
  vec2 q=(uv-c)*vec2(a,1);
  float d=roundbox(q,vec2(.068*a,.028),.006);
  vec3 hue=.55+.45*cos(vec3(0.,2.,4.)+float(i)*.6);
  col+=halo(d,hue)*.6;
  float fill=1.-smoothstep(-.001,.001,d);
  float facet=.55+.5*clamp(-q.y/.028,0.,1.)+.13*sin(q.x*95.+float(i));
  col=mix(col,hue*facet,fill);
  // Thin inset line makes the objects read as cut glass.
  col+=exp(-abs(d+.004)*1200.)*hue*.35;
  float glint=exp(-length(q-vec2(-.019,-.016))*550.);
  col+=glint*vec3(1.4);
 }
 vec2 paddle=(uv-vec2(pc.inputData.x,.87))*vec2(a,1);
 float d=roundbox(paddle,vec2(.13*a,.010),.005);
 col+=halo(d,vec3(.09,.72,1));
 col=mix(col,vec3(.3,.85,1),1.-smoothstep(-.001,.001,d));
 col+=exp(-abs(d+.003)*1500.)*vec3(.5,.8,1);
 // Ball and a velocity-aligned trail use the same coordinates as physics.
 vec2 b=(uv-pc.inputData.yz)*vec2(a,1);
 vec2 vel=pc.extra.xy*vec2(a,1);
 float vv=max(dot(vel,vel),.001);
 float k=clamp(dot(b,-vel)/vv,0.,.13);
 float trail=exp(-length(b+vel*k)*380.)*exp(-k*18.);
 col+=trail*vec3(.6,.15,1)*.65;
 float sphere=length(b)-.014;
 col+=halo(sphere,vec3(.7,.4,1));
 vec2 normal=b/.014;
 float shine=pow(max(0.,1.-length(normal-vec2(-.3,-.35))),3.);
 vec3 ball=mix(vec3(.35,.12,.65),vec3(.8,.65,1),clamp(1.-normal.y*.5,0.,1.))+shine;
 col=mix(col,ball,1.-smoothstep(-.001,.001,sphere));
 col+=pc.state.z*vec3(.05,.075,.10);
 if(pc.inputData.w>.5)col=mix(col,vec3(.25,.02,.09),.4);
 outColor=vec4(1.-exp(-col*vign*1.5),1);
 outColor.rgb=pow(outColor.bgr,vec3(.85,1.05,1.3))*vec3(1.15,.90,.65);
}
