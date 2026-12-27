"""Bound work in validated, optimized fragment SPIR-V before developer signing.

Only the ordinary glslc counter loop is accepted. This is a conservative
compiler policy, not a substitute for GPU preemption or fault recovery.
"""
import struct

# SPIR-V core opcodes, used only after spirv-val.
INT, CONSTANT, CALL, IADD, LESS = 21, 43, 57, 128, 177
PHI, LOOP, LABEL, BRANCH, CONDITIONAL = 245, 246, 248, 249, 250

def check(binary):
    if len(binary) > 65536:
        raise ValueError("fragment module over 64 KiB")
    words = struct.unpack("<%dI" % (len(binary)//4), binary)
    at = 5
    ints, constants, blocks = set(), {}, {}
    loops, count, current = [], 0, None
    while at < len(words):
        n, op = divmod(words[at],65536)
        if n == 0 or at+n > len(words):
            raise ValueError("truncated fragment instruction")
        args = words[at+1:at+n]
        at += n
        count += 1
        if op == INT and args[1:] == (32,1):
            ints.add(args[0])
        if op == CONSTANT and args[0] in ints:
            constants[args[1]] = args[2]
        if op == CALL:
            raise ValueError("expected inlined fragment functions")
        if op == LABEL:
            current = args[0]
            blocks[current] = []
        if current is not None:
            blocks[current].append((op,args))
        if op == LOOP:
            loops.append((current,args[0],args[1]))
    if len(loops) > 4 or count > 2048:
        raise ValueError("fragment exceeds the developer instruction or loop budget")
    iterations = 1
    for header, exit_id, step in loops:
        head, tail = blocks[header], blocks[step]
        if (len(head) < 5 or head[-3][0] != LESS or head[-2][0] != LOOP
                or head[-1][0] != CONDITIONAL or head[-1][1][2] != exit_id
                or len(tail) < 3 or tail[-1] != (BRANCH,(header,)) or tail[-2][0] != IADD):
            raise ValueError("expected a bounded incrementing for-loop")
        _, cond, index, stop = head[-3][1]
        typ, inc, value, one = tail[-2][1]
        phi = next((a for op,a in head if op==PHI and a[1]==index), ())
        if (typ not in ints or head[-1][1][0] != cond or value != index
                or constants.get(one) != 1 or len(phi)!=6 or phi[0]!=typ
                or constants.get(phi[2]) != 0 or phi[4:]!=(inc,step)
                or not 1 <= constants.get(stop,0) <= 16):
            raise ValueError("fragment needs a fixed loop bound of 1 to 16")
        # Count as nested even when sequential, so the bound is conservative.
        iterations *= constants[stop]
        if iterations > 64:
            raise ValueError("combined fragment loop budget exceeded")
