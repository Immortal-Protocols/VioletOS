"""Build a compact offline map for VioletOS from an installed Lastbook region.
Reads the Lastbook data folder or its map.sqlite. Bounds are west south east north.
The output is a read-only Lastbook-format database for Maps and Compass.
"""
import argparse
import json
import os
from pathlib import Path
import sqlite3
import tempfile

def create(source, output, bounds):
    west, south, east, north = bounds
    if not (-180 <= west < east <= 180 and -90 <= south < north <= 90):
        raise ValueError("Invalid map bounds")
    files = [source] if source.is_file() else [source / "derived" / "geo" / n for n in ("national.sqlite","map.sqlite","water.sqlite")]
    if not any(p.is_file() for p in files[:2]): raise ValueError("No Lastbook map or national database")
    if output.resolve() in {p.resolve() for p in files}: raise ValueError("Output must be separate from source")
    output.parent.mkdir(parents=True,exist_ok=True)
    fd,stage=tempfile.mkstemp(dir=output.parent);os.close(fd)
    try:
        with sqlite3.connect(stage) as out:
            out.executescript("""CREATE TABLE feat(id INTEGER PRIMARY KEY,layer TEXT,cls TEXT,name TEXT,minz INT,geom BLOB);
                CREATE VIRTUAL TABLE feat_idx USING rtree(id,minx,maxx,miny,maxy,minz,maxz);
                CREATE TABLE poi(id INTEGER PRIMARY KEY,cls TEXT,name TEXT,lon REAL,lat REAL);
                CREATE INDEX poi_region ON poi(lon,lat);
                CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT);""")
            out.executemany("INSERT INTO meta VALUES(?,?)",[("bounds",",".join(map(str,bounds))),("source","Lastbook · © OpenStreetMap contributors · ODbL")])
            for path in files:
                if not path.is_file(): continue
                with sqlite3.connect(path.resolve().as_uri()+"?mode=ro",uri=True) as db:
                    tables = {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
                    columns = {r[1] for r in db.execute("PRAGMA table_info(feat)")}
                    if {"feat","feat_idx"} <= tables and {"cls","name","geom","layer","minz"} <= columns:
                        for row in db.execute("""SELECT f.layer, f.cls, f.name, f.minz, f.geom, i.minx,i.maxx,i.miny,i.maxy,i.minz,i.maxz
                           FROM feat_idx i JOIN feat f ON i.id=f.id WHERE i.maxx>=? AND i.minx<=? AND i.maxy>=? AND i.miny<=?""",(west,east,south,north)):
                            key=out.execute("INSERT INTO feat(layer,cls,name,minz,geom) VALUES(?,?,?,?,?)",row[:5]).lastrowid
                            out.execute("INSERT INTO feat_idx VALUES(?,?,?,?,?,?,?)",(key,*row[5:]))
                    if "poi" in tables:
                        out.executemany("INSERT INTO poi(cls,name,lon,lat) VALUES(?,?,?,?)",db.execute(
                            "SELECT cls,name,lon,lat FROM poi WHERE lon BETWEEN ? AND ? AND lat BETWEEN ? AND ?",(west,east,south,north)))
            if not out.execute("SELECT 1 FROM feat LIMIT 1").fetchone(): raise ValueError("The map set has no features inside these bounds")
            out.commit()
        os.replace(stage,output)
    finally:
        Path(stage).unlink(missing_ok=True)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("source",type=Path);p.add_argument("output",type=Path)
    p.add_argument("--bounds",nargs=4,type=float,required=True,metavar=("W","S","E","N"))
    a=p.parse_args();create(a.source,a.output,a.bounds)
