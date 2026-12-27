#version 450
// Tide Run. Steer the skiff between paired buoys.
layout(location=0) out vec4 pixel;
layout(push_constant) uniform Push {vec4 scene;vec4 run;vec4 pair;vec4 extra;} pc;

float disc(vec2 p,float r) { return 1.-smoothstep(r-.0015,r+.0015,length(p)); }
float noise(vec2 p) { return fract(sin(dot(p,vec2(93.15,71.7)))*15234.4); }
void main() {
    vec2 uv=gl_FragCoord.xy/pc.scene.xy;
    float t=pc.scene.z;
    float y=uv.y-pc.run.y*.72;
    float x=uv.x*.5;
    vec3 sea=mix(vec3(.018,.105,.22),vec3(.03,.51,.55),uv.y);
    float swell=sin(x*26.+sin(y*15.)+t*.6)*.024+sin(8.*x+y*14.)*.025;
    vec2 w=vec2(x*19.,(y+swell)*78.);
    float s=noise(floor(w)), h=abs(fract(w.y)-.5);
    sea+=vec3(.13,.30,.30)*smoothstep(.70,.97,s)*(1.-smoothstep(.0,.17,h));
    float shore=abs(x-.25)-.225+swell*.31;
    sea=mix(sea,vec3(.96,.85,.63),smoothstep(.004,.007,shore));
    sea+=vec3(.3,.5,.45)*exp(-abs(shore)*280.);
    for (int i=0;i<3;i++) {
        vec2 gate=i==0?pc.pair.xy:i==1?pc.pair.zw:pc.extra.xy;
        if(gate.y<0. || abs(uv.y-gate.y)>.06)continue;
        vec2 d=vec2(abs(x-gate.x*.5)-.085,uv.y-gate.y);
        float line=abs(d.y+.003*sin(x*100.+t));
        if(d.x>0.)sea=mix(sea,vec3(1.,.87,.48),1.-smoothstep(.001,.003,line));
        sea*=1.-.43*disc(d-vec2(.003,.006),.014);
        sea=mix(sea,vec3(1.,.27,.09),disc(d,.013));
        sea=mix(sea,vec3(1.,.98,.88),disc(d,.009)-disc(d,.004));
    }
    vec2 p=vec2(x-pc.run.x*.5,uv.y-.82);
    float wake=abs(abs(p.x)-.011-max(0.,p.y)*.28+.002*sin(120.*p.y-t*15.));
    sea+=vec3(.55,.84,.8)*exp(-wake*330.-max(0.,p.y)*13.)*smoothstep(.0,.02,p.y);
    float hull=max(abs(p.y)-.031,abs(p.x)-.014+max(0.,-p.y-.005)*.51);
    sea=mix(sea,vec3(.97,.99,.95),1.-smoothstep(-.001,.001,hull));
    sea=mix(sea,vec3(.97,.30,.10),1.-smoothstep(-.005,-.003,hull));
    sea=mix(sea,vec3(.09,.16,.25),disc(p,.008));
    if(pc.run.w>.5)sea*=vec3(1.,.65,.62);
    pixel=vec4(sea+pc.extra.z*.08,1.);
}
