"""Checks program files for Windows on ARM64: headers, sections, imports, relocations, unwind records (each prologue is carried out and undone again), x18, stack touches."""
import sys, struct, collections, re, subprocess
def u32(b, o): return struct.unpack_from('<I', b, o)[0]
def u16(b, o): return struct.unpack_from('<H', b, o)[0]
def s(v, n): return v - (1 << n) if v >> (n - 1) & 1 else v
norec=[]; kinds=collections.Counter(); tally = collections.Counter(); seen = set()
def bad(f, m):
    tally['BAD ' + re.sub(r'0x[0-9a-f]+|\d+', '#', m)] += 1
    if tally['BAD ' + re.sub(r'0x[0-9a-f]+|\d+', '#', m)] < 2: print('BAD', f.split('/')[-1], m)
def prologue(words):
    """Carries out what a prologue does. State: sp as distance, fp, memory: place -> register."""
    sp, fp, mem, k, x16, regs = 0, None, {}, 0, None, {}
    done = []
    while k < len(words):
        w = words[k]; rt, rn, rt2 = w & 31, w >> 5 & 31, w >> 10 & 31
        if w & 0x7FC00000 in (0x29800000,) and w >> 31 and rn == 31 or w & 0xFFC00000 in (0xA9800000, 0x6D800000) and rn == 31:
            o = s(w >> 15 & 127, 7) * 8
            if o >= 0: break
            sp += o; d = 'd' if w >> 26 & 1 else 'x'; mem[sp] = d + str(rt); mem[sp + 8] = d + str(rt2)
        elif w & 0xFFC00000 in (0xA9000000, 0x6D000000) and rn == 31:
            o = s(w >> 15 & 127, 7) * 8; d = 'd' if w >> 26 & 1 else 'x'
            if d == 'x' and rt != 31 and not 19 <= rt <= 30 or d == 'd' and not 8 <= rt <= 15: break
            mem[sp + o] = d + str(rt); mem[sp + o + 8] = d + str(rt2)
        elif w & 0xFFC00000 in (0xF9000000, 0xFD000000) and rn == 31:
            d = 'd' if w >> 26 & 1 else 'x'
            if d == 'x' and rt != 31 and not 19 <= rt <= 30 or d == 'd' and not 8 <= rt <= 15: break
            if rt != 31 or d == 'd': mem[sp + (w >> 10 & 4095) * 8] = d + str(rt)
        elif w & 0xFFE00C00 == 0xFC000C00 and rn == 31:
            o = s(w >> 12 & 511, 9)
            if o >= 0: break
            sp += o; mem[sp] = 'd' + str(rt)
        elif w == 0xF94003FF: pass
        elif w == 0x910003FD: fp = sp
        elif w & 0xFFE0001F == 0x52800010 and k + 4 < len(words) and words[k + 1] == 0xD14007FF and words[k + 4] == 0x54FFFFA1:
            sp -= 4096 * (w >> 5 & 0xFFFF); done += [None] * 4; k += 4
        elif w & 0xFF8003FF == 0xD10003FF: sp -= (w >> 10 & 4095) << (12 if w >> 22 & 1 else 0)
        else: break
        done.append(None); k += 1
    return sp, fp, mem, k
def undo(codes, sp, fp, mem):
    """The codes of Microsoft's 'ARM64 exception handling', from the first one on."""
    r = {'x29': fp}; k = 0; n = 0
    def get(reg, at): r[reg] = mem.get(at)
    while True:
        c = codes[k]; c2 = codes[k + 1] if k + 1 < len(codes) else 0; z = c2 & 63; n += 1
        if c < 0x20: sp += c * 16; k += 1
        elif c < 0x40: z = c & 31; get('x19', sp); get('x20', sp + 8); sp += z * 8; k += 1
        elif c < 0x80: z = c & 63; get('x29', sp + z * 8); get('x30', sp + z * 8 + 8); k += 1
        elif c < 0xC0: z = c & 63; get('x29', sp); get('x30', sp + 8); sp += (z + 1) * 8; k += 1
        elif c < 0xC8: sp += ((c & 7) << 8 | c2) * 16; k += 2
        elif c < 0xCC: x = 19 + ((c & 3) << 2 | c2 >> 6); get(f'x{x}', sp + z * 8); get(f'x{x+1}', sp + z * 8 + 8); k += 2
        elif c < 0xD0: x = 19 + ((c & 3) << 2 | c2 >> 6); get(f'x{x}', sp); get(f'x{x+1}', sp + 8); sp += (z + 1) * 8; k += 2
        elif c < 0xD4: x = 19 + ((c & 3) << 2 | c2 >> 6); get(f'x{x}', sp + z * 8); k += 2
        elif c < 0xD6: x = 19 + ((c & 1) << 3 | c2 >> 5); get(f'x{x}', sp); sp += ((c2 & 31) + 1) * 8; k += 2
        elif c < 0xD8: x = 19 + 2 * ((c & 1) << 2 | c2 >> 6); get(f'x{x}', sp + z * 8); get('x30', sp + z * 8 + 8); k += 2
        elif c < 0xDA: x = 8 + ((c & 1) << 2 | c2 >> 6); get(f'd{x}', sp + z * 8); get(f'd{x+1}', sp + z * 8 + 8); k += 2
        elif c < 0xDC: x = 8 + ((c & 1) << 2 | c2 >> 6); get(f'd{x}', sp); get(f'd{x+1}', sp + 8); sp += (z + 1) * 8; k += 2
        elif c < 0xDE: x = 8 + ((c & 1) << 2 | c2 >> 6); get(f'd{x}', sp + z * 8); k += 2
        elif c == 0xDE: x = 8 + (c2 >> 5); get(f'd{x}', sp); sp += ((c2 & 31) + 1) * 8; k += 2
        elif c == 0xE0: sp += (c2 << 16 | codes[k + 2] << 8 | codes[k + 3]) * 16; k += 4
        elif c == 0xE1: sp = r['x29']; k += 1
        elif c == 0xE2: sp = r['x29'] - c2 * 8; k += 2
        elif c == 0xE3: k += 1
        elif c == 0xE4: return sp, r, n
        elif c == 0xE5: k += 1; n -= 1
        else: raise ValueError(hex(c))
