#ifndef PTFKIT_MODELS_H
#define PTFKIT_MODELS_H
#include <ptfkit/detail/model_api.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include <ptfkit/detail/qrf_limits.h>

typedef struct {
    size_t id;
    const char *name;
    size_t inputs, components, means, trees;
    const unsigned char (*data)[897];
    size_t default_count;
    double default_probabilities[PTFKIT_QRF_MAX_LEVELS];
} ptfkit_euptf2_model;

PTFKIT_MODEL_INLINE uint32_t ptfkit_qrf_u32(const unsigned char *p) {
    return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}
PTFKIT_MODEL_INLINE double ptfkit_qrf_number(const unsigned char *p) {
    uint64_t bits = ptfkit_qrf_u32(p) | ((uint64_t)ptfkit_qrf_u32(p + 4) << 32);
    double v;
    memcpy(&v, &bits, sizeof(v));
    return v;
}
PTFKIT_MODEL_INLINE int ptfkit_detail_qrf_compare(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_statistics(
    const ptfkit_euptf2_model *model, size_t component, const double *inputs, size_t nin,
    const double *probabilities, size_t nq, double *mean, double *quantiles) {
    for (size_t i = 0; i < nin; i++)
        if (isnan(inputs[i]))
            return PTFKIT_MODEL_INPUT;
    double sum = 0, samples[PTFKIT_QRF_MAX_TREES];
    for (size_t t = 0; t < model->trees; t++) {
        size_t index = component * model->trees + t;
        for (;;) {
            const unsigned char *p = model->data[index / 32] + (index % 32) * 28;
            uint32_t left = ptfkit_qrf_u32(p);
            if (!left) {
                sum += ptfkit_qrf_number(p + 12);
                samples[t] = ptfkit_qrf_number(p + 20);
                break;
            }
            index = inputs[ptfkit_qrf_u32(p + 8)] <= ptfkit_qrf_number(p + 12)
                        ? left
                        : ptfkit_qrf_u32(p + 4);
        }
    }
    qsort(samples, model->trees, sizeof(double), ptfkit_detail_qrf_compare);
    *mean = sum / (double)model->trees;
    for (size_t i = 0; i < nq; ++i) {
        double h = (double)(model->trees - 1) * probabilities[i];
        size_t lo = (size_t)floor(h), hi = (size_t)ceil(h);
        double g = h - (double)lo;
        quantiles[i] =
            samples[lo] == samples[hi] ? samples[lo] : (1 - g) * samples[lo] + g * samples[hi];
    }
    return PTFKIT_MODEL_OK;
}

#include <ptfkit/detail/qrf.h>

PTFKIT_MODEL_INLINE const ptfkit_euptf2_model *ptfkit_euptf2_builtin(const char *name) {
    for (size_t i = 0;
         name && i < sizeof(ptfkit_detail_qrf_models) / sizeof(ptfkit_detail_qrf_models[0]); i++)
        if (strcmp(name, ptfkit_detail_qrf_models[i].name) == 0)
            return ptfkit_detail_qrf_models + i;
    return NULL;
}
#endif
