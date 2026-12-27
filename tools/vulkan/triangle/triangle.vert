#version 450
void main(){vec2 points[3]=vec2[](vec2(-.8,-.8),vec2(.8,-.8),vec2(0,.8));gl_Position=vec4(points[gl_VertexIndex],0,1);}
