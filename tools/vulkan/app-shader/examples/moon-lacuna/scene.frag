#version 450
layout(location=0) out vec4 outColor;
layout(push_constant) uniform Push{vec4 scene;vec4 inputData;vec4 state;vec4 extra;}pc;
float box(vec2 p,vec2 b){vec2 q=abs(p)-b;return length(max(q,0))+min(max(q.x,q.y),0);}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5);}
float ground(float x){if(x>250.&&x<470.)return 1280.;return 1310.+38.*sin(x*.018)+22.*sin(x*.041);}
void main(){
 vec2 uv=gl_FragCoord.xy/pc.scene.xy,px=uv*vec2(720,1600);float t=pc.scene.z;
 vec3 col=mix(vec3(.025,.055,.10),vec3(.17,.16,.24),uv.y);
 vec2 stars=uv*vec2(37,70);vec2 cell=floor(stars),f=fract(stars)-.5;
 col+=exp(-dot(f,f)*650.)*step(.75,hash(cell))*vec3(.7,.8,1)*.6;
 vec2 moon=(uv-vec2(.78,.28))*vec2(.5,1);
 float radial=length(moon),disc=1.-smoothstep(.128,.130,radial);
 float bands=.8+.12*sin(moon.y*140.+sin(moon.x*50.)*.6);
 vec3 gas=vec3(.82,.47,.24)*bands*(.5+.5*sqrt(max(0.,1.-radial*radial/.0169)));
 col=mix(col,gas,disc);
 float ring=abs(length(moon*vec2(1.,3.))- .165)-.008;
 col+=exp(-max(ring,0.)*600.)*vec3(.35,.22,.14)*step(.0,moon.y);
 float far=.66+.036*sin(uv.x*15.)+.01*sin(uv.x*31.);
 col=mix(col,vec3(.10,.12,.19),smoothstep(far,far+.002,uv.y));
 float near=.74+.032*cos(uv.x*20.)+.01*sin(uv.x*43.);
 col=mix(col,vec3(.07,.09,.14),smoothstep(near,near+.002,uv.y));
 float g=ground(px.x)/1600.;
 if(uv.y>g)col=vec3(.16,.17,.21)*(1.-.3*(uv.y-g));
 col+=exp(-abs(uv.y-g)*1100.)*vec3(.40,.43,.5);
 float deck=box((px-vec2(360,1280))/720.,vec2(.15,.005));
 col+=exp(-abs(deck)*950.)*vec3(.15,.9,.78);
 vec2 s=(px-pc.inputData.xy*vec2(720,1600));
 float angle=pc.inputData.z;s=mat2(cos(angle),-sin(angle),sin(angle),cos(angle))*s;
 float hull=box(s,vec2(15,16));
 float legs=min(box(s-vec2(-23,18),vec2(4,7)),box(s-vec2(23,18),vec2(4,7)));
 col=mix(col,vec3(.8,.77,.65),1.-smoothstep(0.,1.,min(hull,legs)));
 float window=box(s-vec2(0,-4),vec2(7,6));
 col=mix(col,vec3(.08,.3,.39),1.-smoothstep(0.,.8,window));
 float fire=exp(-abs(s.x)*.18)*exp(-max(s.y-18.,0.)*.05)*step(18.,s.y)*pc.inputData.w;
 col+=fire*vec3(.25,.65,1.2);
 if(uv.x>.04&&uv.x<.048&&uv.y>.67-.3*pc.state.x&&uv.y<.67)col+=vec3(.15,.8,.7);
 if(pc.state.y>.5)col+=mix(vec3(.08,.0,.025),vec3(0,.12,.07),pc.state.z);
 outColor=vec4(1.-exp(-col*1.6),1);
}
