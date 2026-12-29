#version 450
layout(location=0) in vec3 position;
layout(location=1) in vec4 color;
layout(location=0) out vec4 tint;
layout(location=1) out vec2 uv;
layout(set=0,binding=0) uniform State{mat4 mvp;vec4 sky;
#ifdef AR_HUD
vec4 hud;
#endif
} s;
layout(push_constant) uniform Draw{uint mode;} d;
#ifndef AR_HUD
void main(){tint=color;uv=vec2(0);if(d.mode==0||d.mode==5){vec2 p=vec2((gl_VertexIndex==1||gl_VertexIndex==2||gl_VertexIndex==4)?1:0,(gl_VertexIndex==2||gl_VertexIndex==4||gl_VertexIndex==5)?1:0);uv=p;float end=d.mode==0?s.sky.x:1.;gl_Position=vec4(p.x*2.-1.,p.y*end*2.-1.,0,1);tint=vec4(1);}else{gl_Position=s.mvp*vec4(position,1);}}

#else
void main(){int vid=gl_VertexIndex;
#ifdef AR_HUD
vid=vid%6;
#endif
tint=color;uv=vec2(0);if(d.mode==0||d.mode==5){vec2 p=vec2((vid==1||vid==2||vid==4)?1:0,(vid==2||vid==4||vid==5)?1:0);uv=p;
#ifdef AR_HUD
if(d.mode==5){vec2 range=gl_VertexIndex<6?s.hud.xy:s.hud.zw;p.y=mix(range.x,range.y,p.y);uv=p;}
#endif
float end=d.mode==0?s.sky.x:1.;gl_Position=vec4(p.x*2.-1.,p.y*end*2.-1.,0,1);tint=vec4(1);}else{gl_Position=s.mvp*vec4(position,1);}}

#endif
