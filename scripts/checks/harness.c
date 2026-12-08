/* The reference harness: cJSON 1.7.18 itself, answering the same questions as rust/src/bin/harness.rs.
 * PROTECTED. Usage: harness <op> < cases, one case per line, fields separated by tabs, every field hex-encoded.
 * One output line per case. Values cross the boundary in the dump format (see DUMP.md).
 * It includes cJSON.c so it can call cJSON's internal parse_number, parse_string, print_number and print_string_ptr. */
#define _GNU_SOURCE
#include "../../reference/cJSON.c"
#include "../../reference/cJSON_Utils.h"
#include <stdio.h>
#include <stdint.h>

typedef struct { char *p; size_t n, cap; } sb;
static void sb_put(sb *s, const char *x, size_t n) {
    if (s->n + n + 1 > s->cap) { s->cap = (s->n + n + 1) * 2; s->p = realloc(s->p, s->cap); }
    memcpy(s->p + s->n, x, n); s->n += n; s->p[s->n] = 0;
}
static void sb_str(sb *s, const char *x) { sb_put(s, x, strlen(x)); }
static void sb_hex(sb *s, const unsigned char *x, size_t n) {
    static const char *h = "0123456789abcdef";
    for (size_t i = 0; i < n; i++) { char c[2] = { h[x[i] >> 4], h[x[i] & 15] }; sb_put(s, c, 2); }
}

/* ---------------------------------------------------------------- dump format */
static void dump(sb *s, const cJSON *it) {
    char tmp[64];
    if (it == NULL) { sb_str(s, "x"); return; }
    switch (it->type & 0xFF) {
        case cJSON_False: sb_str(s, "f"); break;
        case cJSON_True: sb_str(s, "t"); break;
        case cJSON_NULL: sb_str(s, "n"); break;
        case cJSON_Number: { uint64_t b; memcpy(&b, &it->valuedouble, 8); snprintf(tmp, sizeof tmp, "d%016llx", (unsigned long long)b); sb_str(s, tmp); break; }
        case cJSON_String: sb_str(s, "s"); sb_hex(s, (const unsigned char *)it->valuestring, strlen(it->valuestring)); sb_str(s, "."); break;
        case cJSON_Array: case cJSON_Object: {
            int n = 0; const cJSON *c;
            for (c = it->child; c; c = c->next) n++;
            snprintf(tmp, sizeof tmp, "%c%d.", (it->type & 0xFF) == cJSON_Array ? 'a' : 'o', n); sb_str(s, tmp);
            for (c = it->child; c; c = c->next) {
                if ((it->type & 0xFF) == cJSON_Object) {
                    sb_str(s, "k"); sb_hex(s, (const unsigned char *)c->string, strlen(c->string)); sb_str(s, ".");
                }
                dump(s, c);
            }
            break;
        }
        default: sb_str(s, "x"); break;
    }
}

static int hexv(int c) { return c <= '9' ? c - '0' : (c | 32) - 'a' + 10; }
static unsigned char *unhex(const char *h, size_t n, size_t *out_n) {
    unsigned char *o = malloc(n / 2 + 1);
    for (size_t i = 0; i + 1 < n; i += 2) o[i / 2] = (unsigned char)(hexv(h[i]) * 16 + hexv(h[i + 1]));
    o[n / 2] = 0; *out_n = n / 2; return o;
}
static char *read_hex_to_dot(const char **p) {
    const char *e = strchr(*p, '.'); size_t n; char *r = (char *)unhex(*p, (size_t)(e - *p), &n); *p = e + 1; return r;
}
static cJSON *undump(const char **p) {
    char c = *(*p)++;
    switch (c) {
        case 'n': return cJSON_CreateNull();
        case 't': return cJSON_CreateTrue();
        case 'f': return cJSON_CreateFalse();
        case 'd': { uint64_t b = 0; double d; for (int i = 0; i < 16; i++) b = b * 16 + (uint64_t)hexv(*(*p)++); memcpy(&d, &b, 8); return cJSON_CreateNumber(d); }
        case 's': { char *v = read_hex_to_dot(p); cJSON *r = cJSON_CreateString(v); free(v); return r; }
        case 'a': case 'o': {
            long n = strtol(*p, (char **)p, 10); (*p)++;
            cJSON *r = c == 'a' ? cJSON_CreateArray() : cJSON_CreateObject();
            for (long i = 0; i < n; i++) {
                if (c == 'a') cJSON_AddItemToArray(r, undump(p));
                else { (*p)++; char *k = read_hex_to_dot(p); cJSON_AddItemToObject(r, k, undump(p)); free(k); }
            }
            return r;
        }
    }
    return NULL;
}

