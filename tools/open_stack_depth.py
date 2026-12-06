#!/usr/bin/env python3
"""How much stack the Open Runtime needs on one call path (AArch64 builds).

    objdump -d --no-show-raw-insn build/sel4/<image>/packages/open.elf > open.dis
    python3 tools/open_stack_depth.py open.dis process3run17 8sentinel6sha256

Adds up the frames (stack probes included) along the costliest direct-call
path between two functions named by a piece of their symbol. The runtime's
stack is 64 KiB (supervisor.c OPEN_STACK_PAGES = 16): Home's "open /apps/NAME"
goes run -> Runtime::run -> dispatch -> write -> system -> launch -> sentinel,
and ran off the end when the app motion's scratch rows were inlined into
Runtime::run (65 KiB on that path; 42 KiB before). Indirect calls are not
followed, so the answer is a floor.
"""
import re,sys
lines=open(sys.argv[1]).read().split('\n')
frames={}; calls={}; cur=None; addr={}
for l in lines:
    m=re.match(r'^([0-9a-f]+) <(.+)>:',l)
    if m: cur=m.group(2); frames[cur]=0; calls[cur]=set(); addr[cur]=int(m.group(1),16); probe=False; continue
    if cur is None: continue
    m=re.search(r'\tsub\tsp, sp, #(0x[0-9a-f]+|\d+)(?:, lsl #(\d+))?',l)
    if m:
        v=int(m.group(1),0)<<(int(m.group(2)) if m.group(2) else 0)
        frames[cur]+=v
    m=re.search(r'\tsub\tx9, sp, #(0x[0-9a-f]+|\d+)(?:, lsl #(\d+))?',l)
    if m and frames[cur]<0x100:
        frames[cur]+=(int(m.group(1),0)<<(int(m.group(2)) if m.group(2) else 0))-0x1000  # probe loop counts one 0x1000 itself
    m=re.search(r'\tstp\t.*\[sp, #-(0x[0-9a-f]+|\d+)\]!',l)
    if m: frames[cur]+=int(m.group(1),0)
    m=re.search(r'\tbl?\t0x[0-9a-f]+ <([^+>]+)>',l)
    if m and m.group(1)!=cur: calls[cur].add(m.group(1))
def short(n):
    return re.sub(r'17h[0-9a-f]{16}E$','',n)[:90]
def find(sub):
    r=[n for n in frames if sub in n]
    return r
src=find(sys.argv[2])[0]; dst=find(sys.argv[3])[0]
print("from",short(src),frames[src],"to",short(dst))
# max-cost path src->dst, DFS with memo, ignoring cycles
sys.setrecursionlimit(10000)
memo={}; onpath=set()
def best(n):
    if n==dst: return (frames[n],[n])
    if n in memo: return memo[n]
    if n in onpath: return None
    onpath.add(n); b=None
    for c in calls.get(n,()):
        if c not in frames: continue
        r=best(c)
        if r and (b is None or r[0]>b[0]): b=r
    onpath.discard(n)
    res=(frames[n]+b[0],[n]+b[1]) if b else None
    memo[n]=res
    return res
r=best(src)
if r:
    print("total",r[0])
    for n in r[1]: print(f"{frames[n]:6d} {short(n)}")
else: print("no direct path")
