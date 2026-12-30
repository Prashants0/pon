#ifdef __APPLE__
#define EXT(x) _##x
#else
#define EXT(x) x
#endif
	.text
	.p2align 6
	.globl EXT(pon_0)
EXT(pon_0):
stp x29, x30, [sp, #-0x10]!
mov x29, sp
mov x8, x1
mov x9, x0
mov w0, #0x8
bl keep_malloc
cbz x0, Lpon_0_000e88
str x8, [x0]
ldr x8, [x9]
ldr x10, [x9, #0x10]
mov w11, #0x4
mov w12, #0x0
mov w7, #0x1
mov w9, #0x1
cbz x10, Lpon_0_000d5c
Lpon_0_000b90:
add x13, x8, x12, lsl #4
ldr x14, [x13]
cmp x14, #0x4
b.hs Lpon_0_000c68
cbnz x14, Lpon_0_000bbc
ldr x13, [x13, #0x8]
cmp x7, x9
b.eq Lpon_0_000d70
Lpon_0_000bb0:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
b Lpon_0_000d08
Lpon_0_000bbc:
cmp x14, #0x1
b.ne Lpon_0_000bf8
cbz x7, Lpon_0_000dc4
sub x15, x7, #0x1
cmp x7, #0x1
b.eq Lpon_0_000db0
ldr x14, [x0, x15, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
add x14, x14, x7
cmp x9, x13
b.eq Lpon_0_000d90
Lpon_0_000bec:
str x14, [x0, x13, lsl #3]
mov x7, x15
b Lpon_0_000d08
Lpon_0_000bf8:
cmp x14, #0x2
b.ne Lpon_0_000c34
cbz x7, Lpon_0_000e0c
sub x13, x7, #0x1
cmp x7, #0x1
b.eq Lpon_0_000df8
ldr x15, [x0, x13, lsl #3]
sub x14, x7, #0x2
ldr x7, [x0, x14, lsl #3]
mul x15, x15, x7
cmp x9, x14
b.eq Lpon_0_000dd8
Lpon_0_000c28:
str x15, [x0, x14, lsl #3]
mov x7, x13
b Lpon_0_000d08
Lpon_0_000c34:
cbz x7, Lpon_0_000e54
sub x14, x7, #0x1
cmp x7, #0x1
b.eq Lpon_0_000e40
ldr x15, [x0, x14, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
sub x15, x7, x15
cmp x9, x13
b.eq Lpon_0_000e20
Lpon_0_000c5c:
str x15, [x0, x13, lsl #3]
mov x7, x14
b Lpon_0_000d08
Lpon_0_000c68:
cmp x14, #0x6
b.hs Lpon_0_000cc8
cmp x14, #0x4
b.ne Lpon_0_000c9c
sub x13, x7, #0x1
cmp x13, x7
b.hs Lpon_0_000e90
ldr x13, [x0, x13, lsl #3]
cmp x7, x9
b.eq Lpon_0_000e68
Lpon_0_000c90:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
b Lpon_0_000d08
Lpon_0_000c9c:
sub x13, x7, #0x1
sub x14, x7, #0x2
cmp x13, x7
b.hs Lpon_0_000ea4
cmp x14, x7
b.hs Lpon_0_000eb8
ldr x6, [x0, x13, lsl #3]
ldr x15, [x0, x14, lsl #3]
str x6, [x0, x14, lsl #3]
str x15, [x0, x13, lsl #3]
b Lpon_0_000d08
Lpon_0_000cc8:
cmp x14, #0x6
b.ne Lpon_0_000ce0
sub x13, x7, #0x1
cmp x7, #0x0
csel x7, x13, xzr, ne
b Lpon_0_000d08
Lpon_0_000ce0:
cmp x14, #0x7
b.ne Lpon_0_000d20
ldr x13, [x13, #0x8]
cbnz x7, Lpon_0_000cfc
mov w7, #0x0
mov x12, x13
b Lpon_0_000d18
Lpon_0_000cfc:
sub x7, x7, #0x1
ldr x14, [x0, x7, lsl #3]
cbnz x14, Lpon_0_000d68
Lpon_0_000d08:
add x12, x12, #0x1
cmp x12, x10
b.lo Lpon_0_000b90
b Lpon_0_000d20
Lpon_0_000d18:
cmp x12, x10
b.lo Lpon_0_000b90
Lpon_0_000d20:
mov w8, #0x0
b Lpon_0_000d38
Lpon_0_000d28:
sub x7, x7, #0x1
ldr x10, [x0, x7, lsl #3]
sub x10, x10, x8
add x8, x10, x8, lsl #5
Lpon_0_000d38:
cbnz x7, Lpon_0_000d28
cbz x9, Lpon_0_000d50
bl keep_free
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lpon_0_000d50:
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lpon_0_000d5c:
mov w7, #0x1
mov w9, #0x1
b Lpon_0_000d20
Lpon_0_000d68:
mov x12, x13
b Lpon_0_000d18
Lpon_0_000d70:
lsl x14, x9, #1
cmp x9, #0x2
csel x9, x11, x14, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_0_000bb0
bl EXT(abort)
brk #0x1
Lpon_0_000d90:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_0_000bec
bl EXT(abort)
brk #0x1
Lpon_0_000db0:
nop
nop
mov w1, #0x8
mov w2, #0x25
b Lpon_0_000ecc
Lpon_0_000dc4:
nop
nop
mov w1, #0x7
mov w2, #0x25
b Lpon_0_000ecc
Lpon_0_000dd8:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_0_000c28
bl EXT(abort)
brk #0x1
Lpon_0_000df8:
nop
nop
mov w1, #0xd
mov w2, #0x25
b Lpon_0_000ecc
Lpon_0_000e0c:
nop
nop
mov w1, #0xc
mov w2, #0x25
b Lpon_0_000ecc
Lpon_0_000e20:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_0_000c5c
bl EXT(abort)
brk #0x1
Lpon_0_000e40:
nop
nop
mov w1, #0x12
mov w2, #0x25
b Lpon_0_000ecc
Lpon_0_000e54:
nop
nop
mov w1, #0x11
mov w2, #0x25
b Lpon_0_000ecc
Lpon_0_000e68:
lsl x14, x9, #1
cmp x9, #0x1
csel x9, x11, x14, eq
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_0_000c90
bl EXT(abort)
brk #0x1
Lpon_0_000e88:
bl EXT(abort)
brk #0x1
Lpon_0_000e90:
mov x4, x7
mov x0, x13
mov w1, #0x16
mov w2, #0x1e
b Lpon_0_000ed8
Lpon_0_000ea4:
mov x4, x7
mov x0, x13
mov w1, #0x1b
mov w2, #0x17
b Lpon_0_000ed8
Lpon_0_000eb8:
mov x4, x7
mov x0, x14
mov w1, #0x1b
mov w2, #0x17
b Lpon_0_000ed8
Lpon_0_000ecc:
nop
nop
bl EXT(abort)
Lpon_0_000ed8:
nop
nop
bl EXT(abort)
	.p2align 6
	.globl EXT(copied_0)
EXT(copied_0):
stp x29, x30, [sp, #-0x10]!
mov x29, sp
mov x8, x1
mov x9, x0
mov w0, #0x8
bl keep_malloc
cbz x0, Lcopied_0_000e88
str x8, [x0]
ldr x8, [x9]
ldr x10, [x9, #0x10]
mov w11, #0x4
mov w12, #0x0
mov w7, #0x1
mov w9, #0x1
cbz x10, Lcopied_0_000d5c
Lcopied_0_000b90:
add x13, x8, x12, lsl #4
ldr x14, [x13]
cmp x14, #0x4
b.hs Lcopied_0_000c68
cbnz x14, Lcopied_0_000bbc
ldr x13, [x13, #0x8]
cmp x7, x9
b.eq Lcopied_0_000d70
Lcopied_0_000bb0:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000bbc:
cmp x14, #0x1
b.ne Lcopied_0_000bf8
cbz x7, Lcopied_0_000dc4
sub x15, x7, #0x1
cmp x7, #0x1
b.eq Lcopied_0_000db0
ldr x14, [x0, x15, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
add x14, x14, x7
cmp x9, x13
b.eq Lcopied_0_000d90
Lcopied_0_000bec:
str x14, [x0, x13, lsl #3]
mov x7, x15
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000bf8:
cmp x14, #0x2
b.ne Lcopied_0_000c34
cbz x7, Lcopied_0_000e0c
sub x13, x7, #0x1
cmp x7, #0x1
b.eq Lcopied_0_000df8
ldr x15, [x0, x13, lsl #3]
sub x14, x7, #0x2
ldr x7, [x0, x14, lsl #3]
mul x15, x15, x7
cmp x9, x14
b.eq Lcopied_0_000dd8
Lcopied_0_000c28:
str x15, [x0, x14, lsl #3]
mov x7, x13
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000c34:
cbz x7, Lcopied_0_000e54
sub x14, x7, #0x1
cmp x7, #0x1
b.eq Lcopied_0_000e40
ldr x15, [x0, x14, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
sub x15, x7, x15
cmp x9, x13
b.eq Lcopied_0_000e20
Lcopied_0_000c5c:
str x15, [x0, x13, lsl #3]
mov x7, x14
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000c68:
cmp x14, #0x6
b.hs Lcopied_0_000cc8
cmp x14, #0x4
b.ne Lcopied_0_000c9c
sub x13, x7, #0x1
cmp x13, x7
b.hs Lcopied_0_000e90
ldr x13, [x0, x13, lsl #3]
cmp x7, x9
b.eq Lcopied_0_000e68
Lcopied_0_000c90:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000c9c:
sub x13, x7, #0x1
sub x14, x7, #0x2
cmp x13, x7
b.hs Lcopied_0_000ea4
cmp x14, x7
b.hs Lcopied_0_000eb8
ldr x6, [x0, x13, lsl #3]
ldr x15, [x0, x14, lsl #3]
str x6, [x0, x14, lsl #3]
str x15, [x0, x13, lsl #3]
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000cc8:
cmp x14, #0x6
b.ne Lcopied_0_000ce0
sub x13, x7, #0x1
cmp x7, #0x0
csel x7, x13, xzr, ne
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000ce0:
cmp x14, #0x7
b.ne Lcopied_0_000d20
ldr x13, [x13, #0x8]
cbnz x7, Lcopied_0_000cfc
mov w7, #0x0
mov x12, x13
b Lcopied_0_000d18
Lcopied_0_000cfc:
sub x7, x7, #0x1
ldr x14, [x0, x7, lsl #3]
cbnz x14, Lcopied_0_000d68
Lcopied_0_000d08:
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_0_000b90
b Lcopied_0_000d20
Lcopied_0_000d18:
cmp x12, x10
b.lo Lcopied_0_000b90
Lcopied_0_000d20:
mov w8, #0x0
b Lcopied_0_000d38
Lcopied_0_000d28:
sub x7, x7, #0x1
ldr x10, [x0, x7, lsl #3]
sub x10, x10, x8
add x8, x10, x8, lsl #5
Lcopied_0_000d38:
cbnz x7, Lcopied_0_000d28
cbz x9, Lcopied_0_000d50
bl keep_free
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lcopied_0_000d50:
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lcopied_0_000d5c:
mov w7, #0x1
mov w9, #0x1
b Lcopied_0_000d20
Lcopied_0_000d68:
mov x12, x13
b Lcopied_0_000d18
Lcopied_0_000d70:
lsl x14, x9, #1
cmp x9, #0x2
csel x9, x11, x14, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_0_000bb0
bl EXT(abort)
brk #0x1
Lcopied_0_000d90:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_0_000bec
bl EXT(abort)
brk #0x1
Lcopied_0_000db0:
nop
nop
mov w1, #0x8
mov w2, #0x25
b Lcopied_0_000ecc
Lcopied_0_000dc4:
nop
nop
mov w1, #0x7
mov w2, #0x25
b Lcopied_0_000ecc
Lcopied_0_000dd8:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_0_000c28
bl EXT(abort)
brk #0x1
Lcopied_0_000df8:
nop
nop
mov w1, #0xd
mov w2, #0x25
b Lcopied_0_000ecc
Lcopied_0_000e0c:
nop
nop
mov w1, #0xc
mov w2, #0x25
b Lcopied_0_000ecc
Lcopied_0_000e20:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_0_000c5c
bl EXT(abort)
brk #0x1
Lcopied_0_000e40:
nop
nop
mov w1, #0x12
mov w2, #0x25
b Lcopied_0_000ecc
Lcopied_0_000e54:
nop
nop
mov w1, #0x11
mov w2, #0x25
b Lcopied_0_000ecc
Lcopied_0_000e68:
lsl x14, x9, #1
cmp x9, #0x1
csel x9, x11, x14, eq
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_0_000c90
bl EXT(abort)
brk #0x1
Lcopied_0_000e88:
bl EXT(abort)
brk #0x1
Lcopied_0_000e90:
mov x4, x7
mov x0, x13
mov w1, #0x16
mov w2, #0x1e
b Lcopied_0_000ed8
Lcopied_0_000ea4:
mov x4, x7
mov x0, x13
mov w1, #0x1b
mov w2, #0x17
b Lcopied_0_000ed8
Lcopied_0_000eb8:
mov x4, x7
mov x0, x14
mov w1, #0x1b
mov w2, #0x17
b Lcopied_0_000ed8
Lcopied_0_000ecc:
nop
nop
bl EXT(abort)
Lcopied_0_000ed8:
nop
nop
bl EXT(abort)
	.p2align 6
	.globl EXT(swap_0)
EXT(swap_0):
stp x29, x30, [sp, #-0x10]!
mov x29, sp
mov x8, x1
mov x9, x0
mov w0, #0x8
bl keep_malloc
cbz x0, Lswap_0_000e88
str x8, [x0]
ldr x8, [x9]
ldr x10, [x9, #0x10]
mov w11, #0x4
mov w12, #0x0
mov w7, #0x1
mov w9, #0x1
cbz x10, Lswap_0_000d5c
Lswap_0_000b90:
add x13, x8, x12, lsl #4
ldr x14, [x13]
cmp x14, #0x4
b.hs Lswap_0_000c68
cbnz x14, Lswap_0_000bbc
ldr x13, [x13, #0x8]
cmp x7, x9
b.eq Lswap_0_000d70
Lswap_0_000bb0:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000bbc:
cmp x14, #0x1
b.ne Lswap_0_000bf8
cbz x7, Lswap_0_000dc4
sub x15, x7, #0x1
cmp x7, #0x1
b.eq Lswap_0_000db0
ldr x14, [x0, x15, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
add x14, x14, x7
cmp x9, x13
b.eq Lswap_0_000d90
Lswap_0_000bec:
str x14, [x0, x13, lsl #3]
mov x7, x15
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000bf8:
cmp x14, #0x2
b.ne Lswap_0_000c34
cbz x7, Lswap_0_000e0c
sub x13, x7, #0x1
cmp x7, #0x1
b.eq Lswap_0_000df8
ldr x15, [x0, x13, lsl #3]
sub x14, x7, #0x2
ldr x7, [x0, x14, lsl #3]
mul x15, x15, x7
cmp x9, x14
b.eq Lswap_0_000dd8
Lswap_0_000c28:
str x15, [x0, x14, lsl #3]
mov x7, x13
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000c34:
cbz x7, Lswap_0_000e54
sub x14, x7, #0x1
cmp x7, #0x1
b.eq Lswap_0_000e40
ldr x15, [x0, x14, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
sub x15, x7, x15
cmp x9, x13
b.eq Lswap_0_000e20
Lswap_0_000c5c:
str x15, [x0, x13, lsl #3]
mov x7, x14
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000c68:
cmp x14, #0x6
b.hs Lswap_0_000cc8
cmp x14, #0x4
b.ne Lswap_0_000c9c
sub x13, x7, #0x1
cmp x13, x7
b.hs Lswap_0_000e90
ldr x13, [x0, x13, lsl #3]
cmp x7, x9
b.eq Lswap_0_000e68
Lswap_0_000c90:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000c9c:
sub x13, x7, #0x1
sub x14, x7, #0x2
cmp x13, x7
b.hs Lswap_0_000ea4
cmp x14, x7
b.hs Lswap_0_000eb8
add x6, x0, x14, lsl #3
ldr q0, [x6]
ext v0.16b, v0.16b, v0.16b, #8
str q0, [x6]
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000cc8:
cmp x14, #0x6
b.ne Lswap_0_000ce0
sub x13, x7, #0x1
cmp x7, #0x0
csel x7, x13, xzr, ne
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000ce0:
cmp x14, #0x7
b.ne Lswap_0_000d20
ldr x13, [x13, #0x8]
cbnz x7, Lswap_0_000cfc
mov w7, #0x0
mov x12, x13
b Lswap_0_000d18
Lswap_0_000cfc:
sub x7, x7, #0x1
ldr x14, [x0, x7, lsl #3]
cbnz x14, Lswap_0_000d68
Lswap_0_000d08:
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_0_000b90
b Lswap_0_000d20
Lswap_0_000d18:
cmp x12, x10
b.lo Lswap_0_000b90
Lswap_0_000d20:
mov w8, #0x0
b Lswap_0_000d38
Lswap_0_000d28:
sub x7, x7, #0x1
ldr x10, [x0, x7, lsl #3]
sub x10, x10, x8
add x8, x10, x8, lsl #5
Lswap_0_000d38:
cbnz x7, Lswap_0_000d28
cbz x9, Lswap_0_000d50
bl keep_free
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lswap_0_000d50:
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lswap_0_000d5c:
mov w7, #0x1
mov w9, #0x1
b Lswap_0_000d20
Lswap_0_000d68:
mov x12, x13
b Lswap_0_000d18
Lswap_0_000d70:
lsl x14, x9, #1
cmp x9, #0x2
csel x9, x11, x14, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_0_000bb0
bl EXT(abort)
brk #0x1
Lswap_0_000d90:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_0_000bec
bl EXT(abort)
brk #0x1
Lswap_0_000db0:
nop
nop
mov w1, #0x8
mov w2, #0x25
b Lswap_0_000ecc
Lswap_0_000dc4:
nop
nop
mov w1, #0x7
mov w2, #0x25
b Lswap_0_000ecc
Lswap_0_000dd8:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_0_000c28
bl EXT(abort)
brk #0x1
Lswap_0_000df8:
nop
nop
mov w1, #0xd
mov w2, #0x25
b Lswap_0_000ecc
Lswap_0_000e0c:
nop
nop
mov w1, #0xc
mov w2, #0x25
b Lswap_0_000ecc
Lswap_0_000e20:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_0_000c5c
bl EXT(abort)
brk #0x1
Lswap_0_000e40:
nop
nop
mov w1, #0x12
mov w2, #0x25
b Lswap_0_000ecc
Lswap_0_000e54:
nop
nop
mov w1, #0x11
mov w2, #0x25
b Lswap_0_000ecc
Lswap_0_000e68:
lsl x14, x9, #1
cmp x9, #0x1
csel x9, x11, x14, eq
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_0_000c90
bl EXT(abort)
brk #0x1
Lswap_0_000e88:
bl EXT(abort)
brk #0x1
Lswap_0_000e90:
mov x4, x7
mov x0, x13
mov w1, #0x16
mov w2, #0x1e
b Lswap_0_000ed8
Lswap_0_000ea4:
mov x4, x7
mov x0, x13
mov w1, #0x1b
mov w2, #0x17
b Lswap_0_000ed8
Lswap_0_000eb8:
mov x4, x7
mov x0, x14
mov w1, #0x1b
mov w2, #0x17
b Lswap_0_000ed8
Lswap_0_000ecc:
nop
nop
bl EXT(abort)
Lswap_0_000ed8:
nop
nop
bl EXT(abort)
	.p2align 6
	.zero 32
	.globl EXT(pon_32)
EXT(pon_32):
stp x29, x30, [sp, #-0x10]!
mov x29, sp
mov x8, x1
mov x9, x0
mov w0, #0x8
bl keep_malloc
cbz x0, Lpon_32_000e88
str x8, [x0]
ldr x8, [x9]
ldr x10, [x9, #0x10]
mov w11, #0x4
mov w12, #0x0
mov w7, #0x1
mov w9, #0x1
cbz x10, Lpon_32_000d5c
Lpon_32_000b90:
add x13, x8, x12, lsl #4
ldr x14, [x13]
cmp x14, #0x4
b.hs Lpon_32_000c68
cbnz x14, Lpon_32_000bbc
ldr x13, [x13, #0x8]
cmp x7, x9
b.eq Lpon_32_000d70
Lpon_32_000bb0:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
b Lpon_32_000d08
Lpon_32_000bbc:
cmp x14, #0x1
b.ne Lpon_32_000bf8
cbz x7, Lpon_32_000dc4
sub x15, x7, #0x1
cmp x7, #0x1
b.eq Lpon_32_000db0
ldr x14, [x0, x15, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
add x14, x14, x7
cmp x9, x13
b.eq Lpon_32_000d90
Lpon_32_000bec:
str x14, [x0, x13, lsl #3]
mov x7, x15
b Lpon_32_000d08
Lpon_32_000bf8:
cmp x14, #0x2
b.ne Lpon_32_000c34
cbz x7, Lpon_32_000e0c
sub x13, x7, #0x1
cmp x7, #0x1
b.eq Lpon_32_000df8
ldr x15, [x0, x13, lsl #3]
sub x14, x7, #0x2
ldr x7, [x0, x14, lsl #3]
mul x15, x15, x7
cmp x9, x14
b.eq Lpon_32_000dd8
Lpon_32_000c28:
str x15, [x0, x14, lsl #3]
mov x7, x13
b Lpon_32_000d08
Lpon_32_000c34:
cbz x7, Lpon_32_000e54
sub x14, x7, #0x1
cmp x7, #0x1
b.eq Lpon_32_000e40
ldr x15, [x0, x14, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
sub x15, x7, x15
cmp x9, x13
b.eq Lpon_32_000e20
Lpon_32_000c5c:
str x15, [x0, x13, lsl #3]
mov x7, x14
b Lpon_32_000d08
Lpon_32_000c68:
cmp x14, #0x6
b.hs Lpon_32_000cc8
cmp x14, #0x4
b.ne Lpon_32_000c9c
sub x13, x7, #0x1
cmp x13, x7
b.hs Lpon_32_000e90
ldr x13, [x0, x13, lsl #3]
cmp x7, x9
b.eq Lpon_32_000e68
Lpon_32_000c90:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
b Lpon_32_000d08
Lpon_32_000c9c:
sub x13, x7, #0x1
sub x14, x7, #0x2
cmp x13, x7
b.hs Lpon_32_000ea4
cmp x14, x7
b.hs Lpon_32_000eb8
ldr x6, [x0, x13, lsl #3]
ldr x15, [x0, x14, lsl #3]
str x6, [x0, x14, lsl #3]
str x15, [x0, x13, lsl #3]
b Lpon_32_000d08
Lpon_32_000cc8:
cmp x14, #0x6
b.ne Lpon_32_000ce0
sub x13, x7, #0x1
cmp x7, #0x0
csel x7, x13, xzr, ne
b Lpon_32_000d08
Lpon_32_000ce0:
cmp x14, #0x7
b.ne Lpon_32_000d20
ldr x13, [x13, #0x8]
cbnz x7, Lpon_32_000cfc
mov w7, #0x0
mov x12, x13
b Lpon_32_000d18
Lpon_32_000cfc:
sub x7, x7, #0x1
ldr x14, [x0, x7, lsl #3]
cbnz x14, Lpon_32_000d68
Lpon_32_000d08:
add x12, x12, #0x1
cmp x12, x10
b.lo Lpon_32_000b90
b Lpon_32_000d20
Lpon_32_000d18:
cmp x12, x10
b.lo Lpon_32_000b90
Lpon_32_000d20:
mov w8, #0x0
b Lpon_32_000d38
Lpon_32_000d28:
sub x7, x7, #0x1
ldr x10, [x0, x7, lsl #3]
sub x10, x10, x8
add x8, x10, x8, lsl #5
Lpon_32_000d38:
cbnz x7, Lpon_32_000d28
cbz x9, Lpon_32_000d50
bl keep_free
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lpon_32_000d50:
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lpon_32_000d5c:
mov w7, #0x1
mov w9, #0x1
b Lpon_32_000d20
Lpon_32_000d68:
mov x12, x13
b Lpon_32_000d18
Lpon_32_000d70:
lsl x14, x9, #1
cmp x9, #0x2
csel x9, x11, x14, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_32_000bb0
bl EXT(abort)
brk #0x1
Lpon_32_000d90:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_32_000bec
bl EXT(abort)
brk #0x1
Lpon_32_000db0:
nop
nop
mov w1, #0x8
mov w2, #0x25
b Lpon_32_000ecc
Lpon_32_000dc4:
nop
nop
mov w1, #0x7
mov w2, #0x25
b Lpon_32_000ecc
Lpon_32_000dd8:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_32_000c28
bl EXT(abort)
brk #0x1
Lpon_32_000df8:
nop
nop
mov w1, #0xd
mov w2, #0x25
b Lpon_32_000ecc
Lpon_32_000e0c:
nop
nop
mov w1, #0xc
mov w2, #0x25
b Lpon_32_000ecc
Lpon_32_000e20:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_32_000c5c
bl EXT(abort)
brk #0x1
Lpon_32_000e40:
nop
nop
mov w1, #0x12
mov w2, #0x25
b Lpon_32_000ecc
Lpon_32_000e54:
nop
nop
mov w1, #0x11
mov w2, #0x25
b Lpon_32_000ecc
Lpon_32_000e68:
lsl x14, x9, #1
cmp x9, #0x1
csel x9, x11, x14, eq
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lpon_32_000c90
bl EXT(abort)
brk #0x1
Lpon_32_000e88:
bl EXT(abort)
brk #0x1
Lpon_32_000e90:
mov x4, x7
mov x0, x13
mov w1, #0x16
mov w2, #0x1e
b Lpon_32_000ed8
Lpon_32_000ea4:
mov x4, x7
mov x0, x13
mov w1, #0x1b
mov w2, #0x17
b Lpon_32_000ed8
Lpon_32_000eb8:
mov x4, x7
mov x0, x14
mov w1, #0x1b
mov w2, #0x17
b Lpon_32_000ed8
Lpon_32_000ecc:
nop
nop
bl EXT(abort)
Lpon_32_000ed8:
nop
nop
bl EXT(abort)
	.p2align 6
	.zero 32
	.globl EXT(copied_32)
EXT(copied_32):
stp x29, x30, [sp, #-0x10]!
mov x29, sp
mov x8, x1
mov x9, x0
mov w0, #0x8
bl keep_malloc
cbz x0, Lcopied_32_000e88
str x8, [x0]
ldr x8, [x9]
ldr x10, [x9, #0x10]
mov w11, #0x4
mov w12, #0x0
mov w7, #0x1
mov w9, #0x1
cbz x10, Lcopied_32_000d5c
Lcopied_32_000b90:
add x13, x8, x12, lsl #4
ldr x14, [x13]
cmp x14, #0x4
b.hs Lcopied_32_000c68
cbnz x14, Lcopied_32_000bbc
ldr x13, [x13, #0x8]
cmp x7, x9
b.eq Lcopied_32_000d70
Lcopied_32_000bb0:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000bbc:
cmp x14, #0x1
b.ne Lcopied_32_000bf8
cbz x7, Lcopied_32_000dc4
sub x15, x7, #0x1
cmp x7, #0x1
b.eq Lcopied_32_000db0
ldr x14, [x0, x15, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
add x14, x14, x7
cmp x9, x13
b.eq Lcopied_32_000d90
Lcopied_32_000bec:
str x14, [x0, x13, lsl #3]
mov x7, x15
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000bf8:
cmp x14, #0x2
b.ne Lcopied_32_000c34
cbz x7, Lcopied_32_000e0c
sub x13, x7, #0x1
cmp x7, #0x1
b.eq Lcopied_32_000df8
ldr x15, [x0, x13, lsl #3]
sub x14, x7, #0x2
ldr x7, [x0, x14, lsl #3]
mul x15, x15, x7
cmp x9, x14
b.eq Lcopied_32_000dd8
Lcopied_32_000c28:
str x15, [x0, x14, lsl #3]
mov x7, x13
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000c34:
cbz x7, Lcopied_32_000e54
sub x14, x7, #0x1
cmp x7, #0x1
b.eq Lcopied_32_000e40
ldr x15, [x0, x14, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
sub x15, x7, x15
cmp x9, x13
b.eq Lcopied_32_000e20
Lcopied_32_000c5c:
str x15, [x0, x13, lsl #3]
mov x7, x14
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000c68:
cmp x14, #0x6
b.hs Lcopied_32_000cc8
cmp x14, #0x4
b.ne Lcopied_32_000c9c
sub x13, x7, #0x1
cmp x13, x7
b.hs Lcopied_32_000e90
ldr x13, [x0, x13, lsl #3]
cmp x7, x9
b.eq Lcopied_32_000e68
Lcopied_32_000c90:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000c9c:
sub x13, x7, #0x1
sub x14, x7, #0x2
cmp x13, x7
b.hs Lcopied_32_000ea4
cmp x14, x7
b.hs Lcopied_32_000eb8
ldr x6, [x0, x13, lsl #3]
ldr x15, [x0, x14, lsl #3]
str x6, [x0, x14, lsl #3]
str x15, [x0, x13, lsl #3]
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000cc8:
cmp x14, #0x6
b.ne Lcopied_32_000ce0
sub x13, x7, #0x1
cmp x7, #0x0
csel x7, x13, xzr, ne
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000ce0:
cmp x14, #0x7
b.ne Lcopied_32_000d20
ldr x13, [x13, #0x8]
cbnz x7, Lcopied_32_000cfc
mov w7, #0x0
mov x12, x13
b Lcopied_32_000d18
Lcopied_32_000cfc:
sub x7, x7, #0x1
ldr x14, [x0, x7, lsl #3]
cbnz x14, Lcopied_32_000d68
Lcopied_32_000d08:
add x12, x12, #0x1
cmp x12, x10
b.lo Lcopied_32_000b90
b Lcopied_32_000d20
Lcopied_32_000d18:
cmp x12, x10
b.lo Lcopied_32_000b90
Lcopied_32_000d20:
mov w8, #0x0
b Lcopied_32_000d38
Lcopied_32_000d28:
sub x7, x7, #0x1
ldr x10, [x0, x7, lsl #3]
sub x10, x10, x8
add x8, x10, x8, lsl #5
Lcopied_32_000d38:
cbnz x7, Lcopied_32_000d28
cbz x9, Lcopied_32_000d50
bl keep_free
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lcopied_32_000d50:
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lcopied_32_000d5c:
mov w7, #0x1
mov w9, #0x1
b Lcopied_32_000d20
Lcopied_32_000d68:
mov x12, x13
b Lcopied_32_000d18
Lcopied_32_000d70:
lsl x14, x9, #1
cmp x9, #0x2
csel x9, x11, x14, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_32_000bb0
bl EXT(abort)
brk #0x1
Lcopied_32_000d90:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_32_000bec
bl EXT(abort)
brk #0x1
Lcopied_32_000db0:
nop
nop
mov w1, #0x8
mov w2, #0x25
b Lcopied_32_000ecc
Lcopied_32_000dc4:
nop
nop
mov w1, #0x7
mov w2, #0x25
b Lcopied_32_000ecc
Lcopied_32_000dd8:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_32_000c28
bl EXT(abort)
brk #0x1
Lcopied_32_000df8:
nop
nop
mov w1, #0xd
mov w2, #0x25
b Lcopied_32_000ecc
Lcopied_32_000e0c:
nop
nop
mov w1, #0xc
mov w2, #0x25
b Lcopied_32_000ecc
Lcopied_32_000e20:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_32_000c5c
bl EXT(abort)
brk #0x1
Lcopied_32_000e40:
nop
nop
mov w1, #0x12
mov w2, #0x25
b Lcopied_32_000ecc
Lcopied_32_000e54:
nop
nop
mov w1, #0x11
mov w2, #0x25
b Lcopied_32_000ecc
Lcopied_32_000e68:
lsl x14, x9, #1
cmp x9, #0x1
csel x9, x11, x14, eq
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lcopied_32_000c90
bl EXT(abort)
brk #0x1
Lcopied_32_000e88:
bl EXT(abort)
brk #0x1
Lcopied_32_000e90:
mov x4, x7
mov x0, x13
mov w1, #0x16
mov w2, #0x1e
b Lcopied_32_000ed8
Lcopied_32_000ea4:
mov x4, x7
mov x0, x13
mov w1, #0x1b
mov w2, #0x17
b Lcopied_32_000ed8
Lcopied_32_000eb8:
mov x4, x7
mov x0, x14
mov w1, #0x1b
mov w2, #0x17
b Lcopied_32_000ed8
Lcopied_32_000ecc:
nop
nop
bl EXT(abort)
Lcopied_32_000ed8:
nop
nop
bl EXT(abort)
	.p2align 6
	.zero 32
	.globl EXT(swap_32)
EXT(swap_32):
stp x29, x30, [sp, #-0x10]!
mov x29, sp
mov x8, x1
mov x9, x0
mov w0, #0x8
bl keep_malloc
cbz x0, Lswap_32_000e88
str x8, [x0]
ldr x8, [x9]
ldr x10, [x9, #0x10]
mov w11, #0x4
mov w12, #0x0
mov w7, #0x1
mov w9, #0x1
cbz x10, Lswap_32_000d5c
Lswap_32_000b90:
add x13, x8, x12, lsl #4
ldr x14, [x13]
cmp x14, #0x4
b.hs Lswap_32_000c68
cbnz x14, Lswap_32_000bbc
ldr x13, [x13, #0x8]
cmp x7, x9
b.eq Lswap_32_000d70
Lswap_32_000bb0:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000bbc:
cmp x14, #0x1
b.ne Lswap_32_000bf8
cbz x7, Lswap_32_000dc4
sub x15, x7, #0x1
cmp x7, #0x1
b.eq Lswap_32_000db0
ldr x14, [x0, x15, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
add x14, x14, x7
cmp x9, x13
b.eq Lswap_32_000d90
Lswap_32_000bec:
str x14, [x0, x13, lsl #3]
mov x7, x15
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000bf8:
cmp x14, #0x2
b.ne Lswap_32_000c34
cbz x7, Lswap_32_000e0c
sub x13, x7, #0x1
cmp x7, #0x1
b.eq Lswap_32_000df8
ldr x15, [x0, x13, lsl #3]
sub x14, x7, #0x2
ldr x7, [x0, x14, lsl #3]
mul x15, x15, x7
cmp x9, x14
b.eq Lswap_32_000dd8
Lswap_32_000c28:
str x15, [x0, x14, lsl #3]
mov x7, x13
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000c34:
cbz x7, Lswap_32_000e54
sub x14, x7, #0x1
cmp x7, #0x1
b.eq Lswap_32_000e40
ldr x15, [x0, x14, lsl #3]
sub x13, x7, #0x2
ldr x7, [x0, x13, lsl #3]
sub x15, x7, x15
cmp x9, x13
b.eq Lswap_32_000e20
Lswap_32_000c5c:
str x15, [x0, x13, lsl #3]
mov x7, x14
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000c68:
cmp x14, #0x6
b.hs Lswap_32_000cc8
cmp x14, #0x4
b.ne Lswap_32_000c9c
sub x13, x7, #0x1
cmp x13, x7
b.hs Lswap_32_000e90
ldr x13, [x0, x13, lsl #3]
cmp x7, x9
b.eq Lswap_32_000e68
Lswap_32_000c90:
str x13, [x0, x7, lsl #3]
add x7, x7, #0x1
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000c9c:
sub x13, x7, #0x1
sub x14, x7, #0x2
cmp x13, x7
b.hs Lswap_32_000ea4
cmp x14, x7
b.hs Lswap_32_000eb8
add x6, x0, x14, lsl #3
ldr q0, [x6]
ext v0.16b, v0.16b, v0.16b, #8
str q0, [x6]
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000cc8:
cmp x14, #0x6
b.ne Lswap_32_000ce0
sub x13, x7, #0x1
cmp x7, #0x0
csel x7, x13, xzr, ne
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000ce0:
cmp x14, #0x7
b.ne Lswap_32_000d20
ldr x13, [x13, #0x8]
cbnz x7, Lswap_32_000cfc
mov w7, #0x0
mov x12, x13
b Lswap_32_000d18
Lswap_32_000cfc:
sub x7, x7, #0x1
ldr x14, [x0, x7, lsl #3]
cbnz x14, Lswap_32_000d68
Lswap_32_000d08:
add x12, x12, #0x1
cmp x12, x10
b.lo Lswap_32_000b90
b Lswap_32_000d20
Lswap_32_000d18:
cmp x12, x10
b.lo Lswap_32_000b90
Lswap_32_000d20:
mov w8, #0x0
b Lswap_32_000d38
Lswap_32_000d28:
sub x7, x7, #0x1
ldr x10, [x0, x7, lsl #3]
sub x10, x10, x8
add x8, x10, x8, lsl #5
Lswap_32_000d38:
cbnz x7, Lswap_32_000d28
cbz x9, Lswap_32_000d50
bl keep_free
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lswap_32_000d50:
mov x0, x8
ldp x29, x30, [sp], #0x10
ret 
Lswap_32_000d5c:
mov w7, #0x1
mov w9, #0x1
b Lswap_32_000d20
Lswap_32_000d68:
mov x12, x13
b Lswap_32_000d18
Lswap_32_000d70:
lsl x14, x9, #1
cmp x9, #0x2
csel x9, x11, x14, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_32_000bb0
bl EXT(abort)
brk #0x1
Lswap_32_000d90:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_32_000bec
bl EXT(abort)
brk #0x1
Lswap_32_000db0:
nop
nop
mov w1, #0x8
mov w2, #0x25
b Lswap_32_000ecc
Lswap_32_000dc4:
nop
nop
mov w1, #0x7
mov w2, #0x25
b Lswap_32_000ecc
Lswap_32_000dd8:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_32_000c28
bl EXT(abort)
brk #0x1
Lswap_32_000df8:
nop
nop
mov w1, #0xd
mov w2, #0x25
b Lswap_32_000ecc
Lswap_32_000e0c:
nop
nop
mov w1, #0xc
mov w2, #0x25
b Lswap_32_000ecc
Lswap_32_000e20:
lsl x7, x9, #1
cmp x9, #0x2
csel x9, x11, x7, lo
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_32_000c5c
bl EXT(abort)
brk #0x1
Lswap_32_000e40:
nop
nop
mov w1, #0x12
mov w2, #0x25
b Lswap_32_000ecc
Lswap_32_000e54:
nop
nop
mov w1, #0x11
mov w2, #0x25
b Lswap_32_000ecc
Lswap_32_000e68:
lsl x14, x9, #1
cmp x9, #0x1
csel x9, x11, x14, eq
lsl x1, x9, #3
bl keep_realloc
cbnz x0, Lswap_32_000c90
bl EXT(abort)
brk #0x1
Lswap_32_000e88:
bl EXT(abort)
brk #0x1
Lswap_32_000e90:
mov x4, x7
mov x0, x13
mov w1, #0x16
mov w2, #0x1e
b Lswap_32_000ed8
Lswap_32_000ea4:
mov x4, x7
mov x0, x13
mov w1, #0x1b
mov w2, #0x17
b Lswap_32_000ed8
Lswap_32_000eb8:
mov x4, x7
mov x0, x14
mov w1, #0x1b
mov w2, #0x17
b Lswap_32_000ed8
Lswap_32_000ecc:
nop
nop
bl EXT(abort)
Lswap_32_000ed8:
nop
nop
bl EXT(abort)
keep_malloc:
 stp x29,x30,[sp,#-144]!
 stp x1,x2,[sp,#16]
 stp x3,x4,[sp,#32]
 stp x5,x6,[sp,#48]
 stp x7,x8,[sp,#64]
 stp x9,x10,[sp,#80]
 stp x11,x12,[sp,#96]
 stp x13,x14,[sp,#112]
 stp x15,x16,[sp,#128]
 bl EXT(malloc)
 ldp x1,x2,[sp,#16]
 ldp x3,x4,[sp,#32]
 ldp x5,x6,[sp,#48]
 ldp x7,x8,[sp,#64]
 ldp x9,x10,[sp,#80]
 ldp x11,x12,[sp,#96]
 ldp x13,x14,[sp,#112]
 ldp x15,x16,[sp,#128]
 ldp x29,x30,[sp],#144
 ret
keep_realloc:
 stp x29,x30,[sp,#-144]!
 stp x1,x2,[sp,#16]
 stp x3,x4,[sp,#32]
 stp x5,x6,[sp,#48]
 stp x7,x8,[sp,#64]
 stp x9,x10,[sp,#80]
 stp x11,x12,[sp,#96]
 stp x13,x14,[sp,#112]
 stp x15,x16,[sp,#128]
 bl EXT(realloc)
 ldp x1,x2,[sp,#16]
 ldp x3,x4,[sp,#32]
 ldp x5,x6,[sp,#48]
 ldp x7,x8,[sp,#64]
 ldp x9,x10,[sp,#80]
 ldp x11,x12,[sp,#96]
 ldp x13,x14,[sp,#112]
 ldp x15,x16,[sp,#128]
 ldp x29,x30,[sp],#144
 ret
keep_free:
 stp x29,x30,[sp,#-144]!
 stp x1,x2,[sp,#16]
 stp x3,x4,[sp,#32]
 stp x5,x6,[sp,#48]
 stp x7,x8,[sp,#64]
 stp x9,x10,[sp,#80]
 stp x11,x12,[sp,#96]
 stp x13,x14,[sp,#112]
 stp x15,x16,[sp,#128]
 bl EXT(free)
 ldp x1,x2,[sp,#16]
 ldp x3,x4,[sp,#32]
 ldp x5,x6,[sp,#48]
 ldp x7,x8,[sp,#64]
 ldp x9,x10,[sp,#80]
 ldp x11,x12,[sp,#96]
 ldp x13,x14,[sp,#112]
 ldp x15,x16,[sp,#128]
 ldp x29,x30,[sp],#144
 ret
