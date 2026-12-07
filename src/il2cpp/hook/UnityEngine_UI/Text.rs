use crate::il2cpp::{
    api::il2cpp_class_is_assignable_from,
    ext::Il2CppObjectExt,
    hook::{
        UnityEngine_CoreModule::RectTransform,
        UnityEngine_TextRenderingModule::{TextAnchor, TextGenerator},
        UnityEngine_UI::VertexHelper::{self, UIVertex_t},
    },
    symbols::get_method_addr,
    types::*,
};

static mut CLASS: *mut Il2CppClass = 0 as _;
pub fn class() -> *mut Il2CppClass {
    unsafe { CLASS }
}

static mut TYPE_OBJECT: *mut Il2CppObject = 0 as _;
pub fn type_object() -> *mut Il2CppObject {
    unsafe { TYPE_OBJECT }
}

static mut GET_LINESPACING_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_lineSpacing, GET_LINESPACING_ADDR, f32, this: *mut Il2CppObject);

static mut SET_LINESPACING_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_lineSpacing, SET_LINESPACING_ADDR, (), this: *mut Il2CppObject, value: f32);

static mut GET_FONTSIZE_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_fontSize, GET_FONTSIZE_ADDR, i32, this: *mut Il2CppObject);

static mut SET_FONTSIZE_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_fontSize, SET_FONTSIZE_ADDR, (), this: *mut Il2CppObject, value: i32);

static mut SET_FONT_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_font, SET_FONT_ADDR, (), this: *mut Il2CppObject, value: *mut Il2CppObject);

static mut GET_HORIZONTALOVERFLOW_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_horizontalOverflow, GET_HORIZONTALOVERFLOW_ADDR, i32, this: *mut Il2CppObject);

static mut SET_HORIZONTALOVERFLOW_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_horizontalOverflow, SET_HORIZONTALOVERFLOW_ADDR, (), this: *mut Il2CppObject, value: i32);

static mut GET_VERTICALOVERFLOW_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_verticalOverflow, GET_VERTICALOVERFLOW_ADDR, i32, this: *mut Il2CppObject);

static mut SET_VERTICALOVERFLOW_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_verticalOverflow, SET_VERTICALOVERFLOW_ADDR, (), this: *mut Il2CppObject, value: i32);

static mut GET_RESIZETEXTFORBESTFIT_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_resizeTextForBestFit, GET_RESIZETEXTFORBESTFIT_ADDR, bool, this: *mut Il2CppObject);

static mut SET_RESIZETEXTFORBESTFIT_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_resizeTextForBestFit, SET_RESIZETEXTFORBESTFIT_ADDR, (), this: *mut Il2CppObject, value: bool);

static mut SET_RESIZETEXTMINSIZE_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_resizeTextMinSize, SET_RESIZETEXTMINSIZE_ADDR, (), this: *mut Il2CppObject, value: i32);

static mut SET_RESIZETEXTMAXSIZE_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_resizeTextMaxSize, SET_RESIZETEXTMAXSIZE_ADDR, (), this: *mut Il2CppObject, value: i32);

static mut GET_TEXT_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_text, GET_TEXT_ADDR, *mut Il2CppString, this: *mut Il2CppObject);

static mut SET_TEXT_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_text, SET_TEXT_ADDR, (), this: *mut Il2CppObject, value: *mut Il2CppString);

static mut SET_SUPPORTRICHTEXT_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_supportRichText, SET_SUPPORTRICHTEXT_ADDR, (), this: *mut Il2CppObject, value: bool);

static mut GET_ALIGNMENT_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_alignment, GET_ALIGNMENT_ADDR, TextAnchor, this: *mut Il2CppObject);

static mut SET_ALIGNMENT_ADDR: usize = 0;
impl_addr_wrapper_fn!(set_alignment, SET_ALIGNMENT_ADDR, (), this: *mut Il2CppObject, value: TextAnchor);

static mut GET_PREFERREDHEIGHT_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_preferredHeight, GET_PREFERREDHEIGHT_ADDR, f32, this: *mut Il2CppObject);

static mut GET_CACHEDTEXTGENERATOR_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_cachedTextGenerator, GET_CACHEDTEXTGENERATOR_ADDR, *mut Il2CppObject, this: *mut Il2CppObject);

fn text_overflows_box(text: *mut Il2CppObject, rect_height: f32) -> bool {
    if get_preferredHeight(text) > rect_height {
        return true;
    }
    let tg = get_cachedTextGenerator(text);
    if !tg.is_null() {
        let total = TextGenerator::get_characterCount(tg);
        let visible = TextGenerator::get_characterCountVisible(tg);
        if total > 1 && visible < total - 1 {
            return true;
        }
    }
    false
}

