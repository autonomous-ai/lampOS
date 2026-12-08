/* Diagnostic only: split a Darwin nanosleep from CPython GIL reacquisition.
 * No scheduling policy changes, helper threads, I/O, retries or sample replay.
 * Build with the exact hosted interpreter; local timing is not hosted evidence.
 */
#define PY_SSIZE_T_CLEAN
#include <Python.h>
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <sys/qos.h>
#include <time.h>

static double mono(void) {
    return (double)clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW) / 1e9;
}

static double cpu(clockid_t clock) {
    struct timespec stamp;
    if (clock_gettime(clock, &stamp) != 0) return -1.0;
    return (double)stamp.tv_sec + (double)stamp.tv_nsec / 1e9;
}

static PyObject *measure(PyObject *self, PyObject *args) {
    (void)self;
    double seconds;
    if (!PyArg_ParseTuple(args, "d", &seconds)) return NULL;
    if (!isfinite(seconds) || seconds <= 0.0 || seconds > 0.101) {
        PyErr_SetString(PyExc_ValueError, "expected a positive fixture wait <= 101 ms");
        return NULL;
    }
    uint64_t ns = (uint64_t)ceil(seconds * 1e9);
    struct timespec request = {(time_t)(ns / 1000000000), (long)(ns % 1000000000)};
    unsigned int requested_qos = (unsigned int)qos_class_self();
    double process_before = cpu(CLOCK_PROCESS_CPUTIME_ID);
    double thread_before = cpu(CLOCK_THREAD_CPUTIME_ID);
    double entered = mono();
    PyThreadState *state = PyEval_SaveThread();
    double native_start = mono();
    int result = nanosleep(&request, NULL);
    int saved_errno = errno;
    double native_return = mono();
    PyEval_RestoreThread(state);
    double gil_restored = mono();
    double thread_after = cpu(CLOCK_THREAD_CPUTIME_ID);
    double process_after = cpu(CLOCK_PROCESS_CPUTIME_ID);
    /* A signal/error makes the diagnostic fail; never retry a measurement. */
    if (PyErr_CheckSignals() < 0) return NULL;
    if (result != 0) {
        errno = saved_errno;
        return PyErr_SetFromErrno(PyExc_OSError);
    }
    return Py_BuildValue("{s:d,s:d,s:d,s:d,s:d,s:d,s:I}",
        "requested_s", seconds,
        "release_to_native_s", native_start - entered,
        "native_overshoot_s", native_return - native_start - seconds,
        "restore_gil_s", gil_restored - native_return,
        "thread_cpu_s", thread_before < 0 || thread_after < 0 ? -1.0 : thread_after - thread_before,
        "process_cpu_s", process_before < 0 || process_after < 0 ? -1.0 : process_after - process_before,
        "qos_requested", requested_qos);
}

static PyMethodDef methods[] = {
    {"measure", measure, METH_VARARGS, "One measured nanosleep; returns timing deltas."},
    {NULL, NULL, 0, NULL}
};
static struct PyModuleDef module = {
    PyModuleDef_HEAD_INIT, "_host_wait_probe", NULL, -1, methods,
    NULL, NULL, NULL, NULL
};
PyMODINIT_FUNC PyInit__host_wait_probe(void) { return PyModule_Create(&module); }
