#version 450
// The signed draw still describes all triangles, in their original order.
// Fetch a shared vertex for each grid or quad corner. Standalone triangles
// occupy the rest of the stream, including those clipped against the screen.
layout(location=0) out vec4 tint;
layout(set=0,binding=0) uniform State { uvec4 batch[3]; vec4 camera; vec4 sky; } s;
layout(set=0,binding=2,std430) readonly buffer Vertices { uvec4 vertices[]; };
layout(push_constant) uniform Draw { uint pass; } pc;
#if AR_DETAIL
layout(location=1) out vec3 surface;
#endif
void main() {
    uvec4 b = s.batch[pc.pass-1u];
    uint i = uint(gl_VertexIndex);
    uint cell = i / 6u, v = i % 6u;
    uint x = uint(v==1u || v==2u || v==4u);
    uint y = uint(v==2u || v==4u || v==5u);
    uint index;
    uint blocks = 0u;
#ifdef SUNSLIP_VK
    // Each cloud or fire dome has a center and two rings of 24 points.
    // The original fan and outer strip share the inner ring.
    blocks = pc.pass == 1u ? uint(clamp(s.camera.x,0.,1111.)) : 0u;
#endif
    uint quads = b.x + blocks*216u;
    uint base = b.w + blocks*49u;
    if (i < b.x) {
        // Each complete grid row contributes one extra vertex at the edge.
        index = cell + cell / max(1u,b.y) + x + (b.y+1u)*y;
#ifdef SUNSLIP_VK
    } else if (i < quads) {
        uint k=i-b.x, step=(k/9u)%24u, j=k%9u;
        uint next=step==23u ? 0u : step+1u;
        uint ring=(j==4u || j==5u || j==7u) ? 25u : 1u;
        uint spoke=(j==2u || j==5u || j==7u || j==8u) ? next : step;
        index=b.w+(k/216u)*49u+(j==0u ? 0u : ring+spoke);
#endif
    } else if (i < b.z) {
        index = base + ((i-quads)/6u)*4u + y*2u + (x^y);
    } else {
        index = base + ((b.z-quads)/6u)*4u + (i-b.z);
    }
    // The descriptor range comes from the signed recording, independently
    // of the game's topology uniforms.
    uvec4 vertex = vertices[min(index,uint(vertices.length())-1u)];
    gl_Position = vec4(uintBitsToFloat(vertex.xyz),1.);
    tint = unpackUnorm4x8(vertex.w);
#if AR_DETAIL
    surface = vec3(0.);
    if(pc.pass==1u) {
        if(i<b.x) {
            // Reconstruct terrain coordinates using reciprocal depth.
            vec2 f=s.camera.zw;
            vec2 ray=f+vec2(f.y,-f.x)*gl_Position.x*s.sky.y;
            float q=max(.0001,(1.00019233-gl_Position.z)*1.99980769);
            // Both transforms are linear. Interpolate their numerators
            // alongside reciprocal depth and divide only once per pixel.
            vec2 rotated=mat2(-.582,.813,.813,.582)*(ray+s.camera.xy*q);
            surface=vec3(rotated*vec2(.235,.18),q);
        } else if(tint.a<.5 && i<b.z) {
            surface=vec3(float(x),float(y),-1.);
        }
        tint.a=1.;
    }
#endif
}
