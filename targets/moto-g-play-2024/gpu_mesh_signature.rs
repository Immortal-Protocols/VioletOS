//! Compiler trust gate shared by the restricted mesh install path and host tests.
//! The public key is supplied by the firmware build, never by an application.
extern "C" {
    fn package_sha256(data: *const u8, len: usize, digest: *mut u8);
    fn package_p256_verify(key: *const u8, digest: *const u8, signature: *const u8) -> i32;
}
pub fn verified<'a>(data: &'a [u8], public: &[u8;65]) -> Option<&'a [u8]> {
    if !(144..=256*1024).contains(&data.len()) { return None; }
    let (payload,signature)=data.split_at(data.len()-64);
    let mut digest=[0;32];
    unsafe {
        package_sha256(payload.as_ptr(),payload.len(),digest.as_mut_ptr());
        if package_p256_verify(public.as_ptr(),digest.as_ptr(),signature.as_ptr())!=1 {return None;}
    }
    Some(payload)
}
