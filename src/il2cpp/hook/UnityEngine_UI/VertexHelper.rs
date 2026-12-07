use crate::il2cpp::{symbols::get_method_addr, types::*};

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Vec3_t {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Vector4_t {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct UIVertex_t {
    pub position: Vec3_t,
    pub normal: Vec3_t,
    pub tangent: Vector4_t,
    pub color: [u8; 4],
    pub uv0: Vector4_t,
    pub uv1: Vector4_t,
    pub uv2: Vector4_t,
    pub uv3: Vector4_t,
}

static mut GET_CURRENTVERTCOUNT_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_currentVertCount, GET_CURRENTVERTCOUNT_ADDR, i32, this: *mut Il2CppObject);

static mut POPULATEUIVERTEX_ADDR: usize = 0;
impl_addr_wrapper_fn!(PopulateUIVertex, POPULATEUIVERTEX_ADDR, (), this: *mut Il2CppObject, vertex: *mut UIVertex_t, i: i32);

static mut SETUIVERTEX_ADDR: usize = 0;
impl_addr_wrapper_fn!(SetUIVertex, SETUIVERTEX_ADDR, (), this: *mut Il2CppObject, vertex: UIVertex_t, i: i32);

pub fn init(UnityEngine_UI: *const Il2CppImage) {
    get_class_or_return!(UnityEngine_UI, "UnityEngine.UI", VertexHelper);

    unsafe {
        GET_CURRENTVERTCOUNT_ADDR = get_method_addr(VertexHelper, c"get_currentVertCount", 0);
        POPULATEUIVERTEX_ADDR = get_method_addr(VertexHelper, c"PopulateUIVertex", 2);
        SETUIVERTEX_ADDR = get_method_addr(VertexHelper, c"SetUIVertex", 2);
    }
}
