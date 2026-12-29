/* CPython C-extension wrapping VioletOS 3D GPU C-ABI v1 (/dev/violet/gpu).
 *
 * Accepts any Python buffer-protocol object (bytes, bytearray, memoryview,
 * array('f'), array('H'), etc.) without copying on upload or pass submit,
 * and releases the GIL across ioctl calls.
 */
#define PY_SSIZE_T_CLEAN
#include <Python.h>
#include <errno.h>
#include <stdint.h>
#include <string.h>
#include "violet_gpu.h"

static PyObject *py_open(PyObject *self, PyObject *args) {
    (void)self;
    (void)args;
    int fd;
    Py_BEGIN_ALLOW_THREADS
    fd = violet_gpu_open();
    Py_END_ALLOW_THREADS
    if (fd < 0) {
        return PyErr_SetFromErrnoWithFilename(PyExc_OSError, VIOLET_GPU_DEVICE_PATH);
    }
    return PyLong_FromLong(fd);
}

static PyObject *py_close(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    if (!PyArg_ParseTuple(args, "i:close", &fd)) return NULL;
    Py_BEGIN_ALLOW_THREADS
    close(fd);
    Py_END_ALLOW_THREADS
    Py_RETURN_NONE;
}

static PyObject *py_get_caps(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    if (!PyArg_ParseTuple(args, "i:get_caps", &fd)) return NULL;
    struct violet_gpu_caps caps;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_get_caps(fd, &caps);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    return Py_BuildValue(
        "{s:I,s:I,s:I,s:I,s:I,s:I,s:I}",
        "abi_ver", caps.abi_ver,
        "chip_id", caps.chip_id,
        "max_tex_dim", caps.max_tex_dim,
        "max_buf_bytes", caps.max_buf_bytes,
        "pool_total_bytes", caps.pool_total_bytes,
        "max_draws_per_pass", caps.max_draws_per_pass,
        "features", caps.features
    );
}

static PyObject *py_create_buf(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int size, usage = VIOLET_GPU_BUF_VERTEX;
    if (!PyArg_ParseTuple(args, "iI|I:create_buf", &fd, &size, &usage)) return NULL;
    uint32_t handle = 0;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_create_buf(fd, size, usage, &handle);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    return PyLong_FromUnsignedLong(handle);
}

static PyObject *py_upload_buf(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int handle, dst_off;
    Py_buffer view;
    if (!PyArg_ParseTuple(args, "iIIy*:upload_buf", &fd, &handle, &dst_off, &view)) return NULL;
    if (view.len < 0 || (uint64_t)view.len > VIOLET_GPU_MAX_BUF_BYTES) {
        PyBuffer_Release(&view);
        PyErr_SetString(PyExc_ValueError, "buffer upload exceeds max buffer size");
        return NULL;
    }
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_upload_buf(fd, handle, dst_off, view.buf, (uint32_t)view.len);
    Py_END_ALLOW_THREADS
    PyBuffer_Release(&view);
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    Py_RETURN_NONE;
}

static PyObject *py_create_tex(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int w, h, flags = 0;
    if (!PyArg_ParseTuple(args, "iII|I:create_tex", &fd, &w, &h, &flags)) return NULL;
    uint32_t handle = 0, pitch = 0;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_create_tex(fd, w, h, flags, &handle, &pitch);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    return Py_BuildValue("(II)", handle, pitch);
}

static PyObject *py_upload_tex(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int handle, y, rows, src_stride;
    Py_buffer view;
    if (!PyArg_ParseTuple(args, "iIIIIy*:upload_tex", &fd, &handle, &y, &rows, &src_stride, &view)) return NULL;
    if (!src_stride || (uint64_t)rows * (uint64_t)src_stride > (uint64_t)view.len) {
        PyBuffer_Release(&view);
        PyErr_SetString(PyExc_ValueError, "texture upload needs a positive stride and rows * src_stride bytes");
        return NULL;
    }
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_upload_tex(fd, handle, y, rows, src_stride, view.buf);
    Py_END_ALLOW_THREADS
    PyBuffer_Release(&view);
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    Py_RETURN_NONE;
}

