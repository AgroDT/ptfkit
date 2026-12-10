#define PY_SSIZE_T_CLEAN
#include <Python.h>
#include <ptfkit/models.h>

static PyObject *ptfkit_python_failure(PyObject *module) {
    PyObject *error = PyObject_GetAttrString(module, "ModelInputError");
    if (error) {
        PyErr_SetString(error, "invalid model or predictors");
        Py_DECREF(error);
    }
    return NULL;
}

static int ptfkit_python_inputs(PyObject *module, PyObject *values, double *x, size_t count) {
    PyObject *seq = PySequence_Fast(values, "predictors must be a sequence");
    if (!seq)
        return 0;
    Py_ssize_t n = PySequence_Fast_GET_SIZE(seq);
    if (n != (Py_ssize_t)count) {
        Py_DECREF(seq);
        ptfkit_python_failure(module);
        return 0;
    }
    for (Py_ssize_t i = 0; i < n; ++i) {
        x[i] = PyFloat_AsDouble(PySequence_Fast_GET_ITEM(seq, i));
        if (PyErr_Occurred()) {
            Py_DECREF(seq);
            return 0;
        }
    }
    Py_DECREF(seq);
    return 1;
}

static void ptfkit_python_qrf_free(PyObject *capsule) {
    ptfkit_qrf_model *model = PyCapsule_GetPointer(capsule, "ptfkit.QrfModel");
    ptfkit_qrf_free(model);
}

static PyObject *ptfkit_python_qrf_from_dir(PyObject *module, PyObject *args) {
    (void)module;
    PyObject *directory;
    const char *collection, *name;
    if (!PyArg_ParseTuple(args, "O&ss", PyUnicode_FSConverter, &directory, &collection, &name)) {
        return NULL;
    }

    ptfkit_qrf_model *model;
    ptfkit_model_status status =
        ptfkit_qrf_from_dir(PyBytes_AS_STRING(directory), collection, name, &model);
    if (status != PTFKIT_MODEL_OK) {
        const ptfkit_qrf_model *forest = ptfkit_detail_qrf_forest(collection, name);
        if (status == PTFKIT_MODEL_MEMORY) {
            PyErr_NoMemory();
        } else if (forest) {
            PyErr_Format(PyExc_OSError, "cannot read QRF weights %s/%s",
                         PyBytes_AS_STRING(directory), forest->file);
        } else {
            PyErr_Format(PyExc_ValueError, "unknown QRF model %s in %s", name, collection);
        }

        Py_DECREF(directory);
        return NULL;
    }
    Py_DECREF(directory);

    PyObject *capsule = PyCapsule_New(model, "ptfkit.QrfModel", ptfkit_python_qrf_free);
    if (!capsule) {
        ptfkit_qrf_free(model);
    }

    return capsule;
}

static PyObject *ptfkit_python_qrf_predict(PyObject *module, PyObject *args) {
    PyObject *capsule, *inputs;
    if (!PyArg_ParseTuple(args, "OO", &capsule, &inputs))
        return NULL;
    ptfkit_qrf_model *model = (ptfkit_qrf_model *)PyCapsule_GetPointer(capsule, "ptfkit.QrfModel");
    if (!model)
        return NULL;
    double x[PTFKIT_QRF_MAX_INPUTS], mean[PTFKIT_QRF_MAX_MEANS],
        quantiles[PTFKIT_QRF_MAX_QUANTILES];
    size_t nq = model->default_count;
    if (!ptfkit_python_inputs(module, inputs, x, model->inputs))
        return NULL;
    size_t nm = model->means, nc = model->components;
    PyThreadState *thread_state = PyEval_SaveThread();
    ptfkit_model_status status = ptfkit_detail_qrf_predict(model, x, mean, quantiles);
    PyEval_RestoreThread(thread_state);
    if (status != PTFKIT_MODEL_OK)
        return ptfkit_python_failure(module);
    PyObject *means = PyTuple_New((Py_ssize_t)nm), *rows = PyTuple_New((Py_ssize_t)nc);
    if (!means || !rows) {
        Py_XDECREF(means);
        Py_XDECREF(rows);
        return NULL;
    }
    for (size_t i = 0; i < nm; ++i) {
        PyObject *v = PyFloat_FromDouble(mean[i]);
        if (!v) {
            Py_DECREF(means);
            Py_DECREF(rows);
            return NULL;
        }
        PyTuple_SET_ITEM(means, (Py_ssize_t)i, v);
    }
    for (size_t i = 0; i < nc; ++i) {
        PyObject *row = PyTuple_New((Py_ssize_t)nq);
        if (!row) {
            Py_DECREF(means);
            Py_DECREF(rows);
            return NULL;
        }
        for (size_t j = 0; j < nq; ++j) {
            PyObject *v = PyFloat_FromDouble(quantiles[i * nq + j]);
            if (!v) {
                Py_DECREF(row);
                Py_DECREF(means);
                Py_DECREF(rows);
                return NULL;
            }
            PyTuple_SET_ITEM(row, (Py_ssize_t)j, v);
        }
        PyTuple_SET_ITEM(rows, (Py_ssize_t)i, row);
    }
    PyObject *result = PyTuple_Pack(2, means, rows);
    Py_DECREF(means);
    Py_DECREF(rows);
    return result;
}

