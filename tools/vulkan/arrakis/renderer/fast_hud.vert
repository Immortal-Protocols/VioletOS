#version 450
layout(location=1) out vec2 uv;
layout(set=0,binding=0) uniform State{mat4 mvp;vec4 sky;vec4 hud;} s;
void main(){int vid=gl_VertexIndex%6;vec2 p=vec2((vid==1||vid==2||vid==4)?1:0,(vid==2||vid==4||vid==5)?1:0);vec2 range=gl_VertexIndex<6?s.hud.xy:s.hud.zw;p.y=mix(range.x,range.y,p.y);uv=p;gl_Position=vec4(p*2.-1.,0,1);}
