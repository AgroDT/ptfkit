#ifndef PTFKIT_DETAIL_QRF_PREPARED_H
#define PTFKIT_DETAIL_QRF_PREPARED_H

#include <stdbool.h>

typedef struct {
    bool present;
    double value;
} ptfkit_qrf_optional;

typedef struct {
    const double *values;
    size_t length;
} ptfkit_qrf_column;

typedef struct {
    bool present;
    ptfkit_qrf_column column;
} ptfkit_qrf_optional_column;

/* Error strings are static. A null field supplies no additional detail. */
typedef struct {
    const char *message;
    const char *model;
    const char *predictor;
    const char *file;
} ptfkit_qrf_error;

typedef struct {
    const ptfkit_qrf_collection *collection;
    char *directory;
    ptfkit_qrf_model **forests;
    size_t references;
} ptfkit_qrf_source;

typedef struct {
    ptfkit_qrf_source *source;
    const ptfkit_qrf_model *forest;
    size_t choice;
    size_t length;
    bool batch;
    double scalar[PTFKIT_QRF_MAX_INPUTS];
    const double *columns[PTFKIT_QRF_MAX_INPUTS];
} ptfkit_qrf_prepared;

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_source_open(const char *directory,
                                                                      const char *collection,
                                                                      ptfkit_qrf_source **out) {
    if (!out) {
        return PTFKIT_MODEL_INPUT;
    }
    *out = NULL;

    if (!directory || !*directory) {
        return PTFKIT_MODEL_INPUT;
    }

    const ptfkit_qrf_collection *entry = ptfkit_detail_qrf_collection(collection);
    if (!entry || !entry->target_count) {
        return PTFKIT_MODEL_INPUT;
    }

    ptfkit_qrf_source *source = (ptfkit_qrf_source *)malloc(sizeof(*source));
    if (!source) {
        return PTFKIT_MODEL_MEMORY;
    }

    size_t length = strlen(directory) + 1;
    source->directory = (char *)malloc(length);
    source->forests = (ptfkit_qrf_model **)calloc(entry->count, sizeof(*source->forests));
    if (!source->directory || !source->forests) {
        free(source->directory);
        free(source->forests);
        free(source);
        return PTFKIT_MODEL_MEMORY;
    }

    memcpy(source->directory, directory, length);
    source->collection = entry;
    source->references = 1;
    *out = source;
    return PTFKIT_MODEL_OK;
}

/* Source and prepared handle creation/destruction share a cache; synchronize these operations. */
PTFKIT_MODEL_INLINE void ptfkit_detail_qrf_source_free(ptfkit_qrf_source *source) {
    if (source && --source->references == 0) {
        for (size_t i = 0; i < source->collection->count; ++i) {
            ptfkit_qrf_free(source->forests[i]);
        }

        free(source->forests);
        free(source->directory);
        free(source);
    }
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_error(ptfkit_model_status status,
                                                                ptfkit_qrf_error *error,
                                                                const char *message,
                                                                const ptfkit_qrf_model *model,
                                                                const char *predictor) {
    if (error) {
        error->message = message;
        error->model = model ? model->name : NULL;
        error->predictor = predictor;
        error->file = model ? model->file : NULL;
    }

    return status;
}

PTFKIT_MODEL_INLINE const ptfkit_qrf_target *
ptfkit_detail_qrf_target(const ptfkit_qrf_source *source, const char *name) {
    for (size_t i = 0; i < source->collection->target_count; ++i) {
        const ptfkit_qrf_target *target = &source->collection->targets[i];
        if (strcmp(name, target->name) == 0) {
            return target;
        }
    }

    return NULL;
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_resolve(const ptfkit_qrf_source *source,
                                                                  const ptfkit_qrf_target *target,
                                                                  size_t *choice,
                                                                  uint64_t available,
                                                                  ptfkit_qrf_error *error) {
    if (error) {
        memset(error, 0, sizeof(*error));
    }

    if (*choice == 0) {
        for (size_t i = 0; i < target->row_count; ++i) {
            if (target->rows[i].available == available) {
                *choice = target->rows[i].choice;
                break;
            }
        }
    }

    if (*choice == 0 || *choice > target->count) {
        return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error,
                                       "no PTF for the requested selection", NULL, NULL);
    }

    const ptfkit_qrf_variant *variant = &target->variants[*choice - 1];
    const ptfkit_qrf_model *forest = &source->collection->models[variant->forest];
    for (size_t i = 0; i < forest->inputs; ++i) {
        size_t index = variant->predictors[i];
        if (!(available & (UINT64_C(1) << index))) {
            return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "missing predictor", forest,
                                           source->collection->predictors[index]);
        }
    }

    return PTFKIT_MODEL_OK;
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_bind(ptfkit_qrf_source *source,
                                                               const ptfkit_qrf_variant *variant,
                                                               size_t choice,
                                                               ptfkit_qrf_prepared *prepared,
                                                               ptfkit_qrf_error *error) {
    size_t index = variant->forest;
    if (!source->forests[index]) {
        const ptfkit_qrf_model *forest = &source->collection->models[index];
        ptfkit_model_status status =
            ptfkit_detail_qrf_open_forest(source->directory, forest, &source->forests[index]);
        if (status != PTFKIT_MODEL_OK) {
            return ptfkit_detail_qrf_error(status, error, "cannot read weights", forest, NULL);
        }
    }

    ++source->references;
    prepared->source = source;
    prepared->choice = choice;
    prepared->forest = source->forests[index];
    return PTFKIT_MODEL_OK;
}

PTFKIT_MODEL_INLINE void ptfkit_detail_qrf_prepared_release(ptfkit_qrf_prepared *prepared) {
    ptfkit_detail_qrf_source_free(prepared->source);
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_prepare(
    ptfkit_qrf_source *source, const ptfkit_qrf_target *target, size_t choice, uint64_t available,
    const double *values, const ptfkit_qrf_column *columns, ptfkit_qrf_prepared *prepared,
    ptfkit_qrf_error *error) {
    ptfkit_model_status status =
        ptfkit_detail_qrf_resolve(source, target, &choice, available, error);
    if (status != PTFKIT_MODEL_OK) {
        return status;
    }

    const ptfkit_qrf_variant *variant = &target->variants[choice - 1];
    const ptfkit_qrf_model *forest = &source->collection->models[variant->forest];
    prepared->batch = columns != NULL;
    prepared->length = columns ? columns[variant->predictors[0]].length : 1;
    for (size_t i = 0; i < forest->inputs; ++i) {
        size_t index = variant->predictors[i];
        const char *name = source->collection->predictors[index];
        if (columns) {
            ptfkit_qrf_column column = columns[index];
            if (column.length != prepared->length || (!column.values && column.length)) {
                return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "invalid column", forest,
                                               name);
            }

            for (size_t row = 0; row < column.length; ++row) {
                if (isnan(column.values[row])) {
                    return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "NaN predictor",
                                                   forest, name);
                }
            }

            prepared->columns[i] = column.values;
        } else {
            if (isnan(values[index])) {
                return ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, error, "NaN predictor", forest,
                                               name);
            }

            prepared->scalar[i] = values[index];
        }
    }

    return ptfkit_detail_qrf_bind(source, variant, choice, prepared, error);
}

PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_prepared_eval(
    const ptfkit_qrf_prepared *prepared, const double *values, double *out, double *samples) {
    const ptfkit_qrf_model *forest = prepared->forest;
    return forest->calculate(forest, values, out, out + forest->means, samples);
}

#endif
