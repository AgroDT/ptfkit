#include <ptfkit/szabo_weynants_weber2021.h>
#include "support/close_enough.h"

static int check_preparation_errors(void) {
    ptfkit_euptf2 *collection;
    if (ptfkit_euptf2_from_dir("unused", &collection) != PTFKIT_MODEL_OK) {
        return 1;
    }

    ptfkit_euptf2_inputs soil = {0};
    soil.ussand = 1.0;
    soil.ussilt = 53.0;
    soil.usclay = 46.0;
    soil.depth_m = 60.0;
    soil.bd.present = true;
    soil.bd.value = 1.3;
    soil.ph_h2o.present = true;
    soil.ph_h2o.value = 6.5;
    soil.cec.present = true;
    soil.cec.value = 10.0;

    // Table 11 recommends FC_PTF11 for this combination; the forest requires CaCO3.
    ptfkit_euptf2_fc_prepared *prepared;
    ptfkit_qrf_error error;
    ptfkit_model_status status =
        ptfkit_euptf2_prepare_fc(collection, PTFKIT_EUPTF2_FC_AUTO, &soil, &prepared, &error);
    ptfkit_euptf2_free(collection);
    if (status != PTFKIT_MODEL_INPUT || prepared || !error.model || !error.predictor ||
        strcmp(error.model, "FC_PTF11") != 0 || strcmp(error.predictor, "caco3") != 0) {
        return 1;
    }

    return 0;
}

int main(void) {
    if (check_preparation_errors() != 0) {
        return 1;
    }

    const char *directory = getenv("PTFKIT_EUPTF2_WEIGHTS_DIR");
    if (!directory) {
        return 77;
    }

    const double ussand[] = {1.0, 3.4};
    const double ussilt[] = {53.0, 58.1};
    const double usclay[] = {46.0, 38.6};
    const double depth_m[] = {60.0, 20.0};
    ptfkit_euptf2_batch_inputs batch = {0};
    batch.ussand.values = ussand;
    batch.ussand.length = 2;
    batch.ussilt.values = ussilt;
    batch.ussilt.length = 2;
    batch.usclay.values = usclay;
    batch.usclay.length = 2;
    batch.depth_m.values = depth_m;
    batch.depth_m.length = 2;

    ptfkit_euptf2 *collection;
    if (ptfkit_euptf2_from_dir(directory, &collection) != PTFKIT_MODEL_OK) {
        return 1;
    }

    ptfkit_euptf2_awc2_prepared *prepared;
    ptfkit_model_status status = ptfkit_euptf2_prepare_awc2_batch(
        collection, PTFKIT_EUPTF2_AWC2_AUTO, &batch, &prepared, NULL);
    ptfkit_euptf2_free(collection);
    if (status != PTFKIT_MODEL_OK) {
        return 1;
    }

    euptf2_awc2_statistics result[2];
    ptfkit_euptf2_awc2 choice = ptfkit_euptf2_awc2_prepared_ptf(prepared);
    status = ptfkit_euptf2_awc2_prepared_calc_batch(prepared, result, 2);
    ptfkit_euptf2_awc2_prepared_free(prepared);
    if (status != PTFKIT_MODEL_OK || choice != PTFKIT_EUPTF2_AWC2_PTF01) {
        return 1;
    }

    // Original R package means and medians for the first two AWC_2_PTF01 verification rows.
    assert_close(result[0].mean, 0.206020837964712, 1e-12, 0.0, "volumetric_water_content",
                 "volume_fraction", "original R package", "first mean");
    assert_close(result[0].q50, 0.2085, 1e-12, 0.0, "volumetric_water_content", "volume_fraction",
                 "original R package", "first median");
    assert_close(result[1].mean, 0.180378117932625, 1e-12, 0.0, "volumetric_water_content",
                 "volume_fraction", "original R package", "second mean");
    assert_close(result[1].q50, 0.188, 1e-12, 0.0, "volumetric_water_content", "volume_fraction",
                 "original R package", "second median");
    return 0;
}
