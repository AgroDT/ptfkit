#ifndef PTFKIT_DETAIL_QRF_H
#define PTFKIT_DETAIL_QRF_H
typedef struct {
    size_t id;
    const char *name;
    size_t inputs, components, means, trees;
    const unsigned char (*data)[897];
    size_t default_count;
    double default_probabilities[64];
} ptfkit_euptf2_model;
#ifdef __cplusplus
extern "C" {
#endif
/* @EUPTF2_C_CONTRACTS@ */
#ifdef __cplusplus
}
#endif
PTFKIT_MODEL_INLINE const ptfkit_euptf2_model *ptfkit_euptf2_builtin(const char *name){
    for(size_t i=0;name && i<sizeof(ptfkit_detail_qrf_models)/sizeof(ptfkit_detail_qrf_models[0]);i++)
        if(strcmp(name,ptfkit_detail_qrf_models[i].name)==0)return ptfkit_detail_qrf_models+i;
    return NULL;
}
PTFKIT_MODEL_INLINE uint32_t ptfkit_qrf_u32(const unsigned char *p){
    return (uint32_t)p[0] | (uint32_t)p[1]<<8 | (uint32_t)p[2]<<16 | (uint32_t)p[3]<<24;
}
PTFKIT_MODEL_INLINE double ptfkit_qrf_number(const unsigned char *p){
    uint64_t bits=ptfkit_qrf_u32(p) | ((uint64_t)ptfkit_qrf_u32(p+4)<<32);
    double v;memcpy(&v,&bits,sizeof(v));return v;
}
PTFKIT_MODEL_INLINE int ptfkit_detail_qrf_compare(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_statistics(
 const ptfkit_euptf2_model *model,size_t component,const double *inputs,size_t nin,
 const double *probabilities,size_t nq,double *mean,double *quantiles) {
    for(size_t i=0;i<nin;i++)if(isnan(inputs[i]))return PTFKIT_MODEL_INPUT;
    double sum=0,samples[1000];
    for(size_t t=0;t<model->trees;t++){
        size_t index=component*model->trees+t;
        for(;;){
            const unsigned char *p=model->data[index/32]+(index%32)*28;
            uint32_t left=ptfkit_qrf_u32(p);
            if(!left){sum+=ptfkit_qrf_number(p+12);samples[t]=ptfkit_qrf_number(p+20);break;}
            index=inputs[ptfkit_qrf_u32(p+8)]<=ptfkit_qrf_number(p+12)?left:ptfkit_qrf_u32(p+4);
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

/* @QRF_CALCULATIONS@ */
/* Quantiles are parameter-major. NULL selects the specification defaults; nq
   must match their count. All counts must match the contract and storage. */
PTFKIT_MODEL_INLINE ptfkit_model_status ptfkit_detail_qrf_predict(const ptfkit_euptf2_model *model,
                                                              const double *inputs, size_t nin,
                                                              const double *probabilities,
                                                              size_t nq, double *means, size_t nm,
                                                              double *quantiles, size_t nv) {
    if (!means || !quantiles || nm > 7 || nv > 384)
        return PTFKIT_MODEL_INPUT;
    for (size_t i = 0; i < nm; ++i)
        means[i] = NAN;
    for (size_t i = 0; i < nv; ++i)
        quantiles[i] = NAN;
    if (!model || nq < 1 || nq > 64)
        return PTFKIT_MODEL_INPUT;
    const ptfkit_euptf2_model *c = model;
    if (!inputs || nin != c->inputs || nm != c->means || nv != c->components * nq)
        return PTFKIT_MODEL_INPUT;
    if (!probabilities) {
        if (nq != c->default_count)
            return PTFKIT_MODEL_INPUT;
        probabilities = c->default_probabilities;
    }
    for (size_t i = 0; i < nin; ++i)
        if (isnan(inputs[i]))
            return PTFKIT_MODEL_INPUT;
    for (size_t i = 0; i < nq; ++i)
        if (!(probabilities[i] > 0 && probabilities[i] < 1))
            return PTFKIT_MODEL_INPUT;
    return ptfkit_detail_qrf_dispatch(model, inputs, probabilities, nq, means, quantiles);
}
#endif
