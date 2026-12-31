# variants.py IN OUT_PREFIX: the program fill_small with parts of the way for short lists left out; its lists have 0 to 6 items
import re, struct, sys, os
src = open(sys.argv[1], 'rb').read()
def rel(at): return struct.unpack_from('<i', src, at)[0] + at + 4
nop = {3: b'\x0f\x1f\x00', 6: b'\x66\x0f\x1f\x44\x00\x00'}
def one(p, what):
    m = list(re.finditer(p, src, re.S))
    assert len(m) == 1, (what, len(m)); return m[0]
# setne dil; test dil,dil; jne
a = one(rb'\x40\x0f\x95\xc7(\x40\x84\xff)\x0f\x85....', 'setne')
# cmp rdx,9; jae; mov esi,0; mov r15d,1; jmp
b = one(rb'\x48\x83\xfa\x09\x0f\x83....(\xbe\0\0\0\0)(\x41\xbf\x01\0\0\0)\xe9(....)', 'fill')
# cmp rsi,0x21; jae; mov r12d,0; mov edx,0; mov r15d,1; jmp
c = one(rb'\x48\x83\xfe\x21\x0f\x83....(\x41\xbc\0\0\0\0)(\xba\0\0\0\0)(\x41\xbf\x01\0\0\0)\xe9(....)', 'sum')
def jump(at, to): return b'\xe9' + struct.pack('<i', to - at - 5)
def flags(d): d[a.start(1):a.end(1)] = nop[3]
def ones(d):
    for m, g in (b, 2), (c, 3):
        at = m.start(g); d[at:at + 5] = jump(at, rel(m.start(g + 1)))
def straight(d):
    at = b.start(); d[at:at + 5] = b[1]; d[at + 5:at + 10] = jump(at + 5, rel(b.start(3)))
def straight_sum(d):
    at = c.start(); d[at:at + 6] = c[1]; d[at + 6:at + 11] = c[2]; d[at + 11:at + 16] = jump(at + 11, rel(c.start(4)))
for name, fs in dict(asis=[], flags=[flags], ones=[ones], straight=[straight], sum=[straight_sum], all=[flags, ones, straight], every=[flags, ones, straight, straight_sum]).items():
    d = bytearray(src)
    for f in fs: f(d)
    open(sys.argv[2] + name, 'wb').write(d); os.chmod(sys.argv[2] + name, 0o755)
