#!/usr/bin/env python3
"""Pack the OS Store's own pictures (apps/open/osstore/src/ships) small: python3 tools/osstore_pack.py [FILES]
Run it after tools/osstore_pictures.py. The Mac app carries this source, and there is a limit to it
(companion/mac/scripts/test_mac_release_scripts.py). A picture in full colour gets a palette (no tone is further than
4 of 255 from what it was, or it is left as it is); every picture is then packed with the row filters that suit it best,
the same pixel for pixel. Needs Pillow."""
import collections, glob, os, struct, sys, zlib
from PIL import Image

def chunks(b):
    i=8
    while i<len(b):
        L=struct.unpack('>I',b[i:i+4])[0]; yield b[i+4:i+8], b[i+8:i+8+L]; i+=12+L
def unfilter(raw,h,st,bpp):
    out=[]; prev=bytearray(st); p=0
    for _ in range(h):
        f=raw[p]; r=bytearray(raw[p+1:p+1+st]); p+=1+st
        for i in range(st):
            a=r[i-bpp] if i>=bpp else 0; b=prev[i]; c=prev[i-bpp] if i>=bpp else 0
            if f==1: r[i]=(r[i]+a)&255
            elif f==2: r[i]=(r[i]+b)&255
            elif f==3: r[i]=(r[i]+((a+b)>>1))&255
            elif f==4:
                q=a+b-c; pa,pb,pc=abs(q-a),abs(q-b),abs(q-c); r[i]=(r[i]+(a if pa<=pb and pa<=pc else b if pb<=pc else c))&255
        out.append(bytes(r)); prev=r
    return out
def filt(f,r,prev,bpp):
    n=len(r)
    if f==0: return bytes(r)
    o=bytearray(n)
    for i in range(n):
        a=r[i-bpp] if i>=bpp else 0; b=prev[i]; c=prev[i-bpp] if i>=bpp else 0
        if f==1: v=a
        elif f==2: v=b
        elif f==3: v=(a+b)>>1
        else:
            q=a+b-c; pa,pb,pc=abs(q-a),abs(q-b),abs(q-c); v=a if pa<=pb and pa<=pc else b if pb<=pc else c
        o[i]=(r[i]-v)&255
    return bytes(o)
def pack(path,write=False):
    b=open(path,'rb').read(); cs=list(chunks(b)); w,h,bd,ct,_,_,il=struct.unpack('>IIBBBBB',cs[0][1])
    if bd!=8 or il: return path,len(b),len(b)
    bpp={0:1,2:3,3:1,4:2,6:4}[ct]; st=w*bpp
    rows=unfilter(zlib.decompress(b''.join(d for k,d in cs if k==b'IDAT')),h,st,bpp)
    F=[]; prev=bytes(st)
    for r in rows: F.append([filt(f,r,prev,bpp) for f in range(5)]); prev=r
    tries=[b''.join(bytes([f])+x[f] for x in F) for f in range(5)]
    ad=lambda x: min(range(5),key=lambda f: sum(v if v<128 else 256-v for v in x[f]))
    tries.append(b''.join(bytes([k])+x[k] for x in F for k in [ad(x)]))
    best=None
    for t in tries:
        for s in (0,1,2,3):
            c=zlib.compressobj(9,8,15,9,s); z=c.compress(t)+c.flush()
            if best is None or len(z)<len(best): best=z
    out=b[:8]
    for k,d in [(k,d) for k,d in cs if k in(b'IHDR',b'PLTE',b'tRNS')]+[(b'IDAT',best),(b'IEND',b'')]:
        out+=struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d))
    if len(out)<len(b):
        assert unfilter(zlib.decompress(best),h,st,bpp)==rows
        if write: open(path,'wb').write(out)
        return path,len(b),len(out)
    return path,len(b),len(b)


def choose(c):
    grey=[k for k in c if max(k)-min(k)<=2]; other=[k for k in c if max(k)-min(k)>2]; room=min(len(other),112)
    # the few with a colour: those far from each other first, weighted by how often they are seen
    far=[]; left={k:1e9 for k in other}
    while len(far)<room and left:
        k=max(left,key=lambda q:left[q]*(c[q]**.5)); far.append(k); del left[k]
        for q in left: left[q]=min(left[q],sum((a-b)**2 for a,b in zip(q,k)))
    n=256-len(far); first=[k for k,_ in collections.Counter({k:c[k] for k in grey}).most_common(n*2//3)]; rest=sorted((k for k in grey if k not in first)); m=n-len(first)
    first+=[rest[i*len(rest)//m] for i in range(m)] if len(rest)>m else rest
    return first+far


def palette(path):
    im = Image.open(path)
    if im.mode != "RGB":
        return
    px = list(im.getdata()); c = collections.Counter(px); keep = choose(c); at = {k: i for i, k in enumerate(keep)}; worst = 0
    for k in c:
        if k not in at:
            j = min(range(len(keep)), key=lambda i: sum((a - b) ** 2 for a, b in zip(k, keep[i])))
            worst = max(worst, max(abs(a - b) for a, b in zip(k, keep[j]))); at[k] = j
    if worst > 4:
        return
    p = Image.new("P", im.size); p.putpalette([v for k in keep for v in k] + [0] * (768 - 3 * len(keep))); p.putdata([at[k] for k in px]); p.save(path, optimize=True)


if __name__ == "__main__":
    files = sys.argv[1:] or sorted(glob.glob(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../apps/open/osstore/src/ships/*.png")))
    was = sum(map(os.path.getsize, files))
    for f in files:
        palette(f); pack(f, True)
    print(len(files), "pictures,", was // 1024, "KB ->", sum(map(os.path.getsize, files)) // 1024, "KB")
