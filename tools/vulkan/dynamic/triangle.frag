#version 450
layout(location=0) out vec4 color;
void main(){color=gl_FragCoord.y>32.?vec4(0,0,1,1):gl_FragCoord.x<32.?vec4(1,0,0,1):vec4(0,1,0,1);}