/* Broadcasting and dtype conversion happen in Python; iteration stays native. */
static PyObject *ptfkit_python_qrf_batch(PyObject *module, PyObject *args) {
    PyObject *capsule, *inputs, *outputs;
    if (!PyArg_ParseTuple(args, "OOO", &capsule, &inputs, &outputs))
        return NULL;
    ptfkit_qrf_model *model = (ptfkit_qrf_model *)PyCapsule_GetPointer(capsule, "ptfkit.QrfModel");
    if (!model)
        return NULL;
    size_t nq = model->default_count;
    PyObject *in = PySequence_Fast(inputs, "inputs must be a sequence");
    if (!in)
        return NULL;
    PyObject *out = PySequence_Fast(outputs, "outputs must be a sequence");
    if (!out) {
        Py_DECREF(in);
        return NULL;
    }
    Py_ssize_t count = (Py_ssize_t)model->inputs;
    Py_ssize_t size = (Py_ssize_t)(model->means + model->components * nq);
    Py_buffer buffers[PTFKIT_QRF_MAX_BUFFERS] = {{0}};
    Py_ssize_t acquired = 0, total = 1;
    ptfkit_model_status status = PTFKIT_MODEL_INPUT;
    if (PySequence_Fast_GET_SIZE(in) != count || PySequence_Fast_GET_SIZE(out) != size)
        goto cleanup;
    for (Py_ssize_t i = 0; i < count + size; ++i) {
        PyObject *array =
            i < count ? PySequence_Fast_GET_ITEM(in, i) : PySequence_Fast_GET_ITEM(out, i - count);
        if (PyObject_GetBuffer(array, &buffers[i],
                               PyBUF_STRIDES | PyBUF_FORMAT | (i < count ? 0 : PyBUF_WRITABLE)) < 0)
            goto cleanup;
        ++acquired;
        if (buffers[i].itemsize != sizeof(double) || !buffers[i].format ||
            strcmp(buffers[i].format, "d") || buffers[i].suboffsets ||
            buffers[i].ndim != buffers[0].ndim)
            goto cleanup;
        for (int d = 0; d < buffers[0].ndim; ++d)
            if (buffers[i].shape[d] != buffers[0].shape[d])
                goto cleanup;
    }
    for (int d = 0; d < buffers[0].ndim; ++d) {
        Py_ssize_t length = buffers[0].shape[d];
        if (length && total > PY_SSIZE_T_MAX / length)
            goto cleanup;
        total *= length;
    }
    status = PTFKIT_MODEL_OK;
    PyThreadState *thread_state = PyEval_SaveThread();
    for (Py_ssize_t sample = 0; sample < total; ++sample) {
        double x[PTFKIT_QRF_MAX_INPUTS], mean[PTFKIT_QRF_MAX_MEANS],
            quantiles[PTFKIT_QRF_MAX_QUANTILES];
        char *addresses[PTFKIT_QRF_MAX_BUFFERS];
        for (Py_ssize_t i = 0; i < acquired; ++i) {
            addresses[i] = (char *)buffers[i].buf;
            Py_ssize_t remainder = sample;
            for (int d = buffers[i].ndim - 1; d >= 0; --d) {
                addresses[i] += (remainder % buffers[i].shape[d]) * buffers[i].strides[d];
                remainder /= buffers[i].shape[d];
            }
            if (i < count)
                memcpy(&x[i], addresses[i], sizeof(double));
        }
        status = ptfkit_detail_qrf_predict(model, x, mean, quantiles);
        if (status != PTFKIT_MODEL_OK)
            break;
        for (Py_ssize_t i = 0; i < size; ++i) {
            double value = (size_t)i < model->means ? mean[i] : quantiles[i - model->means];
            memcpy(addresses[count + i], &value, sizeof(value));
        }
    }
    PyEval_RestoreThread(thread_state);
cleanup:
    for (Py_ssize_t i = 0; i < acquired; ++i)
        PyBuffer_Release(&buffers[i]);
    Py_DECREF(in);
    Py_DECREF(out);
    if (PyErr_Occurred())
        return NULL;
    if (status != PTFKIT_MODEL_OK)
        return ptfkit_python_failure(module);
    Py_RETURN_NONE;
}

