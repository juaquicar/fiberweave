//! WebAssembly bindings, written against the bare C ABI so the page needs no
//! generated glue: strings go in as (pointer, length) and results are read
//! back from a buffer the module owns.

use fiberweave_core::{design, Config, Prepared, Site};
use std::sync::Mutex;

static STATE: Mutex<Option<Prepared>> = Mutex::new(None);
static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn set_out(s: String) {
    *OUT.lock().unwrap() = s.into_bytes();
}

unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    std::str::from_utf8(std::slice::from_raw_parts(ptr, len)).unwrap_or("")
}

#[no_mangle]
pub extern "C" fn fw_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` must come from `fw_alloc(len)`.
#[no_mangle]
pub unsafe extern "C" fn fw_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

#[no_mangle]
pub extern "C" fn fw_out_ptr() -> *const u8 {
    OUT.lock().unwrap().as_ptr()
}

#[no_mangle]
pub extern "C" fn fw_out_len() -> usize {
    OUT.lock().unwrap().len()
}

/// Load a town from an Overpass response or a site file. Returns 1 on
/// success, with a short JSON summary in the output buffer; 0 on failure,
/// with the error message there instead.
///
/// # Safety
/// Both (pointer, length) pairs must describe valid UTF-8 buffers.
#[no_mangle]
pub unsafe extern "C" fn fw_load(
    ptr: *const u8,
    len: usize,
    name: *const u8,
    name_len: usize,
) -> u32 {
    match Site::from_any(text(ptr, len), text(name, name_len)) {
        Ok(site) => {
            let p = Prepared::new(site);
            set_out(format!(
                "{{\"streets\":{},\"buildings\":{},\"attached\":{},\"nodes\":{}}}",
                p.site.roads.len(),
                p.site.buildings.len(),
                p.attached.len(),
                p.n_nodes()
            ));
            *STATE.lock().unwrap() = Some(p);
            1
        }
        Err(e) => {
            set_out(e.to_string());
            0
        }
    }
}

/// Design the loaded town with a JSON configuration (`{}` for defaults).
/// `what` selects the output: 0 = plan JSON, 1 = GeoJSON.
///
/// # Safety
/// (ptr, len) must describe a valid UTF-8 buffer.
#[no_mangle]
pub unsafe extern "C" fn fw_design(ptr: *const u8, len: usize, what: u32) -> u32 {
    let cfg: Config = match serde_json::from_str(text(ptr, len)) {
        Ok(c) => c,
        Err(e) => {
            set_out(format!("bad configuration: {e}"));
            return 0;
        }
    };
    let mut state = STATE.lock().unwrap();
    let Some(p) = state.as_mut() else {
        set_out("no town loaded".into());
        return 0;
    };
    // the graph depends on how the cable is laid: rebuild it on a change
    if p.deploy != cfg.deploy {
        let site = std::mem::take(&mut p.site);
        *p = Prepared::with_deploy(site, cfg.deploy);
    }
    match design(p, &cfg) {
        Ok(plan) => {
            set_out(if what == 1 {
                plan.to_geojson()
            } else {
                serde_json::to_string(&plan).unwrap_or_default()
            });
            1
        }
        Err(e) => {
            set_out(e.to_string());
            0
        }
    }
}

/// The loaded town in the compact site format, for saving.
#[no_mangle]
pub extern "C" fn fw_site() -> u32 {
    match STATE.lock().unwrap().as_ref() {
        Some(p) => {
            set_out(p.site.to_json());
            1
        }
        None => 0,
    }
}
