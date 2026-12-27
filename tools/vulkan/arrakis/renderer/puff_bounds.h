// Opaque puffs can overlap dozens of times in an explosion. Work backwards
// in draw order. A later puff hides a tile if its farthest sample is no
// farther than the nearest possible sample on the current puff. Matching
// D16 values also belong to the later primitive (LESS_OR_EQUAL).
static void puff_bounds(PackedVertex *p, unsigned count) {
    enum { T = 16, NX = (AR_WIDTH+T-1)/T, NY = (AR_HEIGHT+T-1)/T };
    uint16_t far[NX*NY];
    memset(far,255,sizeof far);
    while(count){
        PackedVertex *v=p+3*(--count);
        float cx=v[0].x,cy=v[0].y,rx=v[0].z,ry=v[1].x;
        float z=v[1].y,dz=v[1].z;
        float sx=1.f/fmaxf(1e-6f,rx), sy=1.f/fmaxf(1e-6f,ry);
        int x0=(int)fminf(720,fmaxf(0,floorf(cx-rx+.5f)));
        int x1=(int)fminf(720,fmaxf(0,floorf(cx+rx+.5f)+1));
        int y0=(int)fminf(1528,fmaxf(0,floorf(cy-ry+.5f)));
        int y1=(int)fminf(1528,fmaxf(0,floorf(cy+ry+.5f)+1));
        int left=x1,top=y1,right=x0,bottom=y0;
        // Bound the reciprocal depth using the nearest and farthest
        // possible point in this tile. Bias outward for GPU rounding.
        float origin=65535.f*(5000.f/(5000.f-.15f)-.15f*5000.f/(5000.f-.15f)*z);
        float radius=65535.f*.15f*5000.f/(5000.f-.15f)*dz;
        for(int y=y0/T;y*T<y1;y++){
            float dy=fabsf((float)(y*T)+.5f*(T-1)-cy);
            float by=fmaxf(0.f,dy-.5f*(T-1))*sy,ey=(dy+.5f*(T-1))*sy;
            for(int x=x0/T;x*T<x1;x++){
                float dx=fabsf((float)(x*T)+.5f*(T-1)-cx);
                float bx=fmaxf(0.f,dx-.5f*(T-1))*sx,ex=(dx+.5f*(T-1))*sx;
                // Include horizontal rounding of half a pixel at the rim.
                float inner=fmaxf(0, bx-sx*.51f);
                if(inner*inner+by*by>1.0001f && inner>0)continue;
                float nearest=origin-radius*sqrtf(fmaxf(0,1-bx*bx-by*by));
                int index=y*NX+x;
                if(far[index]!=65535 && far[index]<=nearest+.45f)continue;
                if(x*T<left)left=x*T;
                if(y*T<top)top=y*T;
                if((x+1)*T>right)right=(x+1)*T;
                if((y+1)*T>bottom)bottom=(y+1)*T;
                float d=ex*ex+ey*ey;
                if(d<.9999f){
                    float end=origin-radius*sqrtf(1-d);
                    if(end>0 && end+.55f<far[index])far[index]=(uint16_t)(end+.55f);
                }
            }
        }
        if(left<x0)left=x0;
        if(top<y0)top=y0;
        if(right>x1)right=x1;
        if(bottom>y1)bottom=y1;
        if(left>=right||top>=bottom)left=right=top=bottom=0;
        uint32_t lo=left|(top<<16), hi=right|(bottom<<16);
        memcpy(v[0].rgba,&lo,4);
        memcpy(v[1].rgba,&hi,4);
    }
}