static void ptfkit_python_qrf_source_free(PyObject *capsule) {
    ptfkit_detail_qrf_source_free(PyCapsule_GetPointer(capsule, "ptfkit.QrfSource"));
}

static PyObject *ptfkit_python_qrf_source(PyObject *module, PyObject *args) {
    PyObject *directory;
    const char *collection;
    if (!PyArg_ParseTuple(args, "O&s", PyUnicode_FSConverter, &directory, &collection)) {
        return NULL;
    }

    ptfkit_qrf_source *source;
    ptfkit_model_status status =
        ptfkit_detail_qrf_source_open(PyBytes_AS_STRING(directory), collection, &source);
    Py_DECREF(directory);
    if (status == PTFKIT_MODEL_MEMORY) {
        return PyErr_NoMemory();
    }
    if (status != PTFKIT_MODEL_OK) {
        return ptfkit_python_failure(module);
    }

    PyObject *capsule = PyCapsule_New(source, "ptfkit.QrfSource", ptfkit_python_qrf_source_free);
    if (!capsule) {
        ptfkit_detail_qrf_source_free(source);
    }

    return capsule;
}

static PyObject *ptfkit_python_qrf_error(PyObject *module, const ptfkit_qrf_source *source,
                                         ptfkit_model_status status,
                                         const ptfkit_qrf_error *error) {
    if (status == PTFKIT_MODEL_MEMORY) {
        return PyErr_NoMemory();
    }
    if (error->file && !error->predictor) {
        PyErr_Format(PyExc_OSError, "%s %s/%s", error->message, source->directory, error->file);
        return NULL;
    }

    PyObject *type = PyObject_GetAttrString(module, "ModelInputError");
    if (type) {
        if (error->predictor) {
            PyErr_Format(type, "%s: %s %s", error->model, error->message, error->predictor);
        } else {
            PyErr_SetString(type, error->message);
        }
        Py_DECREF(type);
    }
    return NULL;
}

static PyObject *ptfkit_python_qrf_select(PyObject *module, PyObject *args) {
    PyObject *capsule;
    const char *name;
    Py_ssize_t requested;
    unsigned long long available;
    if (!PyArg_ParseTuple(args, "OsnK", &capsule, &name, &requested, &available)) {
        return NULL;
    }

    ptfkit_qrf_source *source = PyCapsule_GetPointer(capsule, "ptfkit.QrfSource");
    if (!source) {
        return NULL;
    }
    const ptfkit_qrf_target *target = ptfkit_detail_qrf_target(source, name);
    if (!target || requested < 0) {
        return ptfkit_python_failure(module);
    }

    size_t choice = (size_t)requested;
    ptfkit_qrf_error error;
    ptfkit_model_status status =
        ptfkit_detail_qrf_resolve(source, target, &choice, available, &error);
    if (status != PTFKIT_MODEL_OK) {
        return ptfkit_python_qrf_error(module, source, status, &error);
    }

    const ptfkit_qrf_variant *variant = &target->variants[choice - 1];
    size_t count = source->collection->models[variant->forest].inputs;
    PyObject *indices = PyTuple_New((Py_ssize_t)count);
    if (!indices) {
        return NULL;
    }
    for (size_t i = 0; i < count; ++i) {
        PyObject *index = PyLong_FromSize_t(variant->predictors[i]);
        if (!index) {
            Py_DECREF(indices);
            return NULL;
        }
        PyTuple_SET_ITEM(indices, (Py_ssize_t)i, index);
    }

    return Py_BuildValue("nN", (Py_ssize_t)choice, indices);
}

