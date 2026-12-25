//! Extensión de fábrica «clap.plugin-factory-info-as-vst3/0» de clap-wrapper (añadido, no está en nih-plug).
//! Escrita a partir de `include/clapwrapper/vst3.h` (clap-wrapper, licencia MIT).

use std::ffi::CStr;
use std::os::raw::c_char;

use crate::prelude::{ClapAsVst3, ClapPlugin};

pub const CLAP_PLUGIN_FACTORY_INFO_VST3: &CStr = c"clap.plugin-factory-info-as-vst3/0";

#[repr(C)]
pub struct clap_plugin_info_as_vst3 {
    pub vendor: *const c_char,
    pub component_id: *const [u8; 16],
    pub features: *const c_char,
}

#[repr(C)]
pub struct clap_plugin_factory_as_vst3 {
    pub vendor: *const c_char,
    pub vendor_url: *const c_char,
    pub email_contact: *const c_char,
    pub get_vst3_info: Option<
        unsafe extern "C" fn(
            factory: *const clap_plugin_factory_as_vst3,
            index: u32,
        ) -> *const clap_plugin_info_as_vst3,
    >,
}

// Solo contiene punteros a datos estáticos o nulos.
unsafe impl Sync for clap_plugin_factory_as_vst3 {}

/// La información de un plugin. `component_id` apunta a `id`, así que tiene que vivir en un `static`.
pub struct InfoAsVst3 {
    id: [u8; 16],
    features: *const c_char,
    info: std::sync::OnceLock<Ptrs>,
}

struct Ptrs(clap_plugin_info_as_vst3);
unsafe impl Send for Ptrs {}
unsafe impl Sync for Ptrs {}
unsafe impl Send for InfoAsVst3 {}
unsafe impl Sync for InfoAsVst3 {}

impl InfoAsVst3 {
    pub fn for_plugin<P: ClapPlugin>() -> Option<Self> {
        P::CLAP_AS_VST3.map(|ClapAsVst3 { class_id, subcategories }| Self {
            id: component_id(class_id),
            features: subcategories.as_ptr(),
            info: std::sync::OnceLock::new(),
        })
    }

    pub fn as_ptr(&'static self) -> *const clap_plugin_info_as_vst3 {
        &self
            .info
            .get_or_init(|| {
                Ptrs(clap_plugin_info_as_vst3 {
                    vendor: std::ptr::null(),
                    component_id: &self.id,
                    features: self.features,
                })
            })
            .0
    }
}

/// clap-wrapper guarda el id en el orden COM (el de Windows) y le da la vuelta en macOS y Linux. nih-plug hace lo
/// contrario: lo guarda en el orden de macOS y le da la vuelta en Windows. Con esta vuelta coinciden en los tres.
const fn component_id(id: [u8; 16]) -> [u8; 16] {
    let mut out = id;
    out[0] = id[3];
    out[1] = id[2];
    out[2] = id[1];
    out[3] = id[0];
    out[4] = id[5];
    out[5] = id[4];
    out[6] = id[7];
    out[7] = id[6];
    out
}
