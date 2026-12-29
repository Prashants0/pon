#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef enum { PUSH, LOAD, STORE, ADD, SUB, MUL, REM, LESS, JUMP, UNLESS, PRINT, HALT } Kind;
typedef struct {
    Kind kind;
    union { int64_t value; size_t to; };
} Op;
typedef enum { FINE, NOTHING, EMPTY, ZERO, SLOT } End;
typedef struct { End end; int64_t value; size_t at; } Result;
typedef struct {
    int64_t *stack;
    size_t cap, len;
    int64_t *slots;
    size_t slot_count, at;
    uint64_t steps;
} Machine;

static void push(Machine *m, int64_t v) {
    if (m->len == m->cap) {
        m->cap = m->cap ? m->cap * 2 : 4;
        m->stack = realloc(m->stack, m->cap * sizeof(int64_t));
        if (!m->stack) abort();
    }
    m->stack[m->len++] = v;
}
static bool pop(Machine *m, int64_t *v) {
    if (m->len == 0) return false;
    *v = m->stack[--m->len];
    return true;
}
#define POP(v) if (!pop(m, &v)) return (Result){EMPTY, 0, m->at}
static Result run(Machine *m, const Op *code, size_t n) {
    while (m->at < n) {
        const Op *op = &code[m->at];
        int64_t a, b;
        m->steps++;
        m->at++;
        switch (op->kind) {
        case PUSH: push(m, op->value); break;
        case LOAD:
            if (op->to >= m->slot_count) return (Result){SLOT, 0, op->to};
            push(m, m->slots[op->to]);
            break;
        case STORE:
            POP(a);
            if (op->to >= m->slot_count) return (Result){SLOT, 0, op->to};
            m->slots[op->to] = a;
            break;
        case ADD: POP(b); POP(a); push(m, (int64_t)((uint64_t)a + (uint64_t)b)); break;
        case SUB: POP(b); POP(a); push(m, (int64_t)((uint64_t)a - (uint64_t)b)); break;
        case MUL: POP(b); POP(a); push(m, (int64_t)((uint64_t)a * (uint64_t)b)); break;
        case LESS: POP(b); POP(a); push(m, a < b); break;
        case REM:
            POP(b);
            POP(a);
            if (b == 0) return (Result){ZERO, 0, m->at};
            if (a == INT64_MIN && b == -1) abort();
            push(m, a % b);
            break;
        case JUMP: m->at = op->to; break;
        case UNLESS:
            POP(a);
            if (a == 0) m->at = op->to;
            break;
        case PRINT: POP(a); printf("%" PRId64 "\n", a); break;
        case HALT:
            if (pop(m, &a)) return (Result){FINE, a, 0};
            return (Result){NOTHING, 0, 0};
        }
    }
    return (Result){NOTHING, 0, 0};
}
static Machine machine(size_t slots) {
    Machine m = {0};
    m.slots = calloc(slots, sizeof(int64_t));
    if (!m.slots) abort();
    m.slot_count = slots;
    return m;
}
static void done(Machine *m) {
    free(m->stack);
    free(m->slots);
}
int main(void) {
    const Op code[] = {
        {LOAD, .to = 0}, {PUSH, .value = 6000000}, {LESS}, {UNLESS, .to = 25},
        {LOAD, .to = 1}, {PUSH, .value = 31}, {MUL}, {LOAD, .to = 0}, {ADD}, {PUSH, .value = 1000003}, {REM}, {STORE, .to = 1},
        {LOAD, .to = 1}, {PUSH, .value = 500000}, {LESS}, {UNLESS, .to = 20},
        {LOAD, .to = 2}, {LOAD, .to = 1}, {ADD}, {STORE, .to = 2},
        {LOAD, .to = 0}, {PUSH, .value = 1}, {ADD}, {STORE, .to = 0}, {JUMP, .to = 0},
        {LOAD, .to = 1}, {PRINT}, {LOAD, .to = 2}, {HALT},
    };
    Machine m = machine(3);
    Result r = run(&m, code, sizeof code / sizeof *code);
    if (r.end == FINE) printf("result %" PRId64 " after %" PRIu64 " steps\n", r.value, m.steps);
    else if (r.end == NOTHING) printf("no result\n");
    else printf("fault\n");
    done(&m);
    const Op one[] = {{PUSH, .value = 1}, {ADD}}, two[] = {{PUSH, .value = 1}, {PUSH, .value = 0}, {REM}}, three[] = {{LOAD, .to = 7}};
    const Op four[] = {{PUSH, .value = 2}, {PUSH, .value = 3}, {SUB}, {HALT}};
    const struct { const Op *code; size_t n; } bad[] = {{one, 2}, {two, 3}, {three, 1}, {four, 4}, {one, 0}};
    for (int i = 0; i < 5; i++) {
        Machine m = machine(1);
        Result r = run(&m, bad[i].code, bad[i].n);
        if (r.end == FINE) printf("Some(%" PRId64 ")\n", r.value);
        else if (r.end == NOTHING) printf("None\n");
        else if (r.end == EMPTY) printf("empty at %zu\n", r.at);
        else if (r.end == ZERO) printf("zero at %zu\n", r.at);
        else printf("no slot %zu\n", r.at);
        done(&m);
    }
}