typedef struct {
    ptfkit_qrf_prepared query;
    Py_buffer inputs[PTFKIT_QRF_MAX_INPUTS];
    size_t input_count;
    Py_ssize_t total;
} ptfkit_python_prepared;

static void ptfkit_python_prepared_free(ptfkit_python_prepared *prepared) {
    for (size_t i = 0; i < prepared->input_count; ++i) {
        PyBuffer_Release(&prepared->inputs[i]);
    }
    if (prepared->query.source) {
        ptfkit_detail_qrf_prepared_release(&prepared->query);
    }
    free(prepared);
}

static void ptfkit_python_prepared_capsule_free(PyObject *capsule) {
    ptfkit_python_prepared_free(PyCapsule_GetPointer(capsule, "ptfkit.QrfPrepared"));
}

/* Broadcast inputs arrive as float64 views with a common shape and arbitrary strides. */
static bool ptfkit_python_matching_buffer(const Py_buffer *buffer, const Py_buffer *first) {
    if (buffer->itemsize != sizeof(double) || !buffer->format || strcmp(buffer->format, "d") ||
        buffer->suboffsets || buffer->ndim != first->ndim) {
        return false;
    }
    for (int d = 0; d < buffer->ndim; ++d) {
        if (buffer->shape[d] != first->shape[d]) {
            return false;
        }
    }
    return true;
}

static char *ptfkit_python_buffer_address(const Py_buffer *buffer, Py_ssize_t sample) {
    char *address = buffer->buf;
    for (int d = buffer->ndim - 1; d >= 0; --d) {
        address += (sample % buffer->shape[d]) * buffer->strides[d];
        sample /= buffer->shape[d];
    }
    return address;
}

static size_t ptfkit_python_nan_predictor(const ptfkit_python_prepared *prepared) {
    for (size_t i = 0; i < prepared->input_count; ++i) {
        const Py_buffer *buffer = &prepared->inputs[i];
        for (Py_ssize_t row = 0; row < prepared->total; ++row) {
            double value;
            memcpy(&value, ptfkit_python_buffer_address(buffer, row), sizeof(value));
            if (isnan(value)) {
                return i;
            }
        }
    }

    return SIZE_MAX;
}