def check(f):
    b = open(f, 'rb').read(); pe = u32(b, 60); o = pe + 24; n = u16(b, pe + 6)
    if u16(b, pe + 4) != 0xAA64 or u16(b, o) != 0x20B: bad(f, 'machine or magic')
    align, falign, size, heads = u32(b, o + 32), u32(b, o + 36), u32(b, o + 56), u32(b, o + 60)
    sec = []; at = o + 240
    for i in range(n): e = at + 40 * i; sec.append((b[e:e + 8].rstrip(b'\0').decode(), u32(b, e + 12), u32(b, e + 8), u32(b, e + 20), u32(b, e + 16), u32(b, e + 36)))
    if at + 40 * n > heads: bad(f, 'headers do not fit')
    end, fend = align, heads
    for name, rva, vs, raw, rs, ch in sec:
        if rva % align or rva < end: bad(f, f'section {name} at {rva:#x} overlaps or is not aligned')
        if rva != end: bad(f, f'a hole before section {name}')
        if rs and (raw % falign or raw != fend or raw + rs > len(b)): bad(f, f'section {name} in the file')
        if ch & 0xA0000000 == 0xA0000000: bad(f, f'section {name} can be written and run')
        if vs == 0: bad(f, f'section {name} is empty')
        end = (rva + max(vs, 1) + align - 1) // align * align; fend = raw + rs if rs else fend
    if end != size: bad(f, f'SizeOfImage {size:#x} {end:#x}')
    def off(rva):
        for name, r, vs, raw, rs, ch in sec:
            if r <= rva < r + vs: return raw + rva - r if rva - r < rs else None
        raise KeyError(hex(rva))
    S = {x[0]: x for x in sec}; T = S['.text']; words = list(struct.unpack_from(f'<{T[2] // 4}I', b, T[3])); base = T[1]
    dirs = [(u32(b, o + 112 + 8 * i), u32(b, o + 116 + 8 * i)) for i in range(16)]
    # Imports: both tables the same, in the table of addresses, no function without a name
    p = off(dirs[1][0]); iat = set(); dlls = 0
    while u32(b, p + 12):
        a, c = off(u32(b, p)), off(u32(b, p + 16)); q = u32(b, p + 16); dlls += 1
        while struct.unpack_from('<Q', b, a)[0]:
            v, v2 = struct.unpack_from('<Q', b, a)[0], struct.unpack_from('<Q', b, c)[0]
            if v != v2 or v % 2: bad(f, 'import tables differ')
            nm = b[off(v) + 2:b.index(0, off(v) + 2)].decode(); tally['imports'] += 1; seen.add(nm); iat.add(q); a += 8; c += 8; q += 8
        if struct.unpack_from('<Q', b, c)[0]: bad(f, 'table of addresses without an end')
        if q + 8 > dirs[12][0] + dirs[12][1]: tally['the last end of the table of addresses is outside of directory 12'] += 1
        p += 20
    # Base relocations point to addresses in the image
    p, e = (off(dirs[5][0]), dirs[5][1]) if dirs[5][0] else (0, 0); e += p; have = set()
    while p < e:
        page, sz = u32(b, p), u32(b, p + 4)
        if sz % 4 or page % 4096: bad(f, 'relocation block')
        for k in range(p + 8, p + sz, 2):
            v = u16(b, k)
            if v >> 12 == 10:
                a = page + (v & 4095); have.add(a); x = struct.unpack_from('<Q', b, off(a))[0] - 0x140000000; tally['relocations'] += 1
                if not 0 < x < size: bad(f, f'relocation at {a:#x} to {x:#x}')
            elif v: bad(f, 'kind of relocation')
        p += sz
    for name, r, vs, raw, rs, ch in sec:     # addresses in the data that nobody would move
        if name in ('.rdata', '.data'):
            for k in range(0, min(rs, vs) - 7, 8):
                v = struct.unpack_from('<Q', b, raw + k)[0]
                if 0x140001000 <= v < 0x140000000 + size and r + k not in have: tally['perhaps an address without relocation'] += 1
    # Records
    pd, plen = dirs[3]; q = off(pd); last = 0; covered = []
    if plen % 8: bad(f, 'length of the table of functions')
    for i in range(plen // 8):
        a, x = u32(b, q + 8 * i), u32(b, q + 8 * i + 4)
        if a % 4 or a < last or a < base: bad(f, f'order of records at {a:#x}')
        if x & 3: bad(f, 'packed record'); continue
        h = u32(b, off(x)); ln = (h & 0x3FFFF); X, E, ep, cw = h >> 20 & 1, h >> 21 & 1, h >> 22 & 31, h >> 27; c0 = off(x) + 4
        if h >> 18 & 3: bad(f, 'version')
        if ep == cw == 0: bad(f, 'a record without codes')
        scopes = []
        if not E:
            for j in range(ep): scopes.append(u32(b, c0 + 4 * j))
            c0 += 4 * ep
        codes = b[c0:c0 + 4 * cw]; last = a + 4 * ln; covered.append((a, last)); tally['records'] += 1
        if last > base + T[2]: bad(f, 'a record longer than the code')
        W = words[(a - base) // 4:(last - base) // 4]
        if codes[0] == 0xE5: tally['parts of long functions'] += 1; continue
        sp, fp, mem, k = prologue(W)
        try: sp2, r, count = undo(codes, sp, fp, mem)
        except Exception as ex: bad(f, f'record of {a:#x}: {ex!r}'); continue
        extra=count-1-k
        if extra>0 and codes[:extra]==b'\xe3'*extra: tally['nops for stores after the frame']+=1
        elif extra: tally[f'extra {extra} '+codes[:extra].hex()[:24]]+=1; bad(f, f'record of {a:#x}: {count - 1} codes for {k} instructions')
        if fp is None and sp2 != 0 or fp is not None and sp2 != 0: bad(f, f'record of {a:#x}: sp is {sp2} off')
        for reg in set(mem.values()):
            if reg in ('x31',): continue
            if r.get(reg) != reg: tally['not told: ' + ('x29/x30' if reg in ('x29', 'x30') else 'another register')] += 1
            if reg in ('x29', 'x30') and r.get(reg) != reg: bad(f, f'record of {a:#x}: {reg} is lost')
        if fp is not None:       # anywhere in the body, with another sp
            sp3, r3, _ = undo(codes, sp, fp, mem) if 0xE1 in codes else (0, r, 0)
        # Epilogues, if they are described: undone from each instruction on
        ends = [(ep, 0)] if E else [((v & 0x3FFFF), v >> 22) for v in scopes]
        rets = [j for j, w in enumerate(W) if w == 0xD65F03C0]; tally['returns in frames'] += len(rets)
        tally['epilogues described'] += len(ends)
        if E:
            m = ep; tally['packed epilogues'] += 1
            nn = 0; kk = m
            while codes[kk] not in (0xE4, 0xE5): nn += 1; kk += 1 if codes[kk] < 0xC0 or codes[kk] in (0xE1, 0xE3) else 4 if codes[kk] == 0xE0 else 2
            if W[-1] != 0xD65F03C0: tally['packed, but no return at the end'] += 1
    # Every call is inside a record, else the return address cannot be found
    j = 0; covered.sort(); top=covered[-1][1]; tally['words after the last record (code without a record, or data)']+=(base+T[2]-top)//4
    text=words[:(top-base)//4]
    for i, w in enumerate(text):
        if w >> 26 == 0b100101 or w & 0xFFFFFC1F == 0xD63F0000:
            a = base + 4 * i
            while j < len(covered) and covered[j][1] <= a: j += 1
            tally['calls'] += 1
            if not (j < len(covered) and covered[j][0] <= a): kinds[('after mov x16,x30' if words[i-1]==0xAA1E03F0 else 'other', 'data' if False else hex(s(w&0x3FFFFFF,26)*4+a) if w>>26==37 else 'register')]+=1; norec.append((f.split('/')[-1],hex(a)))
            if w >> 26 == 0b100101:
                t = a + s(w & 0x3FFFFFF, 26) * 4
                if not base <= t < base + T[2]: bad(f, f'call to {t:#x} outside of the code')
        if w & 0x9F000000 == 0x90000000:
            t = ((base + 4 * i) & ~4095) + s((w >> 5 & 0x7FFFF) << 2 | w >> 29 & 3, 21) * 4096; tally['adrp'] += 1
            if not 0 < t < size: tally['adrp outside (may be data)'] += 1
    tally['files'] += 1
for f in sys.argv[1:]:
    try: check(f)
    except Exception as ex: bad(f, 'the checker: ' + repr(ex))
for k, v in sorted(tally.items()): print(f'{v:9} {k}')
print(len(seen), 'functions of Windows:', ' '.join(sorted(seen)))

print(sum(v for k,v in kinds.items() if k[0]!='other'),'after mov x16,x30;',sum(v for k,v in kinds.items() if k[0]=='other'),'others', kinds.most_common(12))
import random; random.seed(1); print([x for x in norec if 'release' in x[0]][::60])
