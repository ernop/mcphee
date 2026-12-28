use mcphee_core::{dispatch_json, load_text_asset, McPheeEngine};
use std::alloc::{alloc, dealloc, Layout};
use std::slice;
use std::sync::{Mutex, OnceLock};

struct WasmState {
    engines: Vec<Option<McPheeEngine>>,
    stateless: Option<McPheeEngine>,
    last_out: Vec<u8>,
}

impl WasmState {
    fn new() -> Self {
        Self {
            engines: Vec::new(),
            stateless: None,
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

#[no_mangle]
pub extern "C" fn mcphee_dealloc(ptr: *mut u8, len: usize) {
    if len == 0 || ptr.is_null() {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        unsafe { dealloc(ptr, layout) }
    }
}

#[no_mangle]
pub extern "C" fn mcphee_result_len() -> usize {
    let st = state().lock().unwrap();
    st.last_out.len()
}

#[no_mangle]
pub extern "C" fn mcphee_create() -> u32 {
    let mut st = state().lock().unwrap();
    let engine = McPheeEngine::new();
    for (i, slot) in st.engines.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = Some(engine);
            return (i + 1) as u32;
        }
    }
    st.engines.push(Some(engine));
    st.engines.len() as u32
}

#[no_mangle]
pub extern "C" fn mcphee_destroy(handle: u32) {
    if handle == 0 {
        return;
    }
    let mut st = state().lock().unwrap();
    let idx = (handle - 1) as usize;
    if idx < st.engines.len() {
        st.engines[idx] = None;
    }
}

#[no_mangle]
pub extern "C" fn mcphee_load_dict(
    handle: u32,
    is_2026: u32,
    aff_ptr: *const u8,
    aff_len: usize,
    dic_ptr: *const u8,
    dic_len: usize,
) -> u32 {
    if handle == 0 || aff_ptr.is_null() || dic_ptr.is_null() {
        return 0;
    }
    let aff = unsafe { slice::from_raw_parts(aff_ptr, aff_len) };
    let dic = unsafe { slice::from_raw_parts(dic_ptr, dic_len) };
    let mut st = state().lock().unwrap();
    let idx = (handle - 1) as usize;
    let Some(Some(engine)) = st.engines.get_mut(idx) else {
        return 0;
    };
    if is_2026 != 0 {
        engine.load_dict_2026_bytes(aff, dic);
        engine.dict_2026.as_ref().map_or(0, |d| d.exact_count() as u32)
    } else {
        engine.load_primary_dict_bytes(aff, dic);
        engine.primary_dict.as_ref().map_or(0, |d| d.exact_count() as u32)
    }
}

#[no_mangle]
pub extern "C" fn mcphee_load_asset(
    handle: u32,
    kind_ptr: *const u8,
    kind_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> *const u8 {
    let kind_bytes = if kind_len == 0 || kind_ptr.is_null() {
        &[]
    } else {
        unsafe { slice::from_raw_parts(kind_ptr, kind_len) }
    };
    let data = if data_len == 0 || data_ptr.is_null() {
        &[]
    } else {
        unsafe { slice::from_raw_parts(data_ptr, data_len) }
    };
    let kind = std::str::from_utf8(kind_bytes).unwrap_or("");
    let mut st = state().lock().unwrap();
    let resp = if handle == 0 {
        r#"{"ok":false,"error":"Invalid handle"}"#.to_string()
    } else {
        let idx = (handle - 1) as usize;
        match st.engines.get_mut(idx).and_then(|s| s.as_mut()) {
            None => r#"{"ok":false,"error":"Unknown handle"}"#.to_string(),
            Some(engine) => match load_text_asset(engine, kind, data) {
                Ok(val) => serde_json::json!({ "ok": true, "result": val }).to_string(),
                Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
            },
        }
    };
    st.set_out(resp)
}

#[no_mangle]
pub extern "C" fn mcphee_dispatch(handle: u32, req_ptr: *const u8, req_len: usize) -> *const u8 {
    let req_bytes = if req_len == 0 || req_ptr.is_null() {
        &[]
    } else {
        unsafe { slice::from_raw_parts(req_ptr, req_len) }
    };
    let req_str = std::str::from_utf8(req_bytes).unwrap_or("");
    let mut st = state().lock().unwrap();
    let resp = if handle == 0 {
        let engine = st.stateless.get_or_insert_with(McPheeEngine::new);
        dispatch_json(engine, req_str)
    } else {
        let idx = (handle - 1) as usize;
        match st.engines.get_mut(idx).and_then(|s| s.as_mut()) {
            None => r#"{"ok":false,"error":"Unknown handle"}"#.to_string(),
            Some(engine) => dispatch_json(engine, req_str),
        }
    };
    st.set_out(resp)
}
