module;
#include <ptfkit/models.h>

#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

export module ptfkit.qrf;

export namespace ptfkit {
class QrfModelError : public std::invalid_argument {
  public:
    explicit QrfModelError(const std::string &message = "invalid model or predictors")
        : std::invalid_argument(message) {}
};

inline void check_qrf_status(ptfkit_model_status status, const ptfkit_qrf_error *error = nullptr) {
    if (status == PTFKIT_MODEL_MEMORY) {
        throw std::bad_alloc();
    }

    if (status != PTFKIT_MODEL_OK) {
        if (!error || !error->message) {
            throw QrfModelError();
        }

        std::string message;
        if (error->model) {
            message += std::string(error->model) + ": ";
        }

        message += error->message;
        if (error->predictor) {
            message += std::string(" ") + error->predictor;
        } else if (error->file) {
            message += std::string(" ") + error->file;
        }

        throw QrfModelError(message);
    }
}

template <class Native, class Result, class Choice, auto Free, auto Ptf, auto Calc>
class PreparedQrf {
    std::unique_ptr<Native, decltype(Free)> prepared_;

  public:
    explicit PreparedQrf(Native *prepared) : prepared_(prepared, Free) {}

    Choice ptf() const { return static_cast<Choice>(Ptf(prepared_.get())); }

    Result calc() const {
        Result result;
        check_qrf_status(Calc(prepared_.get(), &result));
        return result;
    }
};

template <class Native, class Result, class Choice, auto Free, auto Ptf, auto Length, auto Calc>
class PreparedQrfBatch {
    std::unique_ptr<Native, decltype(Free)> prepared_;

  public:
    explicit PreparedQrfBatch(Native *prepared) : prepared_(prepared, Free) {}

    Choice ptf() const { return static_cast<Choice>(Ptf(prepared_.get())); }

    std::vector<Result> calc() const {
        std::vector<Result> result(Length(prepared_.get()));
        check_qrf_status(Calc(prepared_.get(), result.data(), result.size()));
        return result;
    }
};

class QrfForest {
  protected:
    using Handle = std::unique_ptr<::ptfkit_qrf_model, decltype(&::ptfkit_qrf_free)>;

    Handle model_;

    explicit QrfForest(Handle model) : model_(std::move(model)) {}

    static Handle load(const char *directory, const char *collection, const char *name) {
        ::ptfkit_qrf_model *model;
        auto status = ::ptfkit_qrf_from_dir(directory, collection, name, &model);
        if (status == PTFKIT_MODEL_MEMORY) {
            throw std::bad_alloc();
        }

        if (status != PTFKIT_MODEL_OK) {
            const auto *forest =
                collection && name ? ::ptfkit_detail_qrf_forest(collection, name) : nullptr;
            if (directory && forest) {
                throw QrfModelError(std::string("cannot read QRF weights ") + directory + '/' +
                                    forest->file);
            }

            throw QrfModelError("invalid QRF directory, collection or model name");
        }

        return Handle(model, ::ptfkit_qrf_free);
    }
};
} // namespace ptfkit
