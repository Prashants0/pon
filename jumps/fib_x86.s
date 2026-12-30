	.text
	.p2align 6
	.globl pon_0
pon_0:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	jb .Lpon_0_3
	movl $0,%r12d
.Lpon_0_1:	leal -1(%rbx),%edi
	callq pon_0
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Lpon_0_1
.Lpon_0_2:	movl %ebx,%r8d
	addq %r12,%r8
	movq %r8,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
.Lpon_0_3:	movl $0,%r12d
	jmp .Lpon_0_2
	.p2align 6
	.globl early_0
early_0:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	movl $0,%r12d
	jb .Learly_0_2
.Learly_0_1:	leal -1(%rbx),%edi
	callq early_0
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Learly_0_1
.Learly_0_2:	movl %ebx,%r8d
	addq %r12,%r8
	movq %r8,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
	.p2align 6
	.globl direct_0
direct_0:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	jb .Ldirect_0_3
	movl $0,%r12d
.Ldirect_0_1:	leal -1(%rbx),%edi
	callq direct_0
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Ldirect_0_1
.Ldirect_0_2:	movl %ebx,%eax
	addq %r12,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
.Ldirect_0_3:	movl $0,%r12d
	jmp .Ldirect_0_2
	.p2align 6
	.globl both_0
both_0:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	movl $0,%r12d
	jb .Lboth_0_2
.Lboth_0_1:	leal -1(%rbx),%edi
	callq both_0
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Lboth_0_1
.Lboth_0_2:	movl %ebx,%eax
	addq %r12,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
	.p2align 6
	.globl rustc_0
rustc_0:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	xorl %r12d,%r12d
	cmpl $2,%ebx
	jb .Lrustc_0_2
.Lrustc_0_1:	leal -1(%rbx),%edi
	callq rustc_0
	addl $-2,%ebx
	addq %rax,%r12
	cmpl $1,%ebx
	ja .Lrustc_0_1
.Lrustc_0_2:	movl %ebx,%eax
	addq %r12,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
	.p2align 6
	.fill 32,1,0xcc
	.globl pon_32
pon_32:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	jb .Lpon_32_3
	movl $0,%r12d
.Lpon_32_1:	leal -1(%rbx),%edi
	callq pon_32
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Lpon_32_1
.Lpon_32_2:	movl %ebx,%r8d
	addq %r12,%r8
	movq %r8,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
.Lpon_32_3:	movl $0,%r12d
	jmp .Lpon_32_2
	.p2align 6
	.fill 32,1,0xcc
	.globl early_32
early_32:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	movl $0,%r12d
	jb .Learly_32_2
.Learly_32_1:	leal -1(%rbx),%edi
	callq early_32
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Learly_32_1
.Learly_32_2:	movl %ebx,%r8d
	addq %r12,%r8
	movq %r8,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
	.p2align 6
	.fill 32,1,0xcc
	.globl direct_32
direct_32:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	jb .Ldirect_32_3
	movl $0,%r12d
.Ldirect_32_1:	leal -1(%rbx),%edi
	callq direct_32
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Ldirect_32_1
.Ldirect_32_2:	movl %ebx,%eax
	addq %r12,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
.Ldirect_32_3:	movl $0,%r12d
	jmp .Ldirect_32_2
	.p2align 6
	.fill 32,1,0xcc
	.globl both_32
both_32:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	cmpl $2,%ebx
	movl $0,%r12d
	jb .Lboth_32_2
.Lboth_32_1:	leal -1(%rbx),%edi
	callq both_32
	subl $2,%ebx
	addq %rax,%r12
	cmpl $2,%ebx
	jae .Lboth_32_1
.Lboth_32_2:	movl %ebx,%eax
	addq %r12,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
	.p2align 6
	.fill 32,1,0xcc
	.globl rustc_32
rustc_32:
	pushq %rbp
	movq %rsp,%rbp
	pushq %rbx
	pushq %r12
	movq %rdi,%rbx
	xorl %r12d,%r12d
	cmpl $2,%ebx
	jb .Lrustc_32_2
.Lrustc_32_1:	leal -1(%rbx),%edi
	callq rustc_32
	addl $-2,%ebx
	addq %rax,%r12
	cmpl $1,%ebx
	ja .Lrustc_32_1
.Lrustc_32_2:	movl %ebx,%eax
	addq %r12,%rax
	popq %r12
	popq %rbx
	popq %rbp
	retq
