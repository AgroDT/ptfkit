#ifndef PTFKIT_MODELS_H
#define PTFKIT_MODELS_H
#include <ptfkit/detail/model_api.h>
#include <ptfkit/detail/sha256.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <float.h>
#include <math.h>
#define PTFKIT_MODEL_MAX_BYTES ((size_t)67108864)
typedef struct {
    const unsigned char *data;
    size_t size, pos;
    int invalid;
} ptfkit_detail_reader;
PTFKIT_MODEL_INLINE uint64_t ptfkit_detail_read(ptfkit_detail_reader *r, size_t n) {
    if (r->invalid || n > r->size - r->pos) {
        r->invalid = 1;
        return 0;
    }
    uint64_t value = 0;
    for (size_t i = 0; i < n; ++i)
        value |= (uint64_t)r->data[r->pos++] << (8 * i);
    return value;
}
PTFKIT_MODEL_INLINE double ptfkit_detail_read_double(ptfkit_detail_reader *r) {
    uint64_t bits = ptfkit_detail_read(r, 8);
    double value;
    memcpy(&value, &bits, 8);
    if (!isfinite(value))
        r->invalid = 1;
    return value;
}
#include <ptfkit/detail/qrf.h>
#endif