static PyObject *ptfkit_python_qrf_prepare(PyObject *module, PyObject *args) {
    PyObject *capsule, *values;
    const char *name;
    Py_ssize_t choice;
    int batch;
    if (!PyArg_ParseTuple(args, "OsnOp", &capsule, &name, &choice, &values, &batch)) {
        return NULL;
    }

    ptfkit_qrf_source *source = PyCapsule_GetPointer(capsule, "ptfkit.QrfSource");
    if (!source) {
        return NULL;
    }
    const ptfkit_qrf_target *target = ptfkit_detail_qrf_target(source, name);
    if (!target || choice <= 0 || (size_t)choice > target->count) {
        return ptfkit_python_failure(module);
    }

    const ptfkit_qrf_variant *variant = &target->variants[choice - 1];
    const ptfkit_qrf_model *forest = &source->collection->models[variant->forest];
    ptfkit_python_prepared *prepared = calloc(1, sizeof(*prepared));
    if (!prepared) {
        return PyErr_NoMemory();
    }
    PyObject *result = NULL;
    PyObject *sequence = PySequence_Fast(values, "predictors must be a sequence");
    if (!sequence) {
        goto cleanup;
    }
    if ((size_t)PySequence_Fast_GET_SIZE(sequence) != forest->inputs) {
        ptfkit_python_failure(module);
        goto cleanup;
    }

    prepared->query.batch = batch != 0;
    ptfkit_qrf_error error;
    size_t invalid = SIZE_MAX;
    if (batch) {
        for (size_t i = 0; i < forest->inputs; ++i) {
            PyObject *array = PySequence_Fast_GET_ITEM(sequence, (Py_ssize_t)i);
            Py_buffer *buffer = &prepared->inputs[i];
            if (PyObject_GetBuffer(array, buffer, PyBUF_STRIDES | PyBUF_FORMAT) < 0) {
                goto cleanup;
            }
            ++prepared->input_count;
            if (!ptfkit_python_matching_buffer(buffer, &prepared->inputs[0])) {
                ptfkit_python_failure(module);
                goto cleanup;
            }
        }

        prepared->total = prepared->inputs[0].len / (Py_ssize_t)sizeof(double);
        invalid = ptfkit_python_nan_predictor(prepared);
    } else {
        for (size_t i = 0; i < forest->inputs; ++i) {
            double value = PyFloat_AsDouble(PySequence_Fast_GET_ITEM(sequence, (Py_ssize_t)i));
            if (PyErr_Occurred()) {
                goto cleanup;
            }
            if (isnan(value)) {
                invalid = i;
                break;
            }
            prepared->query.scalar[i] = value;
        }
    }

    if (invalid != SIZE_MAX) {
        ptfkit_detail_qrf_error(PTFKIT_MODEL_INPUT, &error, "NaN predictor", forest,
                                source->collection->predictors[variant->predictors[invalid]]);
        ptfkit_python_qrf_error(module, source, PTFKIT_MODEL_INPUT, &error);
        goto cleanup;
    }

    ptfkit_model_status status =
        ptfkit_detail_qrf_bind(source, variant, (size_t)choice, &prepared->query, &error);
    if (status != PTFKIT_MODEL_OK) {
        ptfkit_python_qrf_error(module, source, status, &error);
        goto cleanup;
    }
    result = PyCapsule_New(prepared, "ptfkit.QrfPrepared", ptfkit_python_prepared_capsule_free);

cleanup:
    Py_XDECREF(sequence);
    if (!result) {
        ptfkit_python_prepared_free(prepared);
    }
    return result;
}

static size_t ptfkit_python_output_count(const ptfkit_qrf_model *model) {
    return model->means + model->components * model->default_count;
}

static PyObject *ptfkit_python_qrf_calc_scalar(PyObject *module, PyObject *capsule) {
    ptfkit_python_prepared *prepared = PyCapsule_GetPointer(capsule, "ptfkit.QrfPrepared");
    if (!prepared) {
        return NULL;
    }
    if (prepared->query.batch) {
        return ptfkit_python_failure(module);
    }

    double values[PTFKIT_QRF_MAX_MEANS + PTFKIT_QRF_MAX_QUANTILES];
    double samples[PTFKIT_QRF_MAX_TREES];
    PyThreadState *thread_state = PyEval_SaveThread();
    ptfkit_model_status status =
        ptfkit_detail_qrf_prepared_eval(&prepared->query, prepared->query.scalar, values, samples);
    PyEval_RestoreThread(thread_state);
    if (status != PTFKIT_MODEL_OK) {
        return ptfkit_python_failure(module);
    }

    size_t count = ptfkit_python_output_count(prepared->query.forest);
    PyObject *result = PyTuple_New((Py_ssize_t)count);
    if (!result) {
        return NULL;
    }
    for (size_t i = 0; i < count; ++i) {
        PyObject *value = PyFloat_FromDouble(values[i]);
        if (!value) {
            Py_DECREF(result);
            return NULL;
        }
        PyTuple_SET_ITEM(result, (Py_ssize_t)i, value);
    }
    return result;
}

