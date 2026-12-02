//! Synchronous bridge for the statically linked CPython extension. Both the
//! request and its socket belong to the calling app, including its permissions.
use std::ffi::{c_char, CStr};
use std::io;
use std::slice;

#[repr(C)]
pub struct Reply {
    data: *mut u8,
    len: usize,
    status: u16,
}

fn request(
    method: &str,
    url: &str,
    content_type: &str,
    body: &[u8],
) -> io::Result<crate::http::Response> {
    if !matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD")
        || !url.is_ascii()
        || url.bytes().any(|c| c <= b' ' || c == 127)
        || !content_type.is_ascii()
        || content_type.bytes().any(|c| c < b' ' || c == 127)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid HTTP method, URL or content type",
        ));
    }
    crate::http::request(method, url, &[("Content-Type", content_type)], body)
}

// CPython supplies UTF-8 C strings and holds immutable body bytes until return.
#[no_mangle]
pub unsafe extern "C" fn violet_https_request(
    method: *const c_char,
    url: *const c_char,
    content_type: *const c_char,
    data: *const u8,
    len: usize,
) -> Reply {
    let string = |s| CStr::from_ptr(s).to_str().map_err(io::Error::other);
    let call = || {
        let body = slice::from_raw_parts(data, len);
        request(string(method)?, string(url)?, string(content_type)?, body)
    };
    let result = call();
    let (status, bytes) = match result {
        Ok(response) => (response.status, response.body),
        Err(error) => (0, error.to_string().into_bytes()),
    };
    let len = bytes.len();
    let data = Box::into_raw(bytes.into_boxed_slice()).cast();
    Reply { len, data, status }
}

#[no_mangle]
pub unsafe extern "C" fn violet_https_free(reply: Reply) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
        reply.data, reply.len,
    )));
}
