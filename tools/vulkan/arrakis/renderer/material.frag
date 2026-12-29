#version 450
layout(early_fragment_tests) in;
layout(location=0) in mediump vec4 tint;
layout(location=1) in vec3 surface;
layout(set=0,binding=1) uniform mediump sampler2D field;
layout(location=0) out mediump vec4 outColor;
void main(){
    mediump vec3 base=tint.rgb;
    if(surface.z>0.) {
        vec2 uv=fract(surface.xy/surface.z)*vec2(95./96.,127./128.)+vec2(.5/96.,.5/128.);
        mediump float bed=textureLod(field,uv,0.).a;
        mediump float strength=clamp((surface.z-.022)*9.,0.,1.);
        base+=(bed-.5)*strength*.137;
    } else if(surface.z<0.) {
        mediump vec2 uv=surface.xy;
        mediump float groove=fract(uv.x*6.+uv.y*.44);
        mediump float cut=max(groove-.78,0.)*(1.-uv.y);
        base=base*(1.-1.83*cut-3.*max(uv.y-.90,0.));
        base+=(textureLod(field,uv,0.).a-.5)*.17;
    }
    outColor=vec4(base,1.);
}
