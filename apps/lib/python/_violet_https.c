#define PY_SSIZE_T_CLEAN
#include <Python.h>
#include <stdint.h>

typedef struct {
    unsigned char *data;
    size_t len;
    uint16_t status;
} Reply;

extern Reply violet_https_request(const char *, const char *, const char *, const unsigned char *, size_t);
extern void violet_https_free(Reply);

static PyObject *request(PyObject *module, PyObject *args) {
    const char *method, *url, *type;
    PyObject *body;
    if (!PyArg_ParseTuple(args, "sssO!:request", &method, &url, &type, &PyBytes_Type, &body))
        return NULL;
    const unsigned char *data = (const unsigned char *)PyBytes_AS_STRING(body);
    size_t len = (size_t)PyBytes_GET_SIZE(body);
    Reply reply;
    Py_BEGIN_ALLOW_THREADS
    reply = violet_https_request(method, url, type, data, len);
    Py_END_ALLOW_THREADS
    PyObject *result = NULL;
    if (reply.status) {
        result = Py_BuildValue("(iy#)", (int)reply.status, reply.data, (Py_ssize_t)reply.len);
    } else {
        PyObject *message = PyUnicode_DecodeUTF8((char *)reply.data, reply.len, "replace");
        if (message) {
            PyErr_SetObject(PyExc_OSError, message);
            Py_DECREF(message);
        }
    }
    violet_https_free(reply);
    return result;
}

static PyMethodDef methods[] = {
    {"request", request, METH_VARARGS, "Send a verified HTTPS request."},
    {NULL, NULL, 0, NULL}
};
static struct PyModuleDef module = {PyModuleDef_HEAD_INIT, "_violet_https", NULL, -1, methods};
PyMODINIT_FUNC PyInit__violet_https(void) { return PyModule_Create(&module); }
