//! Both native clients use the same JSON protocol and transaction implementation.
use std::ffi::{CStr, CString, c_char};
use std::path::Path;

fn response(root: &str, request: &str) -> String {
    std::panic::catch_unwind(|| wikit_client::dispatch(Path::new(root), request))
        .unwrap_or_else(|_| Err("Dictionary service failed".into()))
        .unwrap_or_else(|message| serde_json::json!({"error": message}).to_string())
}

/// # Safety
/// Both arguments must be valid NUL-terminated UTF-8 strings for this call.
/// The returned allocation must be released once with wikit_string_free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wikit_request(root: *const c_char, request: *const c_char) -> *mut c_char {
    if root.is_null() || request.is_null() {
        return std::ptr::null_mut();
    }
    let (Ok(root), Ok(request)) = (
        unsafe { CStr::from_ptr(root) }.to_str(),
        unsafe { CStr::from_ptr(request) }.to_str(),
    ) else {
        return std::ptr::null_mut();
    };
    CString::new(response(root, request))
        .expect("JSON escapes NUL")
        .into_raw()
}

/// # Safety
/// Pass only a live pointer returned by wikit_request, exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wikit_string_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zhqli_wikit_DictionaryService_request(
    mut env: jni::JNIEnv,
    _: jni::objects::JObject,
    root: jni::objects::JString,
    payload: jni::objects::JString,
) -> jni::sys::jstring {
    let result = (|| -> jni::errors::Result<_> {
        let root: String = env.get_string(&root)?.into();
        let payload: String = env.get_string(&payload)?.into();
        Ok(env.new_string(response(&root, &payload))?.into_raw())
    })();
    result.unwrap_or_else(|error| {
        let _ = env.throw_new("java/lang/IllegalStateException", error.to_string());
        std::ptr::null_mut()
    })
}
