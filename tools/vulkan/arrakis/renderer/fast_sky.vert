#version 450
layout(location=1) out vec2 uv;
void main(){uv=vec2((gl_VertexIndex==1||gl_VertexIndex==2||gl_VertexIndex==4)?1:0,(gl_VertexIndex==2||gl_VertexIndex==4||gl_VertexIndex==5)?1:0);gl_Position=vec4(uv*2.-1.,1,1);}
