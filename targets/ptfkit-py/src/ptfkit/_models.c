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
static PyObject *ptfkit_python_euptf2_builtin(PyObject *module, PyObject *args) {
    const char *name;
    if (!PyArg_ParseTuple(args, "s", &name))
        return NULL;
    const ptfkit_euptf2_model *model = ptfkit_euptf2_builtin(name);
    if (!model)
        return ptfkit_python_failure(module);
    return PyCapsule_New((void *)model, "ptfkit.Euptf2Model", NULL);
}
static PyObject *ptfkit_python_euptf2_predict(PyObject *module, PyObject *args) {
    PyObject *capsule, *inputs;
    if (!PyArg_ParseTuple(args, "OO", &capsule, &inputs))
        return NULL;
    ptfkit_euptf2_model *model =
        (ptfkit_euptf2_model *)PyCapsule_GetPointer(capsule, "ptfkit.Euptf2Model");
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
static PyObject *ptfkit_python_euptf2_batch(PyObject *module, PyObject *args) {
    PyObject *capsule, *inputs, *outputs;
    if (!PyArg_ParseTuple(args, "OOO", &capsule, &inputs, &outputs))
        return NULL;
    ptfkit_euptf2_model *model =
        (ptfkit_euptf2_model *)PyCapsule_GetPointer(capsule, "ptfkit.Euptf2Model");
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

static PyMethodDef ptfkit_model_methods[] = {

    {"euptf2_builtin", ptfkit_python_euptf2_builtin, METH_VARARGS, NULL},
    {"euptf2_predict", ptfkit_python_euptf2_predict, METH_VARARGS, NULL},
    {"euptf2_batch", ptfkit_python_euptf2_batch, METH_VARARGS, NULL},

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