type OnPopulateMeshFn = extern "C" fn(this: *mut Il2CppObject, to_fill: *mut Il2CppObject);
extern "C" fn OnPopulateMesh(this: *mut Il2CppObject, to_fill: *mut Il2CppObject) {
    let orig_fn = get_orig_fn!(OnPopulateMesh, OnPopulateMeshFn);
    orig_fn(this, to_fill);

    if this.is_null()
        || to_fill.is_null()
        || get_resizeTextForBestFit(this)
        || get_verticalOverflow(this) == 1
        || !TextGenerator::should_auto_narrow(this)
    {
        return;
    }

    let rt = unsafe { (*this).transform() };
    if rt.is_null() || !unsafe { il2cpp_class_is_assignable_from(RectTransform::class(), (*rt).klass()) } {
        return;
    }

    let rect = RectTransform::get_rect(rt);
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }

    // If wrapped text overflows the box, switch to horizontal overflow so it stays on one line and can be narrowed.
    if get_horizontalOverflow(this) == 0 && text_overflows_box(this, rect.height) {
        set_horizontalOverflow(this, 1);
        orig_fn(this, to_fill);
    }

    let vert_count = VertexHelper::get_currentVertCount(to_fill);
    if vert_count <= 0 {
        return;
    }

    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut vert = UIVertex_t::default();

    for i in 0..vert_count {
        VertexHelper::PopulateUIVertex(to_fill, &mut vert, i);
        if vert.position.x < min_x { min_x = vert.position.x; }
        if vert.position.x > max_x { max_x = vert.position.x; }
    }

    let mesh_width = max_x - min_x;
    if mesh_width <= rect.width {
        return;
    }

    let scale_x = rect.width / mesh_width;
    let pivot_x = match get_alignment(this) {
        TextAnchor::UpperLeft | TextAnchor::MiddleLeft | TextAnchor::LowerLeft => rect.x,
        TextAnchor::UpperCenter | TextAnchor::MiddleCenter | TextAnchor::LowerCenter => rect.x + rect.width * 0.5,
        TextAnchor::UpperRight | TextAnchor::MiddleRight | TextAnchor::LowerRight => rect.x + rect.width,
    };

    for i in 0..vert_count {
        VertexHelper::PopulateUIVertex(to_fill, &mut vert, i);
        vert.position.x = pivot_x + (vert.position.x - pivot_x) * scale_x;
        VertexHelper::SetUIVertex(to_fill, vert, i);
    }
}

pub fn init(UnityEngine_UI: *const Il2CppImage) {
    get_class_or_return!(UnityEngine_UI, "UnityEngine.UI", Text);
    
    unsafe {
        CLASS = Text;
        TYPE_OBJECT = crate::il2cpp::api::il2cpp_type_get_object(crate::il2cpp::api::il2cpp_class_get_type(Text));
        GET_LINESPACING_ADDR = get_method_addr(Text, c"get_lineSpacing", 0);
        SET_LINESPACING_ADDR = get_method_addr(Text, c"set_lineSpacing", 1);
        GET_FONTSIZE_ADDR = get_method_addr(Text, c"get_fontSize", 0);
        SET_FONTSIZE_ADDR = get_method_addr(Text, c"set_fontSize", 1);
        SET_FONT_ADDR = get_method_addr(Text, c"set_font", 1);
        GET_HORIZONTALOVERFLOW_ADDR = get_method_addr(Text, c"get_horizontalOverflow", 0);
        SET_HORIZONTALOVERFLOW_ADDR = get_method_addr(Text, c"set_horizontalOverflow", 1);
        GET_VERTICALOVERFLOW_ADDR = get_method_addr(Text, c"get_verticalOverflow", 0);
        SET_VERTICALOVERFLOW_ADDR = get_method_addr(Text, c"set_verticalOverflow", 1);
        GET_RESIZETEXTFORBESTFIT_ADDR = get_method_addr(Text, c"get_resizeTextForBestFit", 0);
        SET_RESIZETEXTFORBESTFIT_ADDR = get_method_addr(Text, c"set_resizeTextForBestFit", 1);
        SET_RESIZETEXTMINSIZE_ADDR = get_method_addr(Text, c"set_resizeTextMinSize", 1);
        SET_RESIZETEXTMAXSIZE_ADDR = get_method_addr(Text, c"set_resizeTextMaxSize", 1);
        GET_TEXT_ADDR = get_method_addr(Text, c"get_text", 0);
        SET_TEXT_ADDR = get_method_addr(Text, c"set_text", 1);
        SET_SUPPORTRICHTEXT_ADDR = get_method_addr(Text, c"set_supportRichText", 1);
        GET_ALIGNMENT_ADDR = get_method_addr(Text, c"get_alignment", 0);
        SET_ALIGNMENT_ADDR = get_method_addr(Text, c"set_alignment", 1);
        GET_PREFERREDHEIGHT_ADDR = get_method_addr(Text, c"get_preferredHeight", 0);
        GET_CACHEDTEXTGENERATOR_ADDR = get_method_addr(Text, c"get_cachedTextGenerator", 0);
    }

    let OnPopulateMesh_addr = get_method_addr(Text, c"OnPopulateMesh", 1);
    new_hook!(OnPopulateMesh_addr, OnPopulateMesh);
}