static PyObject *py_create_target(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int w, h, flags = VIOLET_GPU_TARGET_HAS_DEPTH;
    if (!PyArg_ParseTuple(args, "iII|I:create_target", &fd, &w, &h, &flags)) return NULL;
    uint32_t handle = 0;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_create_target(fd, w, h, flags, &handle);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    return PyLong_FromUnsignedLong(handle);
}

static PyObject *py_submit_pass(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int target;
    Py_buffer view;
    if (!PyArg_ParseTuple(args, "iIy*:submit_pass", &fd, &target, &view)) return NULL;
    if (view.len <= 0 || (uint64_t)view.len > VIOLET_GPU_MAX_PASS_STREAM) {
        PyBuffer_Release(&view);
        PyErr_SetString(PyExc_ValueError, "invalid pass stream length");
        return NULL;
    }
    uint32_t fence = 0, gpu_us = 0;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_submit_pass(fd, target, view.buf, (uint32_t)view.len, &fence, &gpu_us);
    Py_END_ALLOW_THREADS
    PyBuffer_Release(&view);
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    return Py_BuildValue("(II)", fence, gpu_us);
}

static PyObject *py_present(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int target, y = 0, h = 0;
    if (!PyArg_ParseTuple(args, "iI|II:present", &fd, &target, &y, &h)) return NULL;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_present(fd, target, y, h);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    Py_RETURN_NONE;
}

static PyObject *py_destroy(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    unsigned int handle;
    if (!PyArg_ParseTuple(args, "iI:destroy", &fd, &handle)) return NULL;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_destroy(fd, handle);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    Py_RETURN_NONE;
}

static PyObject *py_get_stats(PyObject *self, PyObject *args) {
    (void)self;
    int fd;
    if (!PyArg_ParseTuple(args, "i:get_stats", &fd)) return NULL;
    struct violet_gpu_stats st;
    int rc;
    Py_BEGIN_ALLOW_THREADS
    rc = violet_gpu_get_stats(fd, &st);
    Py_END_ALLOW_THREADS
    if (rc != 0) return PyErr_SetFromErrno(PyExc_OSError);
    return Py_BuildValue(
        "{s:K,s:K,s:I,s:I,s:I,s:I,s:I,s:I}",
        "passes", (unsigned long long)st.passes,
        "draws", (unsigned long long)st.draws,
        "resets", st.resets,
        "faults", st.faults,
        "last_us", st.last_us,
        "max_us", st.max_us,
        "pool_used", st.pool_used,
        "pool_total", st.pool_total
    );
}

static PyMethodDef methods[] = {
    {"open", py_open, METH_NOARGS, "Open /dev/violet/gpu and return fd."},
    {"close", py_close, METH_VARARGS, "Close /dev/violet/gpu fd."},
    {"get_caps", py_get_caps, METH_VARARGS, "Query GPU capabilities."},
    {"create_buf", py_create_buf, METH_VARARGS, "Allocate a GPU vertex/index buffer."},
    {"upload_buf", py_upload_buf, METH_VARARGS, "Upload bytes into a GPU buffer."},
    {"create_tex", py_create_tex, METH_VARARGS, "Allocate an RGBA8888 2D texture."},
    {"upload_tex", py_upload_tex, METH_VARARGS, "Upload RGBA8888 rows into a texture."},
    {"create_target", py_create_target, METH_VARARGS, "Allocate a render target."},
    {"submit_pass", py_submit_pass, METH_VARARGS, "Submit a V3D1 pass command stream."},
    {"present", py_present, METH_VARARGS, "Zero-copy present a target to scanout."},
    {"destroy", py_destroy, METH_VARARGS, "Destroy a GPU resource handle."},
    {"get_stats", py_get_stats, METH_VARARGS, "Read GPU pass/draw/reset/pool stats."},
    {NULL, NULL, 0, NULL}
};

static struct PyModuleDef module = {
    .m_base = PyModuleDef_HEAD_INIT,
    .m_name = "_violet_gpu",
    .m_doc = "Hardware 3D GPU bindings for VioletOS (/dev/violet/gpu).",
    .m_size = -1,
    .m_methods = methods,
};

PyMODINIT_FUNC PyInit__violet_gpu(void) {
    return PyModule_Create(&module);
}
