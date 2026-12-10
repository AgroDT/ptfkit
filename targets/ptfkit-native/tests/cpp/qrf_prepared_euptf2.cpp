#include "support/close_enough.h"

#include <cstdlib>

import ptfkit.szabo_weynants_weber2021;

int main() {
    const char *directory = std::getenv("PTFKIT_EUPTF2_WEIGHTS_DIR");
    if (!directory) {
        return 77;
    }

    const double ussand[] = {1.0, 3.4};
    const double ussilt[] = {53.0, 58.1};
    const double usclay[] = {46.0, 38.6};
    const double depth_m[] = {60.0, 20.0};
    const double oc[] = {1.69, 2.67};
    const ptfkit::Euptf2BatchInputs batch{
        .ussand = ussand, .ussilt = ussilt, .usclay = usclay, .depth_m = depth_m, .oc = oc};

    auto prepared =
        ptfkit::Euptf2::from_dir(directory).prepare_awc2_batch(ptfkit::Euptf2::Awc2::Auto, batch);
    const auto result = prepared.calc();
    if (prepared.ptf() != ptfkit::Euptf2::Awc2::Ptf02 || result.size() != 2) {
        return 1;
    }

    // Original R package mean and median for the first AWC_2_PTF02 verification row.
    assert_close(result[0].mean, 0.264304384920635, 1e-12, 0.0, "volumetric_water_content",
                 "volume_fraction", "original R package", "first mean");
    assert_close(result[0].q50, 0.209, 1e-12, 0.0, "volumetric_water_content", "volume_fraction",
                 "original R package", "first median");
    return 0;
}