/* ---------------------------------------------------------------- ops */
static printbuffer new_pbuf(void) {
    printbuffer p; memset(&p, 0, sizeof p);
    p.buffer = global_hooks.allocate(256); p.length = 256; p.hooks = global_hooks; p.buffer[0] = 0; return p;
}

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: harness <op>\n"); return 2; }
    const char *op = argv[1];
    char *line = NULL; size_t cap = 0; ssize_t got;
    while ((got = getline(&line, &cap, stdin)) > 0) {
        if (line[got - 1] == '\n') line[--got] = 0;
        size_t nf = 0; unsigned char *f[4]; size_t fl[4]; const char *raw[4];
        char *tok = line;               /* split on tabs, keeping empty fields */
        while (nf < 4) {
            char *tab = strchr(tok, '\t'); if (tab) *tab = 0;
            raw[nf] = tok; f[nf] = unhex(tok, strlen(tok), &fl[nf]); nf++;
            if (!tab) break; tok = tab + 1;
        }
        sb out = {0}; sb_str(&out, "");
        int cs = nf > 1 && fl[nf - 1] == 1 && f[nf - 1][0] == '1';   /* trailing case-sensitivity flag, where an op takes one */

        if (!strcmp(op, "parse_number") || !strcmp(op, "parse_string")) {
            unsigned char *buf = malloc(fl[0] + 1); memcpy(buf, f[0], fl[0]); buf[fl[0]] = 0;
            parse_buffer pb = { buf, fl[0] + 1, 0, 0, { 0, 0, 0 } }; pb.hooks = global_hooks;
            cJSON *item = cJSON_New_Item(&global_hooks); char tmp[64];
            int ok = op[6] == 'n' ? parse_number(item, &pb) : parse_string(item, &pb);
            if (ok && op[6] == 'n') { uint64_t b; memcpy(&b, &item->valuedouble, 8); snprintf(tmp, sizeof tmp, "OK %016llx %zu", (unsigned long long)b, pb.offset); sb_str(&out, tmp); }
            else if (ok) { sb_str(&out, "OK "); sb_hex(&out, (unsigned char *)item->valuestring, strlen(item->valuestring)); snprintf(tmp, sizeof tmp, " %zu", pb.offset); sb_str(&out, tmp); }
            else { snprintf(tmp, sizeof tmp, "ERR %zu", pb.offset); sb_str(&out, tmp); }
            cJSON_Delete(item); free(buf);
        } else if (!strcmp(op, "parse")) {
            unsigned char *buf = malloc(fl[0] + 1); memcpy(buf, f[0], fl[0]); buf[fl[0]] = 0;
            const char *end = NULL; char tmp[64];
            cJSON *r = cJSON_ParseWithLengthOpts((const char *)buf, fl[0] + 1, &end, 1);
            if (r) { sb_str(&out, "OK "); dump(&out, r); cJSON_Delete(r); }
            else { snprintf(tmp, sizeof tmp, "ERR %zu", end ? (size_t)(end - (const char *)buf) : (size_t)0); sb_str(&out, tmp); }
            free(buf);
        } else if (!strcmp(op, "print_number")) {
            const char *p = (const char *)f[0]; cJSON *it = undump(&p); printbuffer pb = new_pbuf();
            if (print_number(it, &pb)) sb_hex(&out, pb.buffer, strlen((char *)pb.buffer)); else sb_str(&out, "FAIL");
            global_hooks.deallocate(pb.buffer); cJSON_Delete(it);
        } else if (!strcmp(op, "print_string")) {
            unsigned char *s = malloc(fl[0] + 1); memcpy(s, f[0], fl[0]); s[fl[0]] = 0; printbuffer pb = new_pbuf();
            if (print_string_ptr(s, &pb)) sb_hex(&out, pb.buffer, strlen((char *)pb.buffer)); else sb_str(&out, "FAIL");
            global_hooks.deallocate(pb.buffer); free(s);
        } else if (!strcmp(op, "print")) {
            const char *p = (const char *)f[0]; cJSON *it = undump(&p);
            char *s = cs ? cJSON_Print(it) : cJSON_PrintUnformatted(it);
            if (s) { sb_hex(&out, (unsigned char *)s, strlen(s)); free(s); } else sb_str(&out, "FAIL");
            cJSON_Delete(it);
        } else if (!strcmp(op, "minify")) {
            char *s = malloc(fl[0] + 1); memcpy(s, f[0], fl[0]); s[fl[0]] = 0;
            cJSON_Minify(s); sb_hex(&out, (unsigned char *)s, strlen(s)); free(s);
        } else if (!strcmp(op, "compare")) {
            const char *p = (const char *)f[0], *q = (const char *)f[1]; cJSON *a = undump(&p), *b = undump(&q);
            sb_str(&out, cJSON_Compare(a, b, cs) ? "1" : "0"); cJSON_Delete(a); cJSON_Delete(b);
        } else if (!strcmp(op, "get")) {
            const char *p = (const char *)f[0]; cJSON *a = undump(&p);
            cJSON *r = cs ? cJSON_GetObjectItemCaseSensitive(a, (char *)f[1]) : cJSON_GetObjectItem(a, (char *)f[1]);
            if (r) dump(&out, r); else sb_str(&out, "NONE"); cJSON_Delete(a);
        } else if (!strcmp(op, "pointer")) {
            const char *p = (const char *)f[0]; cJSON *a = undump(&p);
            cJSON *r = cs ? cJSONUtils_GetPointerCaseSensitive(a, (char *)f[1]) : cJSONUtils_GetPointer(a, (char *)f[1]);
            if (r) dump(&out, r); else sb_str(&out, "NONE"); cJSON_Delete(a);
        } else if (!strcmp(op, "patch_apply")) {
            const char *p = (const char *)f[0], *q = (const char *)f[1]; cJSON *doc = undump(&p), *pt = undump(&q); char tmp[32];
            int st = cs ? cJSONUtils_ApplyPatchesCaseSensitive(doc, pt) : cJSONUtils_ApplyPatches(doc, pt);
            snprintf(tmp, sizeof tmp, "%d ", st); sb_str(&out, tmp); dump(&out, doc); cJSON_Delete(doc); cJSON_Delete(pt);
        } else if (!strcmp(op, "patch_generate")) {
            const char *p = (const char *)f[0], *q = (const char *)f[1]; cJSON *a = undump(&p), *b = undump(&q);
            cJSON *r = cs ? cJSONUtils_GeneratePatchesCaseSensitive(a, b) : cJSONUtils_GeneratePatches(a, b);
            dump(&out, r); cJSON_Delete(r); cJSON_Delete(a); cJSON_Delete(b);
        } else if (!strcmp(op, "merge_apply")) {
            const char *p = (const char *)f[0], *q = (const char *)f[1]; cJSON *a = undump(&p), *b = undump(&q);
            cJSON *r = cs ? cJSONUtils_MergePatchCaseSensitive(a, b) : cJSONUtils_MergePatch(a, b);
            dump(&out, r); cJSON_Delete(r); cJSON_Delete(b);   /* MergePatch consumes the target */
        } else if (!strcmp(op, "merge_generate")) {
            const char *p = (const char *)f[0], *q = (const char *)f[1]; cJSON *a = undump(&p), *b = undump(&q);
            cJSON *r = cs ? cJSONUtils_GenerateMergePatchCaseSensitive(a, b) : cJSONUtils_GenerateMergePatch(a, b);
            if (r) dump(&out, r); else sb_str(&out, "NONE"); cJSON_Delete(r); cJSON_Delete(a); cJSON_Delete(b);
        } else if (!strcmp(op, "sort")) {
            const char *p = (const char *)f[0]; cJSON *a = undump(&p);
            if (cs) cJSONUtils_SortObjectCaseSensitive(a); else cJSONUtils_SortObject(a);
            dump(&out, a); cJSON_Delete(a);
        } else { fprintf(stderr, "unknown op %s\n", op); return 2; }
        (void)raw;
        for (size_t i = 0; i < nf; i++) free(f[i]);
        fwrite(out.p, 1, out.n, stdout); fputc('\n', stdout); free(out.p);
    }
    free(line);
    return 0;
}
