#ifndef PTFKIT_DETAIL_MODEL_API_H
#define PTFKIT_DETAIL_MODEL_API_H
/* External inline linkage in C++ keeps exported module bodies free of TU-local references. */
#ifdef __cplusplus
#define PTFKIT_MODEL_INLINE inline
#else
#define PTFKIT_MODEL_INLINE static inline
#endif
typedef enum {
    PTFKIT_MODEL_OK = 0,
    PTFKIT_MODEL_IO = 1,
    PTFKIT_MODEL_INTEGRITY = 2,
    PTFKIT_MODEL_FORMAT = 3,
    PTFKIT_MODEL_MEMORY = 4,
    PTFKIT_MODEL_INPUT = 5
} ptfkit_model_status;

typedef enum {
    PTFKIT_ESTIMATE_ARITHMETIC = 0,
    PTFKIT_ESTIMATE_LOG10 = 1,
    PTFKIT_ESTIMATE_GEOMETRIC = 2
} ptfkit_estimate;
#endif
