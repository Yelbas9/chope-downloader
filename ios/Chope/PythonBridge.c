// Démarrage de Python et appel de chope_ios.call, depuis Swift.

#include <Python/Python.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "PythonBridge.h"

static PyObject *call_fn = NULL;

/// Texte de l'exception Python en cours (à libérer).
static char *python_error(const char *what) {
    PyObject *exc = PyErr_GetRaisedException();
    PyObject *text = exc ? PyObject_Str(exc) : NULL;
    const char *msg = text ? PyUnicode_AsUTF8(text) : NULL;
    char *out = NULL;
    if (asprintf(&out, "%s : %s", what, msg ? msg : "erreur inconnue") < 0) {
        out = strdup(what);
    }
    Py_XDECREF(text);
    Py_XDECREF(exc);
    return out;
}

char *chope_python_start(const char *home, const char *app_dir, const char *packages_dir) {
    PyPreConfig preconfig;
    PyPreConfig_InitIsolatedConfig(&preconfig);
    preconfig.utf8_mode = 1;
    PyStatus status = Py_PreInitialize(&preconfig);
    if (PyStatus_Exception(status)) {
        return strdup(status.err_msg ? status.err_msg : "Py_PreInitialize");
    }

    PyConfig config;
    PyConfig_InitIsolatedConfig(&config);
    config.use_system_logger = 1;   // print() et les erreurs vont dans le journal du système
    config.buffered_stdio = 0;
    config.write_bytecode = 0;      // le paquet de l'app est en lecture seule
    config.install_signal_handlers = 0;
    status = PyConfig_SetBytesString(&config, &config.home, home);
    if (!PyStatus_Exception(status)) {
        status = Py_InitializeFromConfig(&config);
    }
    PyConfig_Clear(&config);
    if (PyStatus_Exception(status)) {
        return strdup(status.err_msg ? status.err_msg : "Py_InitializeFromConfig");
    }

    PyObject *sys_path = PySys_GetObject("path");  // référence empruntée
    PyObject *packages = PyUnicode_FromString(packages_dir);
    PyObject *app = PyUnicode_FromString(app_dir);
    PyList_Insert(sys_path, 0, packages);
    PyList_Insert(sys_path, 0, app);
    Py_DECREF(packages);
    Py_DECREF(app);

    PyObject *module = PyImport_ImportModule("chope_ios");
    if (!module) {
        return python_error("import chope_ios");
    }
    call_fn = PyObject_GetAttrString(module, "call");
    Py_DECREF(module);
    if (!call_fn) {
        return python_error("chope_ios.call");
    }

    // Rend le verrou global : les fils Python (téléchargements) et les appels
    // suivants le reprennent chacun à leur tour.
    PyEval_SaveThread();
    return NULL;
}

char *chope_python_call(const char *request) {
    if (!call_fn) {
        return strdup("{\"ok\":false,\"error\":\"Python n'est pas démarré\"}");
    }
    PyGILState_STATE gil = PyGILState_Ensure();
    char *out = NULL;
    PyObject *result = PyObject_CallFunction(call_fn, "s", request);
    if (result) {
        const char *text = PyUnicode_AsUTF8(result);
        out = strdup(text ? text : "{}");
        Py_DECREF(result);
    } else {
        char *err = python_error("chope_ios.call");
        fprintf(stderr, "%s\n", err);
        free(err);
        out = strdup("{\"ok\":false,\"error\":\"python\"}");
    }
    PyGILState_Release(gil);
    return out;
}
