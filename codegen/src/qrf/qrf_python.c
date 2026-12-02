static PyObject *ptfkit_python_euptf2_builtin(PyObject *module,PyObject *args){
 const char *name;
 if(!PyArg_ParseTuple(args,"s",&name))return NULL;
 const ptfkit_euptf2_model *model=ptfkit_euptf2_builtin(name);
 if(!model)return ptfkit_python_failure(module,PTFKIT_MODEL_INPUT);
 return PyCapsule_New((void*)model,"ptfkit.Euptf2Model",NULL);
}
static PyObject *ptfkit_python_euptf2_predict(PyObject *module, PyObject *args) {
    PyObject *capsule, *inputs, *probabilities;
    if (!PyArg_ParseTuple(args, "OOO", &capsule, &inputs, &probabilities))
        return NULL;
    ptfkit_euptf2_model *model =
        (ptfkit_euptf2_model *)PyCapsule_GetPointer(capsule, "ptfkit.Euptf2Model");
    if (!model)
        return NULL;
    double x[64], p[64], mean[7], quantiles[384];
    size_t nin, nq;
    if (!ptfkit_python_inputs(inputs, x, &nin) || !ptfkit_python_inputs(probabilities, p, &nq))
        return NULL;
    size_t nm = model->means, nc = model->components;
    PyThreadState *thread_state = PyEval_SaveThread();
    ptfkit_model_status status =
        ptfkit_detail_qrf_predict(model, x, nin, p, nq, mean, nm, quantiles, nc * nq);
    PyEval_RestoreThread(thread_state);
    if (status != PTFKIT_MODEL_OK)
        return ptfkit_python_failure(module, status);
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
