#include <cmath>

import ptfkit.zhang_schaap2017;

int main() {
    const auto model = ptfkit::Rosetta3::builtin();
    const auto result = model.calc_ptf_zhang2017_mod2(30.0, 30.0, 40.0);
    return std::isfinite(result.theta_s_mean) ? 0 : 1;
}
