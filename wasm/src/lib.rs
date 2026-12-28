use mcphee_core::{dispatch_json, dispatch_stateless_json, load_text_asset, McPheeEngine};
use std::alloc::{alloc, dealloc, Layout};
use std::collections::HashMap;
use std::slice;
use std::sync::{Mutex, OnceLock};

const BUILD_DIGEST_MARKER: &str = concat!("MCPHEE_WASM_SHA256=", env!("MCPHEE_WASM_SOURCE_SHA256"));

struct WasmState {
    next_handle: u32,
    engines: HashMap<u32, McPheeEngine>,
    last_out: Vec<u8>,
}

impl WasmState {
    fn new() -> Self {
        Self {
            next_handle: 1,
            engines: HashMap::new(),
            last_out: Vec::new(),
        }
    }

    fn set_out(&mut self, s: String) -> *const u8 {
        self.last_out = s.into_bytes();
        self.last_out.as_ptr()
    }
}

fn state() -> &'static Mutex<WasmState> {
    static STATE: OnceLock<Mutex<WasmState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(WasmState::new()))
}

#[no_mangle]
pub extern "C" fn mcphee_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::NonNull::<u8>::dangling().as_ptr();
    }
    let Ok(layout) = Layout::from_size_align(len, 1) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

/// # Safety
/// `ptr` must have been returned by `mcphee_alloc(len)` and not previously deallocated.
#[no_mangle]
pub unsafe extern "C" fn mcphee_dealloc(ptr: *mut u8, len: usize) {
    if len == 0 || ptr.is_null() {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        dealloc(ptr, layout);
    }
}

#[no_mangle]
pub extern "C" fn mcphee_result_len() -> usize {
    let st = state().lock().unwrap();
    st.last_out.len()
}

/// Returns the embedded source build digest marker (`MCPHEE_WASM_SHA256=<64 hex chars>`).
#[no_mangle]
pub extern "C" fn mcphee_build_digest() -> *const u8 {
    let mut st = state().lock().unwrap();
    st.set_out(BUILD_DIGEST_MARKER.to_string())
}

#[no_mangle]
pub extern "C" fn mcphee_create() -> u32 {
    let mut st = state().lock().unwrap();
    let handle = st.next_handle;
    if handle == 0 || handle == u32::MAX {
        return 0;
    }
    st.next_handle = handle + 1;
    st.engines.insert(handle, McPheeEngine::new());
    handle
}

#[no_mangle]
pub extern "C" fn mcphee_destroy(handle: u32) {
    if handle == 0 {
        return;
    }
    let mut st = state().lock().unwrap();
    st.engines.remove(&handle);
}

/// Loads a Hunspell `.aff` + `.dic` byte pair into engine `handle`.
/// Returns a pointer to UTF-8 JSON `{ "ok": true, "result": { "words": N } }` or `{ "ok": false, "error": "..." }`.
///
/// # Safety
/// `aff_ptr` and `dic_ptr` must be valid readable pointers for `aff_len` and `dic_len` bytes respectively.
#[no_mangle]
pub unsafe extern "C" fn mcphee_load_dict(
    handle: u32,
    is_2026: u32,
    aff_ptr: *const u8,
    aff_len: usize,
    dic_ptr: *const u8,
    dic_len: usize,
) -> *const u8 {
    let mut st = state().lock().unwrap();
    if handle == 0 {
        return st.set_out(r#"{"ok":false,"error":"Invalid handle"}"#.to_string());
    }
    if (aff_len > 0 && aff_ptr.is_null()) || (dic_len > 0 && dic_ptr.is_null()) {
        return st.set_out(r#"{"ok":false,"error":"Null dictionary buffer pointer"}"#.to_string());
    }
    let aff = if aff_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(aff_ptr, aff_len)
    };
    let dic = if dic_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(dic_ptr, dic_len)
    };
    let resp = match st.engines.get_mut(&handle) {
        None => r#"{"ok":false,"error":"Unknown or destroyed handle"}"#.to_string(),
        Some(engine) => {
            let res = if is_2026 != 0 {
                engine.load_dict_2026_bytes(aff, dic)
            } else {
                engine.load_primary_dict_bytes(aff, dic)
            };
            match res {
                Ok(words) => serde_json::json!({ "ok": true, "result": { "words": words } }).to_string(),
                Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
            }
        }
    };
    st.set_out(resp)
}

/// # Safety
/// `kind_ptr`/`data_ptr` must be valid for `kind_len`/`data_len` bytes when non-zero.
#[no_mangle]
pub unsafe extern "C" fn mcphee_load_asset(
    handle: u32,
    kind_ptr: *const u8,
    kind_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> *const u8 {
    let mut st = state().lock().unwrap();
    if handle == 0 {
        return st.set_out(r#"{"ok":false,"error":"Invalid handle"}"#.to_string());
    }
    if (kind_len > 0 && kind_ptr.is_null()) || (data_len > 0 && data_ptr.is_null()) {
        return st.set_out(r#"{"ok":false,"error":"Null asset buffer pointer"}"#.to_string());
    }
    let kind_bytes = if kind_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(kind_ptr, kind_len)
    };
    let data = if data_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(data_ptr, data_len)
    };
    let Ok(kind) = std::str::from_utf8(kind_bytes) else {
        return st.set_out(r#"{"ok":false,"error":"Invalid UTF-8 in asset kind"}"#.to_string());
    };
    let resp = match st.engines.get_mut(&handle) {
        None => r#"{"ok":false,"error":"Unknown or destroyed handle"}"#.to_string(),
        Some(engine) => match load_text_asset(engine, kind, data) {
            Ok(val) => serde_json::json!({ "ok": true, "result": val }).to_string(),
            Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
        },
    };
    st.set_out(resp)
}

/// # Safety
/// `req_ptr` must be valid for `req_len` bytes when `req_len > 0`.
#[no_mangle]
pub unsafe extern "C" fn mcphee_dispatch(
    handle: u32,
    req_ptr: *const u8,
    req_len: usize,
) -> *const u8 {
    let mut st = state().lock().unwrap();
    if req_len > 0 && req_ptr.is_null() {
        return st.set_out(r#"{"ok":false,"error":"Null request pointer"}"#.to_string());
    }
    let req_bytes = if req_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(req_ptr, req_len)
    };
    let Ok(req_str) = std::str::from_utf8(req_bytes) else {
        return st.set_out(r#"{"ok":false,"error":"Invalid UTF-8 in request"}"#.to_string());
    };
    let resp = if handle == 0 {
        // Handle 0 is strictly stateless — NEVER shares mutable engine state across callers.
        dispatch_stateless_json(req_str)
    } else {
        match st.engines.get_mut(&handle) {
            None => r#"{"ok":false,"error":"Unknown or destroyed handle"}"#.to_string(),
            Some(engine) => dispatch_json(engine, req_str),
        }
    };
    st.set_out(resp)
}
