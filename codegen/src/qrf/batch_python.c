/* Broadcasting and dtype conversion happen in Python; iteration stays native. */
static PyObject *ptfkit_python_euptf2_batch(PyObject *module, PyObject *args) {
    PyObject *capsule, *inputs, *outputs;
    if (!PyArg_ParseTuple(args, "OOO", &capsule, &inputs, &outputs))
        return NULL;
    ptfkit_euptf2_model *model =
        (ptfkit_euptf2_model *)PyCapsule_GetPointer(capsule, "ptfkit.Euptf2Model");
    if (!model)
        return NULL;
    size_t nq=model->default_count;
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
    if (PySequence_Fast_GET_SIZE(in) != count ||
        PySequence_Fast_GET_SIZE(out) != size)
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
        double x[PTFKIT_QRF_MAX_INPUTS], mean[PTFKIT_QRF_MAX_MEANS], quantiles[PTFKIT_QRF_MAX_QUANTILES];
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
