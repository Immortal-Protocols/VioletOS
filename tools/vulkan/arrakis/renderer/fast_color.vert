#version 450
layout(location=0) in vec3 position;
layout(location=1) in vec4 color;
layout(location=0) out vec4 tint;
layout(set=0,binding=0) uniform State{mat4 mvp;vec4 sky;vec4 hud;} s;
void main(){tint=color;gl_Position=vec4(position,1);}
