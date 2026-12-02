"""Pack an offline Lastbook SQLite extract for the handset's read-only map renderer.

Keep Lastbook's delta-encoded geometry. A small directory of spatial blocks lets
the handset seek to the visible area without shipping a SQL engine in each app.
"""
import argparse
import math
from pathlib import Path
import sqlite3
import struct
import tempfile

MAGIC = b"VLATLAS1"
HEADER = struct.Struct("<4iQI")
RECORD = struct.Struct("<4iBHHHI")
MILLION = 1_000_000
LIMIT = 4 * 1024 * 1024

def box(w,s,e,n):
    return (math.floor(w*MILLION), math.floor(s*MILLION), math.ceil(e*MILLION), math.ceil(n*MILLION))

def pack(source, output):
    source,output=Path(source),Path(output)
    if source.resolve()==output.resolve(): raise ValueError("The source must be separate")
    output.parent.mkdir(parents=True,exist_ok=True)
    with sqlite3.connect(source.resolve().as_uri()+"?mode=ro",uri=True) as db, tempfile.TemporaryFile() as body:
        directory=[]
        entries=bytearray()
        envelope=None
        key=None
        def flush():
            nonlocal entries,envelope
            if entries:
                directory.append((*envelope,body.tell(),len(entries)))
                body.write(entries)
            entries=bytearray()
            envelope=None
        def append(tag,layer,cls,name,bounds,geom):
            nonlocal key,envelope
            left,bottom,right,top=bounds
            cell=((left+right)//40000,(bottom+top)//40000,tag,layer=="building")
            layer,cls,name=(str(t or "").encode("utf-8") for t in (layer,cls,name))
            if not all(len(t)<=65535 for t in (layer,cls,name)) or len(geom)>LIMIT-2048: return
            rec=RECORD.pack(*bounds,tag,len(layer),len(cls),len(name),len(geom))+layer+cls+name+geom
            if cell!=key or len(entries)+len(rec)>LIMIT: flush()
            key=cell
            envelope=bounds if envelope is None else (min(left,envelope[0]),min(bottom,envelope[1]),max(right,envelope[2]),max(top,envelope[3]))
            entries.extend(rec)
        for layer,cls,name,w,s,e,n,geom in db.execute("""SELECT f.layer,f.cls,f.name,i.minx,i.miny,i.maxx,i.maxy,f.geom
            FROM feat_idx i JOIN feat f ON i.id=f.id ORDER BY f.layer='building',
            CAST((i.minx+i.maxx)*25 AS INT),CAST((i.miny+i.maxy)*25 AS INT),f.id"""):
            append(0,layer,cls,name,box(w,s,e,n),geom)
        for cls,name,lon,lat in db.execute("SELECT cls,name,lon,lat FROM poi ORDER BY CAST(lon*50 AS INT),CAST(lat*50 AS INT),id"):
            append(1,"",cls,name,box(lon,lat,lon,lat),b"")
        flush()
        if not directory: raise ValueError("The source has no map records")
        with tempfile.NamedTemporaryFile(dir=output.parent,delete=False) as dest:
            stage=Path(dest.name)
            try:
                dest.write(MAGIC+struct.pack("<I",len(directory)))
                base=12+HEADER.size*len(directory)
                for w,s,e,n,offset,size in directory:
                    dest.write(HEADER.pack(w,s,e,n,offset+base,size))
                body.seek(0)
                import shutil
                shutil.copyfileobj(body,dest)
                dest.flush()
                stage.replace(output)
            finally:
                stage.unlink(missing_ok=True)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("source",type=Path);p.add_argument("output",type=Path)
    args=p.parse_args();pack(args.source,args.output)
