#ifndef PTFKIT_MODELS_H
#define PTFKIT_MODELS_H
#include <ptfkit/detail/model_api.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
#ifdef _WIN32
#pragma push_macro("NOMINMAX")
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#pragma pop_macro("NOMINMAX")
#endif
#include <ptfkit/detail/qrf_limits.h>

typedef struct ptfkit_qrf_model {
    size_t id;
    const char *name, *file;
    size_t inputs, components, means, trees;
    unsigned char *data;
    size_t nodes;
    size_t default_count;
    double default_probabilities[PTFKIT_QRF_MAX_LEVELS];
    ptfkit_model_status (*calculate)(const struct ptfkit_qrf_model *, const double *, double *,
                                     double *, double *);
} ptfkit_qrf_model;

typedef struct {
    size_t forest;
    size_t predictors[PTFKIT_QRF_MAX_INPUTS];
} ptfkit_qrf_variant;

typedef struct {
    uint64_t available;
    size_t choice;
} ptfkit_qrf_selection_row;

typedef struct {
    const char *name;
    const ptfkit_qrf_variant *variants;
    size_t count;
    const ptfkit_qrf_selection_row *rows;
    size_t row_count;
} ptfkit_qrf_target;

typedef struct {
    const char *name;
    const ptfkit_qrf_model *models;
    size_t count;
    const char *const *predictors;
    const ptfkit_qrf_target *targets;
    size_t target_count;
} ptfkit_qrf_collection;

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
    const ptfkit_qrf_model *model, size_t component, const double *inputs, size_t nin,
    const double *probabilities, size_t nq, double *mean, double *quantiles, double *samples) {
    double sum = 0;
    for (size_t t = 0; t < model->trees; t++) {
        size_t index = component * model->trees + t;
        for (;;) {
            if (index >= model->nodes) {
                return PTFKIT_MODEL_INPUT;
            }

            const unsigned char *p = model->data + index * 28u;
            uint32_t left = ptfkit_qrf_u32(p);
            if (!left) {
                sum += ptfkit_qrf_number(p + 12);
                samples[t] = ptfkit_qrf_number(p + 20);
                break;
            }

            uint32_t feature = ptfkit_qrf_u32(p + 8);
            if (feature >= nin) {
                return PTFKIT_MODEL_INPUT;
            }

            size_t next =
                inputs[feature] <= ptfkit_qrf_number(p + 12) ? left : ptfkit_qrf_u32(p + 4);
            if (next <= index) {
                return PTFKIT_MODEL_INPUT;
            }
            index = next;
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
#include <ptfkit/detail/qrf_npy.h>

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_predict(const ptfkit_qrf_model *model,
                                                                  const double *inputs,
                                                                  double *means,
                                                                  double *quantiles) {
    for (size_t i = 0; i < model->inputs; ++i) {
        if (isnan(inputs[i])) {
            return PTFKIT_MODEL_INPUT;
        }
    }

    double samples[PTFKIT_QRF_MAX_TREES];
    return model->calculate(model, inputs, means, quantiles, samples);
}

/* Release the selected forest and its parameters. */
PTFKIT_MODEL_INLINE void ptfkit_qrf_free(ptfkit_qrf_model *model) {
    if (model) {
        free(model->data);
        free(model);
    }
}

PTFKIT_MODEL_INLINE const ptfkit_qrf_collection *
ptfkit_detail_qrf_collection(const char *collection) {
    for (size_t i = 0;
         i < sizeof(ptfkit_detail_qrf_collections) / sizeof(ptfkit_detail_qrf_collections[0]);
         ++i) {
        const ptfkit_qrf_collection *entry = &ptfkit_detail_qrf_collections[i];
        if (strcmp(collection, entry->name) == 0) {
            return entry;
        }
    }

    return NULL;
}

PTFKIT_MODEL_INLINE const ptfkit_qrf_model *ptfkit_detail_qrf_forest(const char *collection,
                                                                     const char *name) {
    const ptfkit_qrf_collection *entry = ptfkit_detail_qrf_collection(collection);
    if (entry) {
        for (size_t i = 0; i < entry->count; ++i) {
            if (strcmp(name, entry->models[i].name) == 0) {
                return &entry->models[i];
            }
        }
    }

    return NULL;
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_open_forest(
    const char *directory, const ptfkit_qrf_model *forest, ptfkit_qrf_model **out) {
    *out = NULL;
    size_t length = strlen(directory) + strlen(forest->file) + 2;
    char *path = (char *)malloc(length);
    if (!path) {
        return PTFKIT_MODEL_MEMORY;
    }

    snprintf(path, length, "%s/%s", directory, forest->file);
#ifdef _WIN32
    int count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    if (!count) {
        free(path);
        return PTFKIT_MODEL_INPUT;
    }
    wchar_t *wide = (wchar_t *)calloc((size_t)count, sizeof(*wide));
    if (!wide) {
        free(path);
        return PTFKIT_MODEL_MEMORY;
    }
    FILE *stream = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, wide, count)
                       ? _wfopen(wide, L"rb")
                       : NULL;
    free(wide);
#else
    FILE *stream = fopen(path, "rb");
#endif
    free(path);
    if (!stream) {
        return PTFKIT_MODEL_INPUT;
    }

    ptfkit_model_status status = PTFKIT_MODEL_INPUT;
    size_t nodes;
    if (ptfkit_detail_qrf_npy_header(stream, &nodes) &&
        nodes >= forest->trees * forest->components && nodes <= SIZE_MAX / 28u) {
        ptfkit_qrf_model *model = (ptfkit_qrf_model *)malloc(sizeof(*model));
        if (model) {
            *model = *forest;
            model->nodes = nodes;
            model->data = (unsigned char *)malloc(nodes * 28u);
            if (!model->data) {
                status = PTFKIT_MODEL_MEMORY;
            } else if (fread(model->data, 28u, nodes, stream) == nodes && fgetc(stream) == EOF &&
                       !ferror(stream)) {
                *out = model;
                status = PTFKIT_MODEL_OK;
            }

            if (status != PTFKIT_MODEL_OK) {
                ptfkit_qrf_free(model);
            }
        } else {
            status = PTFKIT_MODEL_MEMORY;
        }
    }

    fclose(stream);
    return status;
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_from_dir(const char *directory,
                                                                   const char *collection,
                                                                   const char *name,
                                                                   ptfkit_qrf_model **out) {
    if (!out) {
        return PTFKIT_MODEL_INPUT;
    }
    *out = NULL;

    if (!directory || !collection || !name) {
        return PTFKIT_MODEL_INPUT;
    }

    const ptfkit_qrf_model *forest = ptfkit_detail_qrf_forest(collection, name);
    if (!forest) {
        return PTFKIT_MODEL_INPUT;
    }

    return ptfkit_detail_qrf_open_forest(directory, forest, out);
}

/* Open one forest from a collection without a published selection table. */
PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_qrf_from_dir(const char *directory,
                                                            const char *collection,
                                                            const char *name,
                                                            ptfkit_qrf_model **out) {
    const ptfkit_qrf_collection *entry =
        collection ? ptfkit_detail_qrf_collection(collection) : NULL;
    if (entry && entry->target_count) {
        if (out) {
            *out = NULL;
        }
        return PTFKIT_MODEL_INPUT;
    }

    return ptfkit_detail_qrf_from_dir(directory, collection, name, out);
}

#include <ptfkit/detail/qrf_prepared.h>

#endif
