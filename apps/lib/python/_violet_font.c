/* Letters for violet.py, drawn from the fonts in violet_font.bin (apps/lib/violet/src/python_font.rs). */
#define PY_SSIZE_T_CLEAN
#include <Python.h>
#include <stdbool.h>
#include <stdint.h>

extern bool violet_font_draw(bool bold, const unsigned char *file, size_t file_len, uint16_t size, uint32_t letter,
                             unsigned char *out, size_t len);

static PyObject *draw(PyObject *self, PyObject *args) {
    (void)self;
    int bold;
    Py_buffer file;
    unsigned short size;
    unsigned int letter;
    Py_ssize_t len;
    /* No letter in the table is larger than 255 by 255. */
    if (!PyArg_ParseTuple(args, "py*HIn:draw", &bold, &file, &size, &letter, &len)) return NULL;
    PyObject *out = NULL;
    if (len < 1 || len > 255 * 255 || size < 1 || size > 255) {
        PyErr_SetString(PyExc_ValueError, "letter out of range");
    } else if ((out = PyBytes_FromStringAndSize(NULL, len)) &&
               !violet_font_draw(bold, file.buf, (size_t)file.len, size, letter,
                                 (unsigned char *)PyBytes_AS_STRING(out), (size_t)len)) {
        Py_SETREF(out, Py_NewRef(Py_None));
    }
    PyBuffer_Release(&file);
    return out;
}

static PyMethodDef methods[] = {
    {"draw", draw, METH_VARARGS, "A letter's coverage, a byte a pixel, or None."},
    {NULL, NULL, 0, NULL}
};
static struct PyModuleDef module = {PyModuleDef_HEAD_INIT, "_violet_font", NULL, -1, methods};
PyMODINIT_FUNC PyInit__violet_font(void) { return PyModule_Create(&module); }