static PyObject *ptfkit_python_qrf_calc_batch(PyObject *module, PyObject *args) {
    PyObject *capsule, *outputs;
    if (!PyArg_ParseTuple(args, "OO", &capsule, &outputs)) {
        return NULL;
    }

    ptfkit_python_prepared *prepared = PyCapsule_GetPointer(capsule, "ptfkit.QrfPrepared");
    if (!prepared) {
        return NULL;
    }
    const ptfkit_qrf_model *forest = prepared->query.forest;
    size_t count = ptfkit_python_output_count(forest);
    PyObject *sequence = PySequence_Fast(outputs, "outputs must be a sequence");
    if (!sequence) {
        return NULL;
    }

    size_t acquired = 0;
    Py_buffer buffers[PTFKIT_QRF_MAX_MEANS + PTFKIT_QRF_MAX_QUANTILES];
    const Py_buffer scalar = {.ndim = 0};
    const Py_buffer *shape = prepared->query.batch ? &prepared->inputs[0] : &scalar;
    ptfkit_model_status status = PTFKIT_MODEL_INPUT;
    if ((size_t)PySequence_Fast_GET_SIZE(sequence) != count) {
        goto cleanup;
    }
    for (size_t i = 0; i < count; ++i) {
        PyObject *array = PySequence_Fast_GET_ITEM(sequence, (Py_ssize_t)i);
        if (PyObject_GetBuffer(array, &buffers[i], PyBUF_STRIDES | PyBUF_FORMAT | PyBUF_WRITABLE) <
            0) {
            goto cleanup;
        }
        ++acquired;
        if (!ptfkit_python_matching_buffer(&buffers[i], shape)) {
            goto cleanup;
        }
    }

    double inputs[PTFKIT_QRF_MAX_INPUTS];
    double values[PTFKIT_QRF_MAX_MEANS + PTFKIT_QRF_MAX_QUANTILES];
    double samples[PTFKIT_QRF_MAX_TREES];
    const double *row = prepared->query.batch ? inputs : prepared->query.scalar;
    Py_ssize_t total = prepared->query.batch ? prepared->total : 1;
    status = PTFKIT_MODEL_OK;
    PyThreadState *thread_state = PyEval_SaveThread();
    for (Py_ssize_t sample = 0; sample < total; ++sample) {
        for (size_t i = 0; i < prepared->input_count; ++i) {
            memcpy(&inputs[i], ptfkit_python_buffer_address(&prepared->inputs[i], sample),
                   sizeof(double));
        }
        status = ptfkit_detail_qrf_prepared_eval(&prepared->query, row, values, samples);
        if (status != PTFKIT_MODEL_OK) {
            break;
        }
        for (size_t i = 0; i < count; ++i) {
            memcpy(ptfkit_python_buffer_address(&buffers[i], sample), &values[i], sizeof(double));
        }
    }
    PyEval_RestoreThread(thread_state);

cleanup:
    for (size_t i = 0; i < acquired; ++i) {
        PyBuffer_Release(&buffers[i]);
    }
    Py_DECREF(sequence);
    if (PyErr_Occurred()) {
        return NULL;
    }
    if (status != PTFKIT_MODEL_OK) {
        return ptfkit_python_failure(module);
    }
    Py_RETURN_NONE;
}

static PyMethodDef ptfkit_model_methods[] = {
    {"qrf_from_dir", ptfkit_python_qrf_from_dir, METH_VARARGS, NULL},
    {"qrf_predict", ptfkit_python_qrf_predict, METH_VARARGS, NULL},
    {"qrf_batch", ptfkit_python_qrf_batch, METH_VARARGS, NULL},
    {"qrf_source", ptfkit_python_qrf_source, METH_VARARGS, NULL},
    {"qrf_select", ptfkit_python_qrf_select, METH_VARARGS, NULL},
    {"qrf_prepare", ptfkit_python_qrf_prepare, METH_VARARGS, NULL},
    {"qrf_calc_scalar", ptfkit_python_qrf_calc_scalar, METH_O, NULL},
    {"qrf_calc_batch", ptfkit_python_qrf_calc_batch, METH_VARARGS, NULL},

    {NULL, NULL, 0, NULL}};

static struct PyModuleDef ptfkit_models_module = {
    PyModuleDef_HEAD_INIT, "_models", NULL, -1, ptfkit_model_methods, NULL, NULL, NULL, NULL};

PyMODINIT_FUNC PyInit__models(void) {
    PyObject *module = PyModule_Create(&ptfkit_models_module);
    if (!module)
        return NULL;
    PyObject *error = PyErr_NewException("ptfkit.models.ModelInputError", PyExc_ValueError, NULL);
    if (!error || PyModule_AddObject(module, "ModelInputError", error) < 0) {
        Py_XDECREF(error);
        Py_DECREF(module);
        return NULL;
    }
    return module;
}
