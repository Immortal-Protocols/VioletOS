#version 450
layout(location=1) in vec2 uv;
layout(set=0,binding=0) uniform State{mat4 mvp;vec4 sky;vec4 hud;} s;
layout(set=0,binding=1) uniform sampler2D image;
layout(location=0) out vec4 outColor;
void main(){outColor=uv.y<s.sky.x?texture(image,vec2(uv.x,uv.y/s.sky.x)):vec4(.09,.07,.12,1);
#if AR_DETAIL
outColor.a=1.;
#endif
}
