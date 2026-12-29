// A malloc that watches, put into a finished program with DYLD_INSERT_LIBRARIES. Only calls
// from the program itself count; the libraries keep their own memory to themselves.
// Memory is never used twice: a freed block is overwritten, so reading it gives nonsense every
// time, and it is looked at again at the end, so writing to it is found too. A mistake
// ends the program with abort(). The number of blocks still in use at exit goes to the file PON_GUARD.
#include <crt_externs.h>
#include <fcntl.h>
#include <mach-o/loader.h>
#include <malloc/malloc.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

enum { FRESH = 0xA5, FREED = 0xDD, EDGE = 0xC3, EDGE_LEN = 16, SLOTS = 1 << 22 };
typedef struct { uint8_t *at; size_t size; int freed; } Block;
// Open addressing; the pages are only used as far as they are touched.
static Block *blocks;
static size_t used, live, live_bytes;
static uintptr_t from, to;

static void say(const char *what, void *p, size_t size) {
    char s[200];
    int n = snprintf(s, sizeof s, "guard: %s (block %p of %zu bytes)\n", what, p, size);
    write(2, s, n);
}
static void bad(const char *what, void *p, size_t size) {
    say(what, p, size);
    abort();
}

static int ours(void *caller) {
    if (!from) {
        const struct mach_header_64 *h = _NSGetMachExecuteHeader();
        const struct load_command *c = (const void *)(h + 1);
        for (uint32_t i = 0; i < h->ncmds; i++, c = (const void *)((const char *)c + c->cmdsize)) {
            const struct segment_command_64 *s = (const void *)c;
            if (c->cmd == LC_SEGMENT_64 && !strcmp(s->segname, "__TEXT")) to = (uintptr_t)h + s->vmsize;
        }
        from = (uintptr_t)h;
        blocks = mmap(0, SLOTS * sizeof(Block), PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
        if (blocks == MAP_FAILED) bad("no room for the table", 0, 0);
    }
    return (uintptr_t)caller >= from && (uintptr_t)caller < to;
}

static Block *find(void *p) {
    size_t i = ((uintptr_t)p >> 4) * 0x9E3779B97F4A7C15u >> 42;
    while (blocks[i].at && blocks[i].at != p) i = (i + 1) % SLOTS;
    return &blocks[i];
}
static void check_edge(Block *b) {
    for (int i = 0; i < EDGE_LEN; i++)
        if (b->at[b->size + i] != EDGE) bad("written past the end", b->at, b->size);
}
static void *take(size_t size, int fill) {
    if (size > (1ull << 40)) return 0;
    uint8_t *p = malloc(size + EDGE_LEN);
    if (!p) return 0;
    memset(p, fill, size);
    memset(p + size, EDGE, EDGE_LEN);
    if (++used > SLOTS / 2) bad("too many blocks to watch", p, size);
    *find(p) = (Block){p, size, 0};
    live++;
    live_bytes += size;
    return p;
}
static void drop(void *p) {
    Block *b = find(p);
    if (!b->at) {
        // Something a library made for the program, such as the result of realpath().
        if (!malloc_size(p)) bad("freed, but never allocated", p, 0);
        free(p);
        return;
    }
    if (b->freed) bad("freed twice", p, b->size);
    check_edge(b);
    memset(p, FREED, b->size);
    b->freed = 1;
    live--;
    live_bytes -= b->size;
}

static void *my_malloc(size_t n) { return ours(__builtin_return_address(0)) ? take(n, FRESH) : malloc(n); }
static void *my_calloc(size_t n, size_t m) {
    if (!ours(__builtin_return_address(0))) return calloc(n, m);
    size_t all;
    return __builtin_mul_overflow(n, m, &all) ? 0 : take(all, 0);
}
static void my_free(void *p) {
    if (!p) return;
    if (ours(__builtin_return_address(0))) drop(p); else free(p);
}
static void *my_realloc(void *p, size_t n) {
    if (!ours(__builtin_return_address(0))) return realloc(p, n);
    if (!p) return take(n, FRESH);
    Block *b = find(p);
    if (!b->at) {
        if (!malloc_size(p)) bad("realloc of what was never allocated", p, 0);
        return realloc(p, n);
    }
    if (b->freed) bad("realloc of a freed block", p, b->size);
    size_t old = b->size;
    void *q = take(n, FRESH);
    if (!q) return 0;
    memcpy(q, p, old < n ? old : n);
    drop(p);
    return q;
}

__attribute__((destructor)) static void report(void) {
    ours(0);
    for (size_t i = 0; i < SLOTS && used; i++) {
        Block *b = &blocks[i];
        if (!b->at) continue;
        check_edge(b);
        for (size_t k = 0; b->freed && k < b->size; k++)
            if (b->at[k] != FREED) bad("written after it was freed", b->at, b->size);
    }
    const char *name = getenv("PON_GUARD");
    int f = name ? open(name, O_CREAT | O_TRUNC | O_WRONLY, 0644) : -1;
    if (f >= 0) dprintf(f, "%zu %zu %zu\n", live, live_bytes, used);
}

#define SWAP(new, old) __attribute__((used, section("__DATA,__interpose"))) static const struct { const void *a, *b; } swap_##old = {(const void *)new, (const void *)old};
SWAP(my_malloc, malloc)
SWAP(my_calloc, calloc)
SWAP(my_free, free)
SWAP(my_realloc, realloc)
