use std::{ptr::null_mut,sync::{atomic::{AtomicI32, Ordering},Mutex, OnceLock}};
use crate::{
    core::Hachimi,
    il2cpp::{
        api::{
            il2cpp_class_from_type, il2cpp_class_get_field_from_name, il2cpp_field_get_value,
            il2cpp_object_new, il2cpp_resolve_icall
        },
        ext::{Il2CppObjectExt, StringExt},
        hook::{
            UnityEngine_CoreModule::{
                GameObject, Object, RectOffset, RectTransform, Texture::AnisoLevel, Transform,
                UnityAction
            },
            UnityEngine_UI::{
                HorizontalOrVerticalLayoutGroup, LayoutGroup, LayoutRebuilder, Text,
                VerticalLayoutGroup
            },
            umamusume::{
                ButtonCommon, CameraData::ShadowResolution, CySpringController::SpringUpdateMode,
                DialogCommon::{Data, FormType}, DialogManager,
                GraphicSettings::{GraphicsQuality, MsaaQuality}, TextCommon, TextId,
                TimeUtil::BgSeason
            }
        },
        symbols::{
            create_delegate, get_assembly_image, get_class, get_method_addr,
            get_method_addr_cached, get_type_object_for_class, set_field_object_value,
            set_field_value, Array
        },
        types::*
    }
};
#[cfg(target_os = "windows")]
use crate::windows::hachimi_impl::{FullScreenMode, ResolutionScaling};

struct Symbols {
    dialog_option_home_class: *mut Il2CppClass,
    dialog_option_home_type: *mut Il2CppObject,
    option_page_basic_setting_field: *mut FieldInfo,

    resources_load_addr: usize,
    internal_create_go_addr: usize,

    toggle_switch_type: *mut Il2CppObject,
    get_is_on_addr: usize,
    toggle_switch_setup_addr: usize,

    slider_common_type: *mut Il2CppObject,
    get_slider_value_addr: usize,

    toggle_group_common_type: *mut Il2CppObject,
    get_on_index_addr: usize,
    set_toggle_on_addr: usize,
    set_toggle_array_addr: usize,
    toggle_group_awake_addr: usize,

    slider_set_whole_numbers_addr: usize,
    slider_get_whole_numbers_addr: usize,
    slider_set_min_value_addr: usize,
    slider_set_max_value_addr: usize,
    slider_set_value_addr: usize,
    slider_get_on_value_changed_addr: usize,

    option_sound_volume_slider_type: *mut Il2CppObject,
    unity_action_1_single_class: *mut Il2CppClass,
    invokable_call_1_single_class: *mut Il2CppClass,
    invokable_call_delegate_field: *mut FieldInfo,

    scroll_rect_common_type: *mut Il2CppObject,
    scroll_rect_m_viewport_field: *mut FieldInfo,
    scroll_rect_m_content_field: *mut FieldInfo,

    vlg_set_child_alignment_addr: usize,
    vlg_set_child_force_expand_width_addr: usize,
    vlg_set_child_control_width_addr: usize,
    vlg_set_spacing_addr: usize,

    grid_layout_group_type: *mut Il2CppObject,
    glg_set_child_alignment_addr: usize,
    glg_set_constraint_count_addr: usize,
    glg_set_cell_size_addr: usize,
    glg_set_spacing_addr: usize,

    toggle_common_class: *mut Il2CppClass,
    toggle_common_type: *mut Il2CppObject,

    button_common_type: *mut Il2CppObject,
    button_common_set_interactable_addr: usize,

    fitter_type: *mut Il2CppObject,
    fitter_layout_field: *mut FieldInfo,
    fitter_set_size_addr: usize,

    dialog_data_disp_stack_field: *mut FieldInfo,
    dialog_data_auto_close_field: *mut FieldInfo,
    dialog_data_obj_parent_field: *mut FieldInfo,
    dialog_data_contents_obj_field: *mut FieldInfo,
}

unsafe impl Send for Symbols {}
unsafe impl Sync for Symbols {}

static SYMBOLS: OnceLock<Symbols> = OnceLock::new();

static OPTION_SELECTED_CALLBACK: Mutex<Option<Box<dyn Fn(i32) + Send + Sync + 'static>>> = Mutex::new(None);

static SELECTED_MSAA: AtomicI32 = AtomicI32::new(0);
static SELECTED_ANISO: AtomicI32 = AtomicI32::new(0);
static SELECTED_SHADOW_RES: AtomicI32 = AtomicI32::new(0);
static SELECTED_GRAPHICS_QUALITY: AtomicI32 = AtomicI32::new(0);
static SELECTED_PHYSICS_MODE: AtomicI32 = AtomicI32::new(0);
static SELECTED_BG_SEASON: AtomicI32 = AtomicI32::new(0);
#[cfg(target_os = "windows")]
static SELECTED_VSYNC: AtomicI32 = AtomicI32::new(0);
static SELECTED_LANGUAGE: AtomicI32 = AtomicI32::new(0);

enum SiblingMode {
    First,
    Second,
    Last,
}

pub fn class() -> *mut Il2CppClass {
    SYMBOLS.get().map_or(null_mut(), |s| s.dialog_option_home_class)
}

fn array_get(arr: &Array<*mut Il2CppObject>, idx: usize) -> *mut Il2CppObject {
    if arr.this.is_null() {
        return null_mut();
    }
    unsafe { arr.as_slice().get(idx).copied().unwrap_or(null_mut()) }
}

fn create_unity_action(cb: fn()) -> Option<*mut Il2CppDelegate> {
    let klass = unsafe { UnityAction::UNITYACTION_CLASS };
    create_delegate(klass, 0, cb)
}

fn get_generic_class(
    mscorlib: *const Il2CppImage,
    base_type_obj: *mut Il2CppObject,
    arg_type_obj: *mut Il2CppObject
) -> *mut Il2CppClass {
    if mscorlib.is_null() || base_type_obj.is_null() || arg_type_obj.is_null() {
        return null_mut();
    }
    let Ok(system_type_class) = get_class(mscorlib, c"System", c"Type") else {
        return null_mut();
    };

    let base_klass = unsafe { (*base_type_obj).klass() };
    let make_generic_type_addr = get_method_addr(base_klass, c"MakeGenericType", 1);
    if make_generic_type_addr == 0 {
        return null_mut();
    }

    let type_array = Array::new(system_type_class, 1);
    let Some(slot) = (unsafe { type_array.as_slice().get_mut(0) }) else {
        return null_mut();
    };
    *slot = arg_type_obj;

    let generic_type_obj = unsafe {
        let f: extern "C" fn(*mut Il2CppObject, *mut Il2CppArray) -> *mut Il2CppObject =
            std::mem::transmute(make_generic_type_addr);
        f(base_type_obj, type_array.into())
    };
    if generic_type_obj.is_null() {
        return null_mut();
    }

    #[repr(C)]
    struct Il2CppReflectionType {
        object: Il2CppObject,
        type_: *const Il2CppType,
    }
    let refl_type = generic_type_obj as *mut Il2CppReflectionType;
    let il2cpp_type = unsafe { (*refl_type).type_ };
    if il2cpp_type.is_null() {
        return null_mut();
    }
    il2cpp_class_from_type(il2cpp_type)
}

fn call_set_bool(addr: usize, obj: *mut Il2CppObject, val: bool) {
    if obj.is_null() || addr == 0 {
        return;
    }
    unsafe {
        let f: extern "C" fn(*mut Il2CppObject, bool) = std::mem::transmute(addr);
        f(obj, val);
    }
}

fn call_set_i32(addr: usize, obj: *mut Il2CppObject, val: i32) {
    if obj.is_null() || addr == 0 {
        return;
    }
    unsafe {
        let f: extern "C" fn(*mut Il2CppObject, i32) = std::mem::transmute(addr);
        f(obj, val);
    }
}

fn call_set_f32(addr: usize, obj: *mut Il2CppObject, val: f32) {
    if obj.is_null() || addr == 0 {
        return;
    }
    unsafe {
        let f: extern "C" fn(*mut Il2CppObject, f32) = std::mem::transmute(addr);
        f(obj, val);
    }
}

fn call_set_vec2(addr: usize, obj: *mut Il2CppObject, val: Vector2_t) {
    if obj.is_null() || addr == 0 {
        return;
    }
    unsafe {
        let f: extern "C" fn(*mut Il2CppObject, Vector2_t) = std::mem::transmute(addr);
        f(obj, val);
    }
}

fn resources_load(syms: &Symbols, path: &str, system_type: *mut Il2CppObject) -> *mut Il2CppObject {
    if syms.resources_load_addr == 0 || system_type.is_null() {
        error!("resources_load: Load method or type not found");
        return null_mut();
    }
    unsafe {
        let load_fn: extern "C" fn(*mut Il2CppString, *mut Il2CppObject) -> *mut Il2CppObject =
            std::mem::transmute(syms.resources_load_addr);
        load_fn(path.to_il2cpp_string(), system_type)
    }
}

fn create_empty_game_object(syms: &Symbols) -> *mut Il2CppObject {
    if syms.internal_create_go_addr == 0 {
        return null_mut();
    }
    let go = il2cpp_object_new(GameObject::class());
    if go.is_null() {
        return null_mut();
    }
    unsafe {
        let internal_create: extern "C" fn(*mut Il2CppObject, *mut Il2CppString) =
            std::mem::transmute(syms.internal_create_go_addr);
        internal_create(go, null_mut());
    }
    go
}

fn find_game_object(name: &str) -> *mut Il2CppObject {
    GameObject::Find(name.to_il2cpp_string())
}

fn clean_translate(key: &str) -> String {
    let raw = rust_i18n::t!(key);
    raw.chars().filter(|&c| c < '\u{f000}').collect::<String>().trim().to_string()
}

fn add_to_layout(parent_rt: *mut Il2CppObject, go: *mut Il2CppObject, sibling: SiblingMode) {
    if parent_rt.is_null() || go.is_null() {
        return;
    }
    let rect_transforms = GameObject::GetComponentsInChildren(go, RectTransform::type_object(), false);
    let go_rt = array_get(&rect_transforms, 0);
    if go_rt.is_null() {
        warn!("add_to_layout: failed to find RectTransform on target GameObject");
        return;
    }
    Transform::SetParent(go_rt, parent_rt, false);

    match sibling {
        SiblingMode::First => Transform::SetAsFirstSibling(go_rt),
        SiblingMode::Second => Transform::SetSiblingIndex(go_rt, 1),
        SiblingMode::Last => {}
    }
}

fn set_first_text_child(root_go: *mut Il2CppObject, text: &str) -> *mut Il2CppObject {
    let text_commons = GameObject::GetComponentsInChildren(root_go, TextCommon::type_object(), false);
    let text_comp = array_get(&text_commons, 0);
    if text_comp.is_null() {
        return null_mut();
    }
    let comp_go = unsafe { (*text_comp).game_object() };
    if comp_go.is_null() {
        return null_mut();
    }
    let actual_text = GameObject::GetComponentInChildren(comp_go, Text::type_object(), false);
    if !actual_text.is_null() {
        Text::set_text(actual_text, text.to_il2cpp_string());
    }
    actual_text
}

fn set_banner_height(text_obj: *mut Il2CppObject, height: f32) {
    if text_obj.is_null() {
        return;
    }
    let rt = unsafe { (*text_obj).transform() };
    if !rt.is_null() {
        let mut sz = RectTransform::get_sizeDelta(rt);
        sz.y = height;
        RectTransform::set_sizeDelta(rt, sz);
    }
}

fn configure_text_element(text_obj: *mut Il2CppObject, text: &str, width: f32) {
    if text_obj.is_null() {
        return;
    }
    Text::set_horizontalOverflow(text_obj, 0);
    Text::set_verticalOverflow(text_obj, 1);
    Text::set_resizeTextForBestFit(text_obj, true);
    Text::set_resizeTextMinSize(text_obj, 12);
    Text::set_resizeTextMaxSize(text_obj, 34);
    let rt = unsafe { (*text_obj).transform() };
    if !rt.is_null() {
        let mut sz = RectTransform::get_sizeDelta(rt);
        sz.x = width;
        RectTransform::set_sizeDelta(rt, sz);
    }
    Text::set_text(text_obj, text.to_il2cpp_string());
}

fn create_scroll_container(syms: &Symbols, parent_transform: *mut Il2CppObject) -> (*mut Il2CppObject, *mut Il2CppObject) {
    let scroll_view_prefab = resources_load(syms, "ui/parts/base/scrollviewbase", GameObject::type_object());
    if scroll_view_prefab.is_null() {
        return (null_mut(), null_mut());
    }
    let scroll_view_base = Object::Internal_CloneSingleWithParent(scroll_view_prefab, parent_transform, false);
    if scroll_view_base.is_null() {
        return (null_mut(), null_mut());
    }

    let scroll_rect_array = GameObject::GetComponentsInChildren(scroll_view_base, syms.scroll_rect_common_type, false);
    let scroll_rect = array_get(&scroll_rect_array, 0);
    if scroll_rect.is_null() || syms.scroll_rect_m_viewport_field.is_null() || syms.scroll_rect_m_content_field.is_null() {
        return (scroll_view_base, null_mut());
    }

    let mut m_viewport: *mut Il2CppObject = null_mut();
    il2cpp_field_get_value(
        scroll_rect,
        syms.scroll_rect_m_viewport_field,
        &mut m_viewport as *mut _ as *mut _
    );

    if !m_viewport.is_null() {
        let scroll_rect_transform = Transform::get_parent(m_viewport);
        if !scroll_rect_transform.is_null() {
            RectTransform::set_sizeDelta(scroll_rect_transform, Vector2_t { x: -24.0, y: -12.0 });
            RectTransform::set_pivot(scroll_rect_transform, Vector2_t { x: 0.5, y: 0.5 });
            RectTransform::set_anchoredPosition(scroll_rect_transform, Vector2_t { x: 0.0, y: -6.0 });
            RectTransform::set_anchorMax(scroll_rect_transform, Vector2_t { x: 1.0, y: 1.0 });
            RectTransform::set_anchorMin(scroll_rect_transform, Vector2_t { x: 0.0, y: 0.0 });
            Transform::SetParent(scroll_rect_transform, parent_transform, false);
        }
    }

    let mut m_content: *mut Il2CppObject = null_mut();
    il2cpp_field_get_value(
        scroll_rect,
        syms.scroll_rect_m_content_field,
        &mut m_content as *mut _ as *mut _
    );

    (scroll_view_base, m_content)
}

fn configure_dialog_data(syms: &Symbols, dialog_data: *mut Il2CppObject, root_go: *mut Il2CppObject) {
    if !syms.dialog_data_disp_stack_field.is_null() {
        let val: i32 = 2;
        set_field_value(dialog_data, syms.dialog_data_disp_stack_field, &val);
    }
    if !syms.dialog_data_auto_close_field.is_null() {
        let val: bool = false;
        set_field_value(dialog_data, syms.dialog_data_auto_close_field, &val);
    }
    if !syms.dialog_data_obj_parent_field.is_null() {
        let val: i32 = 1;
        set_field_value(dialog_data, syms.dialog_data_obj_parent_field, &val);
    }
    if !syms.dialog_data_contents_obj_field.is_null() {
        set_field_object_value(dialog_data, syms.dialog_data_contents_obj_field, root_go);
    } else {
        error!("configure_dialog_data: failed to resolve ContentsObject field!");
    }
}

fn create_dialog_scroll_root(syms: &Symbols) -> (*mut Il2CppObject, *mut Il2CppObject) {
    let root_go = create_empty_game_object(syms);
    if root_go.is_null() {
        return (null_mut(), null_mut());
    }

    let root_transform = GameObject::AddComponent(root_go, RectTransform::type_object());
    if root_transform.is_null() {
        return (root_go, null_mut());
    }

    RectTransform::set_sizeDelta(root_transform, Vector2_t { x: 0.0, y: 0.0 });
    RectTransform::set_pivot(root_transform, Vector2_t { x: 0.5, y: 0.5 });
    RectTransform::set_anchoredPosition(root_transform, Vector2_t { x: 0.0, y: 0.0 });
    RectTransform::set_anchorMax(root_transform, Vector2_t { x: 1.0, y: 1.0 });
    RectTransform::set_anchorMin(root_transform, Vector2_t { x: 0.0, y: 0.0 });

    let (_scroll_view_base, m_content) = create_scroll_container(syms, root_transform);
    (root_go, m_content)
}

fn get_toggle_is_on(syms: &Symbols, go: *mut Il2CppObject) -> bool {
    if go.is_null() || syms.toggle_switch_type.is_null() || syms.get_is_on_addr == 0 {
        return false;
    }
    let toggle_switch = GameObject::GetComponentInChildren(go, syms.toggle_switch_type, false);
    if toggle_switch.is_null() {
        return false;
    }
    unsafe {
        let get_is_on: extern "C" fn(*mut Il2CppObject) -> bool = std::mem::transmute(syms.get_is_on_addr);
        get_is_on(toggle_switch)
    }
}

fn get_slider_value(syms: &Symbols, go: *mut Il2CppObject) -> f32 {
    if go.is_null() || syms.slider_common_type.is_null() || syms.get_slider_value_addr == 0 {
        return 0.0;
    }
    let slider_common = GameObject::GetComponentInChildren(go, syms.slider_common_type, false);
    if slider_common.is_null() {
        return 0.0;
    }
    unsafe {
        let get_value: extern "C" fn(*mut Il2CppObject) -> f32 = std::mem::transmute(syms.get_slider_value_addr);
        get_value(slider_common)
    }
}

fn get_toggle_value_by_name(syms: &Symbols, name: &str) -> Option<bool> {
    let go = find_game_object(name);
    if go.is_null() {
        return None;
    }
    Some(get_toggle_is_on(syms, go))
}

fn get_slider_value_by_name(syms: &Symbols, name: &str) -> Option<f32> {
    let go = find_game_object(name);
    if go.is_null() {
        return None;
    }
    Some(get_slider_value(syms, go))
}

fn get_toggle_group_value(syms: &Symbols, go: *mut Il2CppObject) -> i32 {
    if go.is_null() || syms.toggle_group_common_type.is_null() || syms.get_on_index_addr == 0 {
        return -1;
    }
    let toggle_group_common = GameObject::GetComponentInChildren(go, syms.toggle_group_common_type, false);
    if toggle_group_common.is_null() {
        return -1;
    }
    unsafe {
        let get_on_index: extern "C" fn(*mut Il2CppObject) -> i32 = std::mem::transmute(syms.get_on_index_addr);
        get_on_index(toggle_group_common)
    }
}

fn get_toggle_group_value_by_name(syms: &Symbols, name: &str) -> Option<i32> {
    let go = find_game_object(name);
    if go.is_null() {
        return None;
    }
    let val = get_toggle_group_value(syms, go);
    if val == -1 { None } else { Some(val) }
}

fn get_option_slider_num_text(slider: *mut Il2CppObject) -> *mut Il2CppObject {
    if slider.is_null() {
        return null_mut();
    }
    let game_object = unsafe { (*slider).game_object() };
    if game_object.is_null() {
        return null_mut();
    }
    let text_commons = GameObject::GetComponentsInChildren(game_object, TextCommon::type_object(), false);
    array_get(&text_commons, 0)
}

extern "C" fn on_slider_changed(slider: *mut Il2CppObject, value: f32) {
    let Some(syms) = SYMBOLS.get() else {
        return;
    };
    if slider.is_null() || syms.slider_get_whole_numbers_addr == 0 {
        return;
    }
    let text_common = get_option_slider_num_text(slider);
    if text_common.is_null() {
        return;
    }

    let whole_numbers = unsafe {
        let get_whole_numbers: extern "C" fn(*mut Il2CppObject) -> bool =
            std::mem::transmute(syms.slider_get_whole_numbers_addr);
        get_whole_numbers(slider)
    };

    let text_str = if whole_numbers {
        format!("{}", value as i32)
    } else {
        format!("{:.2}", value / 10.0)
    };

    Text::set_text(text_common, text_str.to_il2cpp_string());
}

fn create_option_title(syms: &Symbols, title: &str) -> *mut Il2CppObject {
    let title_prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitemtitle", GameObject::type_object());
    if title_prefab.is_null() {
        return null_mut();
    }
    let title_item = Object::Internal_CloneSingle(title_prefab);
    if title_item.is_null() {
        return null_mut();
    }
    let title_text = set_first_text_child(title_item, title);
    set_banner_height(title_text, 30.0);
    title_item
}

fn create_option_toggle(syms: &Symbols, name: &str, title: &str, is_on: bool) -> *mut Il2CppObject {
    let prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitemonoff", GameObject::type_object());
    if prefab.is_null() {
        return null_mut();
    }
    let go = Object::Internal_CloneSingle(prefab);
    if go.is_null() {
        return null_mut();
    }

    Object::set_name(go, name.to_il2cpp_string());

    let text_commons = GameObject::GetComponentsInChildren(go, TextCommon::type_object(), false);
    let text_common = array_get(&text_commons, 0);
    if !text_common.is_null() {
        Text::set_verticalOverflow(text_common, 1);
        Text::set_text(text_common, title.to_il2cpp_string());
    }

    let toggle_switch = GameObject::GetComponentInChildren(go, syms.toggle_switch_type, false);
    if !toggle_switch.is_null() && syms.toggle_switch_setup_addr != 0 {
        unsafe {
            let setup: extern "C" fn(*mut Il2CppObject, bool, *mut Il2CppDelegate) =
                std::mem::transmute(syms.toggle_switch_setup_addr);
            setup(toggle_switch, is_on, null_mut());
        }
    }

    go
}

#[cfg(target_os = "windows")]
fn create_option_2toggle(
    syms: &Symbols,
    name: &str,
    title: &str,
    opt1: &str,
    opt2: &str,
    selected_index: i32
) -> *mut Il2CppObject {
    let prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitem2toggle", GameObject::type_object());
    if prefab.is_null() {
        return null_mut();
    }
    let go = Object::Internal_CloneSingle(prefab);
    if go.is_null() {
        return null_mut();
    }

    Object::set_name(go, name.to_il2cpp_string());

    let tr = unsafe { (*go).transform() };
    let text_tr = if tr.is_null() {
        null_mut()
    } else {
        Transform::Find(tr, "Text".to_il2cpp_string())
    };
    let toggle_group_tr = if text_tr.is_null() {
        null_mut()
    } else {
        Transform::Find(text_tr, "ToggleGroup".to_il2cpp_string())
    };

    if toggle_group_tr.is_null() {
        warn!("create_option_2toggle: ToggleGroup not found");
    } else {
        Transform::SetParent(toggle_group_tr, tr, false);
        RectTransform::set_anchorMin(toggle_group_tr, Vector2_t { x: 0.0, y: 1.0 });
        RectTransform::set_anchorMax(toggle_group_tr, Vector2_t { x: 1.0, y: 1.0 });
        RectTransform::set_anchoredPosition(toggle_group_tr, Vector2_t { x: 0.0, y: -48.0 });
        RectTransform::set_sizeDelta(toggle_group_tr, Vector2_t { x: 0.0, y: 124.0 });

        for (rb_name, x, w) in [("RadioButtonOn", 289.0, 325.0), ("RadioButtonOff", 765.0, 325.0)] {
            let rb = Transform::Find(toggle_group_tr, rb_name.to_il2cpp_string());
            if !rb.is_null() {
                RectTransform::set_anchoredPosition(rb, Vector2_t { x, y: -66.0 });
                RectTransform::set_sizeDelta(rb, Vector2_t { x: w, y: 100.0 });
            }
        }
    }

    let text_commons = GameObject::GetComponentsInChildren(go, TextCommon::type_object(), false);

    let t_title = array_get(&text_commons, 0);
    if !t_title.is_null() {
        Text::set_verticalOverflow(t_title, 1);
        let title_rt = unsafe { (*t_title).transform() };
        if !title_rt.is_null() {
            RectTransform::set_anchorMin(title_rt, Vector2_t { x: 0.0, y: 1.0 });
            RectTransform::set_anchorMax(title_rt, Vector2_t { x: 1.0, y: 1.0 });
            RectTransform::set_pivot(title_rt, Vector2_t { x: 0.0, y: 1.0 });
            RectTransform::set_anchoredPosition(title_rt, Vector2_t { x: 72.0, y: -12.0 });
            RectTransform::set_sizeDelta(title_rt, Vector2_t { x: -72.0, y: 50.0 });
        }
        Text::set_text(t_title, title.to_il2cpp_string());
    }

    for (idx, opt) in [(1, opt1), (2, opt2)] {
        let t_opt = array_get(&text_commons, idx);
        if !t_opt.is_null() {
            let opt_go = unsafe { (*t_opt).game_object() };
            if !opt_go.is_null() {
                GameObject::SetActive(opt_go, true);
            }
            configure_text_element(t_opt, opt, 220.0);
            let opt_rt = unsafe { (*t_opt).transform() };
            if !opt_rt.is_null() {
                let mut amin = RectTransform::get_anchorMin(opt_rt);
                let mut amax = RectTransform::get_anchorMax(opt_rt);
                amin.y = 0.5;
                amax.y = 0.5;
                RectTransform::set_anchorMin(opt_rt, amin);
                RectTransform::set_anchorMax(opt_rt, amax);
                RectTransform::set_sizeDelta(opt_rt, Vector2_t { x: 220.0, y: 95.0 });
            }
        }
    }

    let toggle_group_common = GameObject::GetComponentInChildren(go, syms.toggle_group_common_type, false);
    call_set_i32(syms.set_toggle_on_addr, toggle_group_common, selected_index);

    go
}

#[cfg(target_os = "windows")]
fn create_option_3toggle(
    syms: &Symbols,
    name: &str,
    title: &str,
    opt1: &str,
    opt2: &str,
    opt3: &str,
    selected_index: i32
) -> *mut Il2CppObject {
    let prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitem3toggle", GameObject::type_object());
    if prefab.is_null() {
        return null_mut();
    }
    let go = Object::Internal_CloneSingle(prefab);
    if go.is_null() {
        return null_mut();
    }

    Object::set_name(go, name.to_il2cpp_string());

    let text_commons = GameObject::GetComponentsInChildren(go, TextCommon::type_object(), false);

    let t_title = array_get(&text_commons, 0);
    if !t_title.is_null() {
        Text::set_verticalOverflow(t_title, 1);
        Text::set_text(t_title, title.to_il2cpp_string());
    }

    for (idx, opt) in [(1, opt1), (2, opt2), (3, opt3)] {
        let t_opt = array_get(&text_commons, idx);
        if !t_opt.is_null() {
            configure_text_element(t_opt, opt, 220.0);
        }
    }

    let toggle_group_common = GameObject::GetComponentInChildren(go, syms.toggle_group_common_type, false);
    call_set_i32(syms.set_toggle_on_addr, toggle_group_common, selected_index);

    go
}

fn create_option_slider(
    syms: &Symbols,
    name: &str,
    title: &str,
    value: f32,
    min: f32,
    max: f32,
    whole_numbers: bool
) -> *mut Il2CppObject {
    let prefab = resources_load(syms, "ui/parts/outgame/option/optionsoundvolumeslider", GameObject::type_object());
    if prefab.is_null() {
        return null_mut();
    }
    let go = Object::Internal_CloneSingle(prefab);
    if go.is_null() {
        return null_mut();
    }

    let text_commons = GameObject::GetComponentsInChildren(go, TextCommon::type_object(), false);

    let title_text = array_get(&text_commons, 0);
    if !title_text.is_null() {
        Text::set_verticalOverflow(title_text, 1);
        let title_rt = unsafe { (*title_text).transform() };
        if !title_rt.is_null() {
            let original_size = RectTransform::get_sizeDelta(title_rt);
            let original_pos = RectTransform::get_anchoredPosition(title_rt);
            RectTransform::set_pivot(title_rt, Vector2_t { x: 0.0, y: 0.5 });
            RectTransform::set_anchoredPosition(title_rt, Vector2_t { x: 16.0, y: original_pos.y });
            RectTransform::set_sizeDelta(title_rt, Vector2_t { x: 450.0, y: original_size.y });
        }
        Text::set_text(title_text, title.to_il2cpp_string());
    }

    let value_text = array_get(&text_commons, 1);
    if !value_text.is_null() {
        let text_str = if whole_numbers {
            format!("{}", value as i32)
        } else {
            format!("{:.2}", value / 10.0)
        };
        Text::set_text(value_text, text_str.to_il2cpp_string());
    }

    let option_sound_volume_slider = GameObject::GetComponent(go, syms.option_sound_volume_slider_type);
    if !option_sound_volume_slider.is_null() {
        Object::Destroy(option_sound_volume_slider);
    }

    let slider_common = GameObject::GetComponentInChildren(go, syms.slider_common_type, false);
    if !slider_common.is_null() {
        call_set_bool(syms.slider_set_whole_numbers_addr, slider_common, whole_numbers);
        call_set_f32(syms.slider_set_min_value_addr, slider_common, min);
        call_set_f32(syms.slider_set_max_value_addr, slider_common, max);
        call_set_f32(syms.slider_set_value_addr, slider_common, value);

        if syms.slider_get_on_value_changed_addr != 0 && !syms.invokable_call_delegate_field.is_null() {
            let on_value_changed = unsafe {
                let f: extern "C" fn(*mut Il2CppObject) -> *mut Il2CppObject =
                    std::mem::transmute(syms.slider_get_on_value_changed_addr);
                f(slider_common)
            };
            if !on_value_changed.is_null() {
                let event_klass = unsafe { (*on_value_changed).klass() };
                let add_call_addr = get_method_addr_cached(event_klass, c"AddCall", 1);
                let callback_fn: fn() = unsafe {
                    std::mem::transmute::<extern "C" fn(*mut Il2CppObject, f32), fn()>(on_slider_changed)
                };
                if add_call_addr != 0 {
                    if let Some(value_changed) = create_delegate(syms.unity_action_1_single_class, 1, callback_fn) {
                        unsafe {
                            (*value_changed).target = slider_common;
                            (*value_changed).invoke_impl_this = slider_common;
                        }
                        let invokable_call = il2cpp_object_new(syms.invokable_call_1_single_class);
                        if !invokable_call.is_null() {
                            set_field_object_value(invokable_call, syms.invokable_call_delegate_field, value_changed);
                            unsafe {
                                let add_call: extern "C" fn(*mut Il2CppObject, *mut Il2CppObject) =
                                    std::mem::transmute(add_call_addr);
                                add_call(on_value_changed, invokable_call);
                            }
                        }
                    }
                }
            }
        }
    }

    let transforms = GameObject::GetComponentsInChildren(go, RectTransform::type_object(), false);
    if !transforms.this.is_null() {
        let slice = unsafe { transforms.as_slice() };
        for rt_ptr in slice {
            let rt = *rt_ptr;
            if rt.is_null() {
                continue;
            }
            let rt_name = unsafe { (*rt).name() };
            if rt_name == "ToggleMute" || rt_name == "ImageIcon" || rt_name == "Line" {
                Transform::SetParent(rt, null_mut(), false);
                let rt_go = unsafe { (*rt).game_object() };
                if !rt_go.is_null() {
                    Object::Destroy(rt_go);
                }
            } else if rt_name == "Slider" {
                RectTransform::set_sizeDelta(rt, Vector2_t { x: 460.0, y: 24.0 });
                let original_pos = RectTransform::get_anchoredPosition(rt);
                RectTransform::set_anchoredPosition(rt, Vector2_t { x: original_pos.x + 60.0, y: original_pos.y });
            }
        }
    }

    let container = create_empty_game_object(syms);
    if container.is_null() {
        return null_mut();
    }
    Object::set_name(container, name.to_il2cpp_string());

    let container_rt = GameObject::AddComponent(container, RectTransform::type_object());
    if !container_rt.is_null() {
        RectTransform::set_sizeDelta(container_rt, Vector2_t { x: 0.0, y: 86.0 });
        RectTransform::set_pivot(container_rt, Vector2_t { x: 0.5, y: 1.0 });
        RectTransform::set_anchorMax(container_rt, Vector2_t { x: 0.0, y: 0.0 });
        RectTransform::set_anchorMin(container_rt, Vector2_t { x: 0.0, y: 0.0 });
        RectTransform::set_anchoredPosition(container_rt, Vector2_t { x: 0.0, y: 0.0 });
    }

    let vertical_layout_group = GameObject::AddComponent(container, VerticalLayoutGroup::type_object());
    if !vertical_layout_group.is_null() {
        call_set_i32(syms.vlg_set_child_alignment_addr, vertical_layout_group, 1);
        call_set_bool(syms.vlg_set_child_force_expand_width_addr, vertical_layout_group, true);
        call_set_bool(syms.vlg_set_child_control_width_addr, vertical_layout_group, true);
        LayoutGroup::set_padding(vertical_layout_group, RectOffset::new(54, 0, 0, 0));
    }

    let go_rt = unsafe { (*go).transform() };
    if !go_rt.is_null() {
        RectTransform::set_sizeDelta(go_rt, Vector2_t { x: 1000.0, y: 86.0 });
        Transform::SetParent(go_rt, container_rt, false);
    }

    container
}

fn create_option_button(
    syms: &Symbols,
    name: &str,
    title: &str,
    value_text: &str,
    callback: *mut Il2CppDelegate
) -> *mut Il2CppObject {
    let item_prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitemsimple", GameObject::type_object());
    if item_prefab.is_null() {
        return null_mut();
    }
    let go = Object::Internal_CloneSingle(item_prefab);
    if go.is_null() {
        return null_mut();
    }

    Object::set_name(go, format!("{}_simple", name).to_il2cpp_string());

    let rt = unsafe { (*go).transform() };
    if !rt.is_null() {
        RectTransform::set_anchoredPosition(rt, Vector2_t { x: 71.583984375, y: -18.0 });
    }

    let button_prefab = resources_load(syms, "ui/parts/base/buttons00", GameObject::type_object());
    if button_prefab.is_null() {
        return go;
    }
    let btn_go = Object::Internal_CloneSingle(button_prefab);
    if btn_go.is_null() {
        return go;
    }

    Object::set_name(btn_go, name.to_il2cpp_string());

    let btn_rt = unsafe { (*btn_go).transform() };
    if !btn_rt.is_null() {
        RectTransform::set_sizeDelta(btn_rt, Vector2_t { x: 167.0, y: 67.0 });
        RectTransform::set_anchoredPosition(btn_rt, Vector2_t { x: 382.5, y: 0.0 });
        if !rt.is_null() {
            Transform::SetParent(btn_rt, rt, false);
        }
    }

    let text_commons = GameObject::GetComponentsInChildren(go, TextCommon::type_object(), false);

    let t_val = array_get(&text_commons, 0);
    if !t_val.is_null() {
        Text::set_text(t_val, format!("{}: {}", title, value_text).to_il2cpp_string());
    }

    let t_title = array_get(&text_commons, 1);
    if !t_title.is_null() {
        configure_text_element(t_title, &clean_translate("config_editor.adjust"), -13.0);
        let t_rt = unsafe { (*t_title).transform() };
        if !t_rt.is_null() {
            RectTransform::set_sizeDelta(t_rt, Vector2_t { x: -13.0, y: -5.0 });
        }
    }

    let buttons = GameObject::GetComponentsInChildren(btn_go, syms.button_common_type, false);
    let button_common = array_get(&buttons, 0);
    if !button_common.is_null() {
        call_set_bool(syms.button_common_set_interactable_addr, button_common, true);
        if !callback.is_null() {
            ButtonCommon::SetOnClick(button_common, callback);
        }
    }

    go
}

fn set_button_option_value(name: &str, title: &str, value_text: &str) {
    let go = find_game_object(&format!("{}_simple", name));
    if go.is_null() {
        return;
    }
    let text_commons = GameObject::GetComponentsInChildren(go, TextCommon::type_object(), false);
    let t_val = array_get(&text_commons, 0);
    if !t_val.is_null() {
        Text::set_text(t_val, format!("{}: {}", title, value_text).to_il2cpp_string());
    }
}

fn open_select_option_dialog(
    syms: &Symbols,
    title: &str,
    options: Vec<String>,
    selected_index: i32,
    on_select: Box<dyn Fn(i32) + Send + Sync + 'static>
) {
    if let Ok(mut guard) = OPTION_SELECTED_CALLBACK.lock() {
        *guard = Some(on_select);
    }

    let dialog_data = Data::new();
    if dialog_data.is_null() {
        return;
    }

    let Some(on_save) = create_unity_action(|| {
        let cb = OPTION_SELECTED_CALLBACK.lock().ok().and_then(|mut g| g.take());
        if let Some(syms) = SYMBOLS.get() {
            if let Some(val) = get_toggle_group_value_by_name(syms, "option_toggle_group_content") {
                if let Some(cb) = cb {
                    cb(val);
                }
            }
        }
    }) else {
        warn!("open_select_option_dialog: failed to create on_save delegate");
        return;
    };

    let Some(on_cancel) = create_unity_action(|| {
        if let Ok(mut guard) = OPTION_SELECTED_CALLBACK.lock() {
            *guard = None;
        }
    }) else {
        warn!("open_select_option_dialog: failed to create on_cancel delegate");
        return;
    };

    Data::SetSimpleTwoButtonMessage(
        dialog_data,
        title.to_il2cpp_string(),
        null_mut(),
        on_save as *mut _,
        TextId::from_name("Common0004"),
        TextId::from_name("Common0003"),
        on_cancel as *mut _,
        FormType::BIG_TWO_BUTTON
    );

    let (root_go, m_content) = create_dialog_scroll_root(syms);
    if root_go.is_null() || m_content.is_null() {
        warn!("open_select_option_dialog: failed to create scroll container");
        return;
    }

    let num_rows = ((options.len() as f32) / 2.0).ceil() as i32;
    RectTransform::set_sizeDelta(m_content, Vector2_t { x: 56.0, y: 150.0 * (num_rows as f32) });
    RectTransform::set_pivot(m_content, Vector2_t { x: 0.5, y: 1.0 });
    RectTransform::set_anchoredPosition(m_content, Vector2_t { x: 0.0, y: 0.0 });
    RectTransform::set_anchorMax(m_content, Vector2_t { x: 1.0, y: 1.0 });
    RectTransform::set_anchorMin(m_content, Vector2_t { x: 0.0, y: 1.0 });

    let content_game_object = unsafe { (*m_content).game_object() };
    if content_game_object.is_null() {
        return;
    }

    let grid_layout_group = GameObject::AddComponent(content_game_object, syms.grid_layout_group_type);
    if !grid_layout_group.is_null() {
        call_set_i32(syms.glg_set_child_alignment_addr, grid_layout_group, 0);
        call_set_i32(syms.glg_set_constraint_count_addr, grid_layout_group, 2);
        call_set_vec2(syms.glg_set_cell_size_addr, grid_layout_group, Vector2_t { x: 400.0, y: 100.0 });
        call_set_vec2(syms.glg_set_spacing_addr, grid_layout_group, Vector2_t { x: 34.0, y: 50.0 });
        LayoutGroup::set_padding(grid_layout_group, RectOffset::new(48, 0, 26, 0));
    }

    let toggle_group_common = GameObject::AddComponent(content_game_object, syms.toggle_group_common_type);
    Object::set_name(content_game_object, "option_toggle_group_content".to_il2cpp_string());

    let radio_prefab = resources_load(syms, "ui/parts/base/radiobuttonwithtext", GameObject::type_object());
    let mut toggles = Vec::new();

    if !radio_prefab.is_null() {
        for opt in &options {
            let radio = Object::Internal_CloneSingle(radio_prefab);
            if radio.is_null() {
                continue;
            }
            Object::set_name(radio, format!("radio_{}", opt).to_il2cpp_string());

            let text_commons = GameObject::GetComponentsInChildren(radio, TextCommon::type_object(), false);
            let t_lbl = array_get(&text_commons, 0);
            if !t_lbl.is_null() {
                Text::set_horizontalOverflow(t_lbl, 0);
                Text::set_verticalOverflow(t_lbl, 1);
                Text::set_resizeTextForBestFit(t_lbl, true);
                Text::set_resizeTextMinSize(t_lbl, 12);
                Text::set_resizeTextMaxSize(t_lbl, 34);
                let rt = unsafe { (*t_lbl).transform() };
                if !rt.is_null() {
                    let mut sz = RectTransform::get_sizeDelta(rt);
                    sz.x = 340.0;
                    sz.y = 80.0;
                    RectTransform::set_sizeDelta(rt, sz);
                }
                Text::set_text(t_lbl, opt.to_il2cpp_string());
            }

            let toggles_arr = GameObject::GetComponentsInChildren(radio, syms.toggle_common_type, false);
            let toggle = array_get(&toggles_arr, 0);
            if !toggle.is_null() {
                toggles.push(toggle);
            }

            add_to_layout(m_content, radio, SiblingMode::Last);
        }
    }

    let toggle_array = Array::new(syms.toggle_common_class, toggles.len());
    if !toggle_array.this.is_null() {
        let array_slice = unsafe { toggle_array.as_slice() };
        for (i, &t) in toggles.iter().enumerate() {
            if let Some(slot) = array_slice.get_mut(i) {
                *slot = t;
            }
        }
    }

    if !toggle_group_common.is_null() {
        if syms.set_toggle_array_addr != 0 {
            unsafe {
                let set_toggle_array: extern "C" fn(*mut Il2CppObject, *mut Il2CppArray) =
                    std::mem::transmute(syms.set_toggle_array_addr);
                set_toggle_array(toggle_group_common, toggle_array.this);
            }
        }
        call_set_i32(syms.set_toggle_on_addr, toggle_group_common, selected_index);
        if syms.toggle_group_awake_addr != 0 {
            unsafe {
                let awake: extern "C" fn(*mut Il2CppObject) = std::mem::transmute(syms.toggle_group_awake_addr);
                awake(toggle_group_common);
            }
        }
    }

    configure_dialog_data(syms, dialog_data, root_go);
    DialogManager::PushDialog(dialog_data);
}

macro_rules! add_enum_option {
    ($syms:expr, $parent_rt:expr, $name:expr, $translate_key:expr, $opts_expr:expr, $static_var:ident) => {
        {
            let opts: Vec<String> = $opts_expr;
            let idx = $static_var.load(Ordering::Relaxed);
            let label = usize::try_from(idx)
                .ok()
                .and_then(|i| opts.get(i))
                .cloned()
                .unwrap_or_default();
            if let Some(delegate) = create_unity_action(|| {
                let Some(syms) = SYMBOLS.get() else {
                    return;
                };
                let title = clean_translate($translate_key);
                let title_clone = title.clone();
                let opts: Vec<String> = $opts_expr;
                let current = $static_var.load(Ordering::Relaxed);
                open_select_option_dialog(
                    syms,
                    &title,
                    opts,
                    current,
                    Box::new(move |val| {
                        $static_var.store(val, Ordering::Relaxed);
                        let labels: Vec<String> = $opts_expr;
                        let new_label = usize::try_from(val)
                            .ok()
                            .and_then(|i| labels.get(i))
                            .map(String::as_str)
                            .unwrap_or("");
                        set_button_option_value($name, &title_clone, new_label);
                    })
                );
            }) {
                let btn = create_option_button($syms, $name, &clean_translate($translate_key), &label, delegate);
                if !btn.is_null() {
                    add_to_layout($parent_rt, btn, SiblingMode::Last);
                }
            } else {
                warn!("add_enum_option: failed to create delegate for {}", $name);
            }
        }
    };
}

fn add_category_title(syms: &Symbols, parent_rt: *mut Il2CppObject, key: &str) {
    let title = create_option_title(syms, &format!("{} Settings", clean_translate(key)));
    if !title.is_null() {
        add_to_layout(parent_rt, title, SiblingMode::Last);
    }
}

fn add_toggle(syms: &Symbols, parent_rt: *mut Il2CppObject, name: &str, key: &str, is_on: bool) {
    let t = create_option_toggle(syms, name, &clean_translate(key), is_on);
    if !t.is_null() {
        add_to_layout(parent_rt, t, SiblingMode::Last);
    }
}

fn add_slider(
    syms: &Symbols,
    parent_rt: *mut Il2CppObject,
    name: &str,
    key: &str,
    value: f32,
    min: f32,
    max: f32,
    whole_numbers: bool
) {
    let s = create_option_slider(syms, name, &clean_translate(key), value, min, max, whole_numbers);
    if !s.is_null() {
        add_to_layout(parent_rt, s, SiblingMode::Last);
    }
}

#[cfg(target_os = "windows")]
fn add_2toggle(
    syms: &Symbols,
    parent_rt: *mut Il2CppObject,
    name: &str,
    key: &str,
    opt1_key: &str,
    opt2_key: &str,
    selected_index: i32
) {
    let t = create_option_2toggle(
        syms,
        name,
        &clean_translate(key),
        &clean_translate(opt1_key),
        &clean_translate(opt2_key),
        selected_index
    );
    if !t.is_null() {
        add_to_layout(parent_rt, t, SiblingMode::Last);
    }
}

#[cfg(target_os = "windows")]
fn add_3toggle(
    syms: &Symbols,
    parent_rt: *mut Il2CppObject,
    name: &str,
    key: &str,
    opt1_key: &str,
    opt2_key: &str,
    opt3_key: &str,
    selected_index: i32
) {
    let t = create_option_3toggle(
        syms,
        name,
        &clean_translate(key),
        &clean_translate(opt1_key),
        &clean_translate(opt2_key),
        &clean_translate(opt3_key),
        selected_index
    );
    if !t.is_null() {
        add_to_layout(parent_rt, t, SiblingMode::Last);
    }
}

fn init_settings_dialog_layout(syms: &Symbols, parent_rt: *mut Il2CppObject) {
    let hachimi = Hachimi::instance();
    let config = hachimi.config.load();

    #[cfg(target_os = "windows")]
    {
        let vsync_idx = match config.windows.vsync_count {
            -1 => 0,
            0 => 1,
            1 => 2,
            2 => 3,
            3 => 4,
            4 => 5,
            _ => 0,
        };
        SELECTED_VSYNC.store(vsync_idx, Ordering::Relaxed);
    }

    // general settings
    add_category_title(syms, parent_rt, "config_editor.general_tab");

    {
        use crate::core::hachimi::Language;
        let lang_idx = i32::try_from(config.language.to_index()).unwrap_or(0);
        SELECTED_LANGUAGE.store(lang_idx, Ordering::Relaxed);
        add_enum_option!(
            syms,
            parent_rt,
            "hachimi_language",
            "config_editor.language",
            Language::CHOICES.iter().map(|(_, name)| (*name).to_string()).collect::<Vec<_>>(),
            SELECTED_LANGUAGE
        );
    }

    add_toggle(syms, parent_rt, "hachimi_disable_translations", "config_editor.disable_translations", config.disable_translations);
    add_toggle(syms, parent_rt, "hachimi_auto_translate_stories", "config_editor.auto_translate_stories", config.auto_translate_stories);
    add_toggle(syms, parent_rt, "hachimi_auto_translate_localize", "config_editor.auto_translate_ui", config.auto_translate_localize);
    add_toggle(syms, parent_rt, "hachimi_translator_mode", "config_editor.translator_mode", config.translator_mode);
    add_toggle(syms, parent_rt, "hachimi_lazy_translation_updates", "config_editor.lazy_translation_updates", config.lazy_translation_updates);
    add_toggle(syms, parent_rt, "hachimi_disable_auto_update_check", "config_editor.disable_auto_update_check", config.disable_auto_update_check);
    add_toggle(syms, parent_rt, "hachimi_disable_gui", "config_editor.disable_overlay", config.disable_gui);
    add_toggle(syms, parent_rt, "hachimi_apply_atlas_workaround", "config_editor.apply_atlas_workaround", config.apply_atlas_workaround);
    add_toggle(syms, parent_rt, "hachimi_disable_outdated_asset_notif", "config_editor.disable_outdated_asset_notif", config.disable_outdated_asset_notif);
    add_toggle(syms, parent_rt, "hachimi_skip_first_time_setup", "config_editor.skip_first_time_setup", config.skip_first_time_setup);

    add_slider(syms, parent_rt, "hachimi_gui_scale", "config_editor.gui_scale", config.gui_scale * 100.0, 25.0, 200.0, true);

    #[cfg(target_os = "windows")]
    {
        add_toggle(syms, parent_rt, "hachimi_discord_rpc", "config_editor.discord_rpc", config.windows.discord_rpc);
        add_slider(syms, parent_rt, "hachimi_gui_landscape_ratio", "config_editor.gui_landscape_ratio", config.windows.gui_landscape_ratio * 100.0, 25.0, 100.0, true);
    }

    // graphics settings
    add_category_title(syms, parent_rt, "config_editor.graphics_tab");

    let current_fps = config.target_fps.unwrap_or(30) as f32;
    add_slider(syms, parent_rt, "hachimi_target_fps", "config_editor.target_fps", current_fps, 30.0, 240.0, true);
    add_slider(syms, parent_rt, "hachimi_ui_scale", "config_editor.ui_scale", config.ui_scale * 10.0, 1.0, 100.0, false);
    add_slider(syms, parent_rt, "hachimi_ui_animation_scale", "config_editor.ui_animation_scale", config.ui_animation_scale * 10.0, 1.0, 100.0, false);
    add_slider(syms, parent_rt, "hachimi_render_scale", "config_editor.render_scale", config.render_scale * 10.0, 1.0, 100.0, false);
    add_slider(syms, parent_rt, "hachimi_virtual_res_mult", "config_editor.virtual_resolution_multiplier", config.virtual_res_mult * 10.0, 10.0, 40.0, false);

    let msaa_idx = match config.msaa {
        MsaaQuality::Disabled => 0,
        MsaaQuality::_2x => 1,
        MsaaQuality::_4x => 2,
        MsaaQuality::_8x => 3,
    };
    SELECTED_MSAA.store(msaa_idx, Ordering::Relaxed);
    add_enum_option!(
        syms,
        parent_rt,
        "hachimi_msaa",
        "config_editor.msaa",
        vec!["Disabled".to_string(), "2x".to_string(), "4x".to_string(), "8x".to_string()],
        SELECTED_MSAA
    );

    let aniso_idx = match config.aniso_level {
        AnisoLevel::Default => 0,
        AnisoLevel::_2x => 1,
        AnisoLevel::_4x => 2,
        AnisoLevel::_8x => 3,
        AnisoLevel::_16x => 4,
    };
    SELECTED_ANISO.store(aniso_idx, Ordering::Relaxed);
    add_enum_option!(
        syms,
        parent_rt,
        "hachimi_aniso_level",
        "config_editor.aniso_level",
        vec!["Default".to_string(), "2x".to_string(), "4x".to_string(), "8x".to_string(), "16x".to_string()],
        SELECTED_ANISO
    );

    let shadow_idx = match config.shadow_resolution {
        ShadowResolution::Default => 0,
        ShadowResolution::_256 => 1,
        ShadowResolution::_512 => 2,
        ShadowResolution::_1024 => 3,
        ShadowResolution::_2048 => 4,
        ShadowResolution::_4096 => 5,
    };
    SELECTED_SHADOW_RES.store(shadow_idx, Ordering::Relaxed);
    add_enum_option!(
        syms,
        parent_rt,
        "hachimi_shadow_resolution",
        "config_editor.shadow_resolution",
        vec!["Default".to_string(), "256".to_string(), "512".to_string(), "1024".to_string(), "2048".to_string(), "4096".to_string()],
        SELECTED_SHADOW_RES
    );

    let gq_idx = match config.graphics_quality {
        GraphicsQuality::Default => 0,
        GraphicsQuality::Toon1280 => 1,
        GraphicsQuality::Toon1280x2 => 2,
        GraphicsQuality::Toon1280x4 => 3,
        GraphicsQuality::ToonFull => 4,
        GraphicsQuality::Max => 5,
    };
    SELECTED_GRAPHICS_QUALITY.store(gq_idx, Ordering::Relaxed);
    add_enum_option!(
        syms,
        parent_rt,
        "hachimi_graphics_quality",
        "config_editor.graphics_quality",
        vec!["Default".to_string(), "Toon1280".to_string(), "Toon1280x2".to_string(), "Toon1280x4".to_string(), "ToonFull".to_string(), "Max".to_string()],
        SELECTED_GRAPHICS_QUALITY
    );

    #[cfg(target_os = "windows")]
    {
        add_toggle(syms, parent_rt, "hachimi_auto_full_screen", "config_editor.auto_full_screen", config.windows.auto_full_screen);

        let fs_mode_val = match config.windows.full_screen_mode {
            FullScreenMode::ExclusiveFullScreen => 0,
            FullScreenMode::FullScreenWindow => 1,
        };
        add_2toggle(
            syms,
            parent_rt,
            "hachimi_full_screen_mode",
            "config_editor.full_screen_mode",
            "config_editor.full_screen_mode_exclusive",
            "config_editor.full_screen_mode_borderless",
            fs_mode_val
        );

        add_toggle(syms, parent_rt, "hachimi_block_minimize_in_full_screen", "config_editor.block_minimize_in_full_screen", config.windows.block_minimize_in_full_screen);

        let res_scaling_val = match config.windows.resolution_scaling {
            ResolutionScaling::Default => 0,
            ResolutionScaling::ScaleToScreenSize => 1,
            ResolutionScaling::ScaleToWindowSize => 2,
        };
        add_3toggle(
            syms,
            parent_rt,
            "hachimi_resolution_scaling",
            "config_editor.resolution_scaling",
            "config_editor.resolution_scaling_default",
            "config_editor.resolution_scaling_ssize",
            "config_editor.resolution_scaling_wsize",
            res_scaling_val
        );

        add_toggle(syms, parent_rt, "hachimi_window_always_on_top", "config_editor.window_always_on_top", config.windows.window_always_on_top);

        add_enum_option!(
            syms,
            parent_rt,
            "hachimi_vsync_count",
            "config_editor.vsync",
            vec![
                clean_translate("default"),
                clean_translate("off"),
                clean_translate("on"),
                "1/2".to_string(),
                "1/3".to_string(),
                "1/4".to_string(),
            ],
            SELECTED_VSYNC
        );
    }

    // gameplay settings
    add_category_title(syms, parent_rt, "config_editor.gameplay_tab");

    add_slider(syms, parent_rt, "hachimi_story_choice_auto_select_delay", "config_editor.story_choice_auto_select_delay", config.story_choice_auto_select_delay * 10.0, 1.0, 100.0, false);
    add_slider(syms, parent_rt, "hachimi_story_tcps_multiplier", "config_editor.story_text_speed_multiplier", config.story_tcps_multiplier * 10.0, 1.0, 100.0, false);
    add_toggle(syms, parent_rt, "hachimi_force_allow_dynamic_camera", "config_editor.force_allow_dynamic_camera", config.force_allow_dynamic_camera);
    add_toggle(syms, parent_rt, "hachimi_live_theater_allow_same_chara", "config_editor.live_theater_allow_same_chara", config.live_theater_allow_same_chara);
    add_toggle(syms, parent_rt, "hachimi_disable_skill_name_translation", "config_editor.disable_skill_name_translation", config.disable_skill_name_translation);

    let physics_idx = match config.physics_update_mode {
        None => 0,
        Some(SpringUpdateMode::ModeNormal) => 1,
        Some(SpringUpdateMode::Mode60FPS) => 2,
        Some(SpringUpdateMode::SkipFrame) => 3,
        Some(SpringUpdateMode::SkipFramePostAlways) => 4,
    };
    SELECTED_PHYSICS_MODE.store(physics_idx, Ordering::Relaxed);
    add_enum_option!(
        syms,
        parent_rt,
        "hachimi_physics_update_mode",
        "config_editor.physics_update_mode",
        vec!["Default".to_string(), "Normal".to_string(), "60FPS".to_string(), "SkipFrame".to_string(), "SkipFramePostAlways".to_string()],
        SELECTED_PHYSICS_MODE
    );

    let bgseason_idx = match config.homescreen_bgseason {
        BgSeason::None => 0,
        BgSeason::Spring => 1,
        BgSeason::Summer => 2,
        BgSeason::Fall => 3,
        BgSeason::Winter => 4,
        BgSeason::CherryBlossom => 5,
    };
    SELECTED_BG_SEASON.store(bgseason_idx, Ordering::Relaxed);
    add_enum_option!(
        syms,
        parent_rt,
        "hachimi_homescreen_bgseason",
        "config_editor.homescreen_bgseason",
        vec!["None".to_string(), "Spring".to_string(), "Summer".to_string(), "Fall".to_string(), "Winter".to_string(), "CherryBlossom".to_string()],
        SELECTED_BG_SEASON
    );

    add_toggle(syms, parent_rt, "hachimi_hide_ingame_ui_hotkey", "config_editor.hide_ingame_ui_hotkey", config.hide_ingame_ui_hotkey);

    // advanced settings
    add_category_title(syms, parent_rt, "config_editor.advanced_tab");

    add_toggle(syms, parent_rt, "hachimi_debug_mode", "config_editor.debug_mode", config.debug_mode);
    add_toggle(syms, parent_rt, "hachimi_text_debug", "config_editor.text_debug", config.text_debug);
    add_toggle(syms, parent_rt, "hachimi_text_log", "config_editor.text_log", config.text_log);
    add_toggle(syms, parent_rt, "hachimi_text_property_dump", "config_editor.text_property_dump", config.text_property_dump);
    add_toggle(syms, parent_rt, "hachimi_text_localize_dump", "config_editor.text_localize_dump", config.text_localize_dump);
    add_toggle(syms, parent_rt, "hachimi_text_position_debug", "config_editor.text_position_debug", config.text_position_debug);
    add_toggle(syms, parent_rt, "hachimi_text_path_debug", "config_editor.text_path_debug", config.text_path_debug);
    add_toggle(syms, parent_rt, "hachimi_enable_file_logging", "config_editor.enable_file_logging", config.enable_file_logging);
    add_toggle(syms, parent_rt, "hachimi_enable_ipc", "config_editor.enable_ipc", config.enable_ipc);
    add_toggle(syms, parent_rt, "hachimi_ipc_listen_all", "config_editor.ipc_listen_all", config.ipc_listen_all);
    add_toggle(syms, parent_rt, "hachimi_ipv4_only", "config_editor.ipv4_only", config.ipv4_only);
}

fn open_hachimi_settings_dialog() {
    let Some(syms) = SYMBOLS.get() else {
        return;
    };
    //info!("open_hachimi_settings_dialog: opening settings dialog");
    let dialog_data = Data::new();
    if dialog_data.is_null() {
        warn!("open_hachimi_settings_dialog: dialog data initialization allocated a NULL reference");
        return;
    }

    let Some(on_cancel) = create_unity_action(|| {}) else {
        warn!("open_hachimi_settings_dialog: failed to create on_cancel delegate");
        return;
    };

    let Some(on_save) = create_unity_action(|| {
        let Some(syms) = SYMBOLS.get() else {
            return;
        };
        let hachimi = Hachimi::instance();
        let mut config = hachimi.config.load().as_ref().clone();

        {
            use crate::core::hachimi::Language;
            if let Ok(lang_idx) = usize::try_from(SELECTED_LANGUAGE.load(Ordering::Relaxed)) {
                let lang = Language::from_index(lang_idx);
                config.language = lang;
                lang.set_locale();
            }
        }

        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_disable_translations") {
            config.disable_translations = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_auto_translate_stories") {
            config.auto_translate_stories = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_auto_translate_localize") {
            config.auto_translate_localize = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_translator_mode") {
            config.translator_mode = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_lazy_translation_updates") {
            config.lazy_translation_updates = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_disable_auto_update_check") {
            config.disable_auto_update_check = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_disable_gui") {
            config.disable_gui = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_apply_atlas_workaround") {
            config.apply_atlas_workaround = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_disable_outdated_asset_notif") {
            config.disable_outdated_asset_notif = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_skip_first_time_setup") {
            config.skip_first_time_setup = val;
        }
        if let Some(val) = get_slider_value_by_name(syms, "hachimi_gui_scale") {
            config.gui_scale = val / 100.0;
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(val) = get_toggle_value_by_name(syms, "hachimi_discord_rpc") {
                config.windows.discord_rpc = val;
            }
            if let Some(val) = get_slider_value_by_name(syms, "hachimi_gui_landscape_ratio") {
                config.windows.gui_landscape_ratio = val / 100.0;
            }
        }

        if let Some(val) = get_slider_value_by_name(syms, "hachimi_target_fps") {
            let fps = val.round() as i32;
            config.target_fps = if fps <= 30 { None } else { Some(fps) };
        }
        if let Some(val) = get_slider_value_by_name(syms, "hachimi_ui_scale") {
            config.ui_scale = val / 10.0;
        }
        if let Some(val) = get_slider_value_by_name(syms, "hachimi_ui_animation_scale") {
            config.ui_animation_scale = val / 10.0;
        }
        if let Some(val) = get_slider_value_by_name(syms, "hachimi_render_scale") {
            config.render_scale = val / 10.0;
        }
        if let Some(val) = get_slider_value_by_name(syms, "hachimi_virtual_res_mult") {
            config.virtual_res_mult = val / 10.0;
        }
        config.msaa = match SELECTED_MSAA.load(Ordering::Relaxed) {
            1 => MsaaQuality::_2x,
            2 => MsaaQuality::_4x,
            3 => MsaaQuality::_8x,
            _ => MsaaQuality::Disabled,
        };
        config.aniso_level = match SELECTED_ANISO.load(Ordering::Relaxed) {
            1 => AnisoLevel::_2x,
            2 => AnisoLevel::_4x,
            3 => AnisoLevel::_8x,
            4 => AnisoLevel::_16x,
            _ => AnisoLevel::Default,
        };
        config.shadow_resolution = match SELECTED_SHADOW_RES.load(Ordering::Relaxed) {
            1 => ShadowResolution::_256,
            2 => ShadowResolution::_512,
            3 => ShadowResolution::_1024,
            4 => ShadowResolution::_2048,
            5 => ShadowResolution::_4096,
            _ => ShadowResolution::Default,
        };
        config.graphics_quality = match SELECTED_GRAPHICS_QUALITY.load(Ordering::Relaxed) {
            1 => GraphicsQuality::Toon1280,
            2 => GraphicsQuality::Toon1280x2,
            3 => GraphicsQuality::Toon1280x4,
            4 => GraphicsQuality::ToonFull,
            5 => GraphicsQuality::Max,
            _ => GraphicsQuality::Default,
        };
        #[cfg(target_os = "windows")]
        {
            if let Some(val) = get_toggle_value_by_name(syms, "hachimi_auto_full_screen") {
                config.windows.auto_full_screen = val;
            }
            if let Some(val) = get_toggle_group_value_by_name(syms, "hachimi_full_screen_mode") {
                config.windows.full_screen_mode = match val {
                    0 => FullScreenMode::ExclusiveFullScreen,
                    _ => FullScreenMode::FullScreenWindow,
                };
            }
            if let Some(val) = get_toggle_value_by_name(syms, "hachimi_block_minimize_in_full_screen") {
                config.windows.block_minimize_in_full_screen = val;
            }
            if let Some(val) = get_toggle_group_value_by_name(syms, "hachimi_resolution_scaling") {
                config.windows.resolution_scaling = match val {
                    1 => ResolutionScaling::ScaleToScreenSize,
                    2 => ResolutionScaling::ScaleToWindowSize,
                    _ => ResolutionScaling::Default,
                };
            }
            if let Some(val) = get_toggle_value_by_name(syms, "hachimi_window_always_on_top") {
                config.windows.window_always_on_top = val;
            }
            config.windows.vsync_count = match SELECTED_VSYNC.load(Ordering::Relaxed) {
                0 => -1,
                1 => 0,
                2 => 1,
                3 => 2,
                4 => 3,
                5 => 4,
                _ => -1,
            };
        }

        if let Some(val) = get_slider_value_by_name(syms, "hachimi_story_choice_auto_select_delay") {
            config.story_choice_auto_select_delay = val / 10.0;
        }
        if let Some(val) = get_slider_value_by_name(syms, "hachimi_story_tcps_multiplier") {
            config.story_tcps_multiplier = val / 10.0;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_force_allow_dynamic_camera") {
            config.force_allow_dynamic_camera = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_live_theater_allow_same_chara") {
            config.live_theater_allow_same_chara = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_disable_skill_name_translation") {
            config.disable_skill_name_translation = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_hide_ingame_ui_hotkey") {
            config.hide_ingame_ui_hotkey = val;
        }
        config.physics_update_mode = match SELECTED_PHYSICS_MODE.load(Ordering::Relaxed) {
            1 => Some(SpringUpdateMode::ModeNormal),
            2 => Some(SpringUpdateMode::Mode60FPS),
            3 => Some(SpringUpdateMode::SkipFrame),
            4 => Some(SpringUpdateMode::SkipFramePostAlways),
            _ => None,
        };
        config.homescreen_bgseason = match SELECTED_BG_SEASON.load(Ordering::Relaxed) {
            1 => BgSeason::Spring,
            2 => BgSeason::Summer,
            3 => BgSeason::Fall,
            4 => BgSeason::Winter,
            5 => BgSeason::CherryBlossom,
            _ => BgSeason::None,
        };

        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_debug_mode") {
            config.debug_mode = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_enable_file_logging") {
            config.enable_file_logging = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_enable_ipc") {
            config.enable_ipc = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_ipv4_only") {
            config.ipv4_only = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_ipc_listen_all") {
            config.ipc_listen_all = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_text_debug") {
            config.text_debug = val;
            if !val {
                config.text_log = false;
                config.text_property_dump = false;
                config.text_localize_dump = false;
                config.text_position_debug = false;
                config.text_path_debug = false;
            }
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_text_log") {
            config.text_log = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_text_property_dump") {
            config.text_property_dump = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_text_localize_dump") {
            config.text_localize_dump = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_text_position_debug") {
            config.text_position_debug = val;
        }
        if let Some(val) = get_toggle_value_by_name(syms, "hachimi_text_path_debug") {
            config.text_path_debug = val;
        }

        if let Err(e) = hachimi.save_config(&config) {
            error!("on_save: failed to save config: {}", e);
        }
        hachimi.config.store(std::sync::Arc::new(config));
    }) else {
        warn!("open_hachimi_settings_dialog: failed to create on_save delegate");
        return;
    };

    Data::SetSimpleTwoButtonMessage(
        dialog_data,
        clean_translate("config_editor.hachimi_settings").to_il2cpp_string(),
        null_mut(),
        on_save as *mut _,
        TextId::from_name("Common0004"),
        TextId::from_name("Common0261"),
        on_cancel as *mut _,
        FormType::BIG_TWO_BUTTON
    );

    let (root_go, m_content) = create_dialog_scroll_root(syms);
    if root_go.is_null() || m_content.is_null() {
        warn!("open_hachimi_settings_dialog: failed to create scroll container");
        return;
    }

    RectTransform::set_sizeDelta(m_content, Vector2_t { x: 56.0, y: 0.0 });
    RectTransform::set_pivot(m_content, Vector2_t { x: 0.5, y: 1.0 });
    RectTransform::set_anchoredPosition(m_content, Vector2_t { x: 0.0, y: 0.0 });
    RectTransform::set_anchorMax(m_content, Vector2_t { x: 1.0, y: 1.0 });
    RectTransform::set_anchorMin(m_content, Vector2_t { x: 0.0, y: 1.0 });

    let content_game_object = unsafe { (*m_content).game_object() };
    if content_game_object.is_null() {
        return;
    }

    let vertical_layout_group = GameObject::AddComponent(content_game_object, VerticalLayoutGroup::type_object());
    if !vertical_layout_group.is_null() {
        call_set_i32(syms.vlg_set_child_alignment_addr, vertical_layout_group, 1);
        call_set_bool(syms.vlg_set_child_force_expand_width_addr, vertical_layout_group, true);
        call_set_bool(syms.vlg_set_child_control_width_addr, vertical_layout_group, true);
        HorizontalOrVerticalLayoutGroup::set_childControlHeight(vertical_layout_group, false);
        HorizontalOrVerticalLayoutGroup::set_childForceExpandHeight(vertical_layout_group, false);
        call_set_f32(syms.vlg_set_spacing_addr, vertical_layout_group, 2.0);
        LayoutGroup::set_padding(vertical_layout_group, RectOffset::new(0, 0, -20, 16));
    }

    init_settings_dialog_layout(syms, m_content);
    LayoutRebuilder::ForceRebuildLayoutImmediate(m_content);

    if !syms.fitter_type.is_null() {
        let content_size_fitter = GameObject::AddComponent(content_game_object, syms.fitter_type);
        if !content_size_fitter.is_null() {
            if !syms.fitter_layout_field.is_null() && !vertical_layout_group.is_null() {
                set_field_object_value(content_size_fitter, syms.fitter_layout_field, vertical_layout_group);
            }
            if syms.fitter_set_size_addr != 0 {
                unsafe {
                    let set_size: extern "C" fn(*mut Il2CppObject) = std::mem::transmute(syms.fitter_set_size_addr);
                    set_size(content_size_fitter);
                }
            }
        }
    }

    configure_dialog_data(syms, dialog_data, root_go);
    DialogManager::PushDialog(dialog_data);
    //info!("open_hachimi_settings_dialog: settings dialog pushed successfully");
}

fn init_option_layout(syms: &Symbols, parent_rt: *mut Il2CppObject) {
    let title_prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitemtitle", GameObject::type_object());
    if !title_prefab.is_null() {
        let title_item = Object::Internal_CloneSingle(title_prefab);
        if !title_item.is_null() {
            let title_text = set_first_text_child(title_item, &clean_translate("config_editor.hachimi_settings"));
            set_banner_height(title_text, 30.0);
            add_to_layout(parent_rt, title_item, SiblingMode::First);
        }
    }

    let button_prefab = resources_load(syms, "ui/parts/outgame/option/partsoptionitembutton", GameObject::type_object());
    if !button_prefab.is_null() {
        let button_item = Object::Internal_CloneSingle(button_prefab);
        if !button_item.is_null() {
            let open_settings_text = set_first_text_child(
                button_item,
                &clean_translate("config_editor.open_settings")
            );
            if !open_settings_text.is_null() {
                Text::set_resizeTextForBestFit(open_settings_text, true);
                Text::set_resizeTextMaxSize(open_settings_text, 32);
                let text_rt = unsafe { (*open_settings_text).transform() };
                if !text_rt.is_null() {
                    RectTransform::set_sizeDelta(text_rt, Vector2_t { x: 370.0, y: 54.0 });
                    let mut pos = RectTransform::get_anchoredPosition(text_rt);
                    pos.y = 3.49799;
                    RectTransform::set_anchoredPosition(text_rt, pos);
                }
            }

            let buttons = GameObject::GetComponentsInChildren(button_item, syms.button_common_type, false);
            let button_common = array_get(&buttons, 0);
            if !button_common.is_null() {
                let btn_rt = unsafe { (*button_common).transform() };
                if !btn_rt.is_null() {
                    RectTransform::set_sizeDelta(btn_rt, Vector2_t { x: 400.0, y: 62.0 });
                }
                call_set_bool(syms.button_common_set_interactable_addr, button_common, true);
                if let Some(del) = create_unity_action(|| {
                    open_hachimi_settings_dialog();
                }) {
                    ButtonCommon::SetOnClick(button_common, del);
                } else {
                    warn!("init_option_layout: failed to create open_settings delegate");
                }
            }
            add_to_layout(parent_rt, button_item, SiblingMode::Second);
        }
    }
}

pub fn on_clone_dialog(cloned: *mut Il2CppObject) {
    let Some(syms) = SYMBOLS.get() else {
        return;
    };
    if cloned.is_null() {
        warn!("on_clone_dialog: cloned object is null");
        return;
    }
    if syms.dialog_option_home_type.is_null() || syms.option_page_basic_setting_field.is_null() {
        warn!("on_clone_dialog: DialogOptionHome type or _optionPageBasicSetting field not resolved");
        return;
    }

    let dialog = GameObject::GetComponent(cloned, syms.dialog_option_home_type);
    if dialog.is_null() {
        warn!("on_clone_dialog: dialog component is null");
        return;
    }

    let mut basic_setting: *mut Il2CppObject = null_mut();
    il2cpp_field_get_value(
        dialog,
        syms.option_page_basic_setting_field,
        &mut basic_setting as *mut _ as *mut _
    );
    if basic_setting.is_null() {
        warn!("on_clone_dialog: basic_setting instance is null");
        return;
    }

    let basic_setting_go = unsafe { (*basic_setting).game_object() };
    if basic_setting_go.is_null() {
        warn!("on_clone_dialog: basic_setting_go is null");
        return;
    }

    GameObject::SetActive(basic_setting_go, true);

    let rect_transforms = GameObject::GetComponentsInChildren(basic_setting_go, RectTransform::type_object(), false);
    let mut found_content = false;
    if !rect_transforms.this.is_null() {
        let slice = unsafe { rect_transforms.as_slice() };
        for rt_ptr in slice {
            let rt = *rt_ptr;
            if !rt.is_null() {
                let name = unsafe { (*rt).name() };
                if name == "Content" {
                    init_option_layout(syms, rt);
                    found_content = true;
                    break;
                }
            }
        }
    }
    if !found_content {
        warn!("on_clone_dialog: Failed to locate 'Content' RectTransform in layout children.");
    }
}

fn init_symbols(umamusume: *const Il2CppImage, dialog_option_home_class: *mut Il2CppClass) -> Option<Symbols> {
    let core_module = get_assembly_image(c"UnityEngine.CoreModule.dll")
        .map_err(|e| warn!("DialogOptionHome: missing UnityEngine.CoreModule.dll: {}", e))
        .ok()?;
    let ui_module = get_assembly_image(c"UnityEngine.UI.dll")
        .map_err(|e| warn!("DialogOptionHome: missing UnityEngine.UI.dll: {}", e))
        .ok()?;
    let mscorlib = get_assembly_image(c"mscorlib.dll")
        .map_err(|e| warn!("DialogOptionHome: missing mscorlib.dll: {}", e))
        .ok()?;

    let resources_class = get_class(core_module, c"UnityEngine", c"Resources").ok()?;
    let toggle_switch_class = get_class(umamusume, c"Gallop", c"PartsOnOffToggleSwitch").ok()?;
    let slider_common_class = get_class(umamusume, c"Gallop", c"SliderCommon").ok()?;
    let toggle_group_common_class = get_class(umamusume, c"Gallop", c"ToggleGroupCommon").ok()?;
    let slider_class = get_class(ui_module, c"UnityEngine.UI", c"Slider").ok()?;
    let option_sound_volume_slider_class = get_class(umamusume, c"Gallop", c"OptionSoundVolumeSlider").ok()?;
    let scroll_rect_common_class = get_class(umamusume, c"Gallop", c"ScrollRectCommon").ok()?;
    let vertical_layout_group_class = get_class(ui_module, c"UnityEngine.UI", c"VerticalLayoutGroup").ok()?;
    let grid_layout_group_class = get_class(ui_module, c"UnityEngine.UI", c"GridLayoutGroup").ok()?;
    let toggle_common_class = get_class(umamusume, c"Gallop", c"ToggleCommon").ok()?;
    let button_common_class = get_class(umamusume, c"Gallop", c"ButtonCommon").ok()?;

    let unity_action_1_class = get_class(core_module, c"UnityEngine.Events", c"UnityAction`1").ok()?;
    let invokable_call_1_class = get_class(core_module, c"UnityEngine.Events", c"InvokableCall`1").ok()?;
    let single_class = get_class(mscorlib, c"System", c"Single").ok()?;

    let unity_action_1_type_obj = get_type_object_for_class(unity_action_1_class);
    let invokable_call_1_type_obj = get_type_object_for_class(invokable_call_1_class);
    let single_type_obj = get_type_object_for_class(single_class);

    let unity_action_1_single_class = get_generic_class(mscorlib, unity_action_1_type_obj, single_type_obj);
    let invokable_call_1_single_class = get_generic_class(mscorlib, invokable_call_1_type_obj, single_type_obj);
    if unity_action_1_single_class.is_null() || invokable_call_1_single_class.is_null() {
        warn!("DialogOptionHome: failed to construct generic UnityAction<float>/InvokableCall<float>");
        return None;
    }

    let invokable_call_delegate_field =
        il2cpp_class_get_field_from_name(invokable_call_1_single_class, c"Delegate".as_ptr());
    let option_page_basic_setting_field =
        il2cpp_class_get_field_from_name(dialog_option_home_class, c"_optionPageBasicSetting".as_ptr());
    let scroll_rect_m_viewport_field =
        il2cpp_class_get_field_from_name(scroll_rect_common_class, c"m_Viewport".as_ptr());
    let scroll_rect_m_content_field =
        il2cpp_class_get_field_from_name(scroll_rect_common_class, c"m_Content".as_ptr());

    let (fitter_type, fitter_layout_field, fitter_set_size_addr) =
        match get_class(umamusume, c"Gallop", c"LayoutGroupContentSizeFitter") {
            Ok(fitter_class) => {
                let layout_field = il2cpp_class_get_field_from_name(fitter_class, c"_layout".as_ptr());
                let set_size_addr = get_method_addr(fitter_class, c"SetSize", 0);
                (get_type_object_for_class(fitter_class), layout_field, set_size_addr)
            }
            Err(_) => (null_mut(), null_mut(), 0)
        };

    let dialog_data_class = Data::class();
    let (
        dialog_data_disp_stack_field,
        dialog_data_auto_close_field,
        dialog_data_obj_parent_field,
        dialog_data_contents_obj_field
    ) = if dialog_data_class.is_null() {
        (null_mut(), null_mut(), null_mut(), null_mut())
    } else {
        let obj_parent = {
            let f = il2cpp_class_get_field_from_name(dialog_data_class, c"_objParentType".as_ptr());
            if f.is_null() {
                il2cpp_class_get_field_from_name(dialog_data_class, c"ObjParentType".as_ptr())
            } else {
                f
            }
        };
        (
            il2cpp_class_get_field_from_name(dialog_data_class, c"_dispStackType".as_ptr()),
            il2cpp_class_get_field_from_name(dialog_data_class, c"_isAutoClose".as_ptr()),
            obj_parent,
            il2cpp_class_get_field_from_name(dialog_data_class, c"ContentsObject".as_ptr())
        )
    };

    Some(Symbols {
        dialog_option_home_class,
        dialog_option_home_type: get_type_object_for_class(dialog_option_home_class),
        option_page_basic_setting_field,

        resources_load_addr: get_method_addr(resources_class, c"Load", 2),
        internal_create_go_addr: il2cpp_resolve_icall(
            c"UnityEngine.GameObject::Internal_CreateGameObject()".as_ptr()
        ),

        toggle_switch_type: get_type_object_for_class(toggle_switch_class),
        get_is_on_addr: get_method_addr(toggle_switch_class, c"get_IsOn", 0),
        toggle_switch_setup_addr: get_method_addr(toggle_switch_class, c"Setup", 2),

        slider_common_type: get_type_object_for_class(slider_common_class),
        get_slider_value_addr: get_method_addr(slider_common_class, c"get_value", 0),

        toggle_group_common_type: get_type_object_for_class(toggle_group_common_class),
        get_on_index_addr: get_method_addr(toggle_group_common_class, c"GetOnIndex", 0),
        set_toggle_on_addr: get_method_addr(toggle_group_common_class, c"SetToggleOnFromNumber", 2),
        set_toggle_array_addr: get_method_addr(toggle_group_common_class, c"set_ToggleArray", 1),
        toggle_group_awake_addr: get_method_addr(toggle_group_common_class, c"Awake", 0),

        slider_set_whole_numbers_addr: get_method_addr(slider_class, c"set_wholeNumbers", 1),
        slider_get_whole_numbers_addr: get_method_addr(slider_class, c"get_wholeNumbers", 0),
        slider_set_min_value_addr: get_method_addr(slider_class, c"set_minValue", 1),
        slider_set_max_value_addr: get_method_addr(slider_class, c"set_maxValue", 1),
        slider_set_value_addr: get_method_addr(slider_class, c"set_value", 1),
        slider_get_on_value_changed_addr: get_method_addr(slider_class, c"get_onValueChanged", 0),

        option_sound_volume_slider_type: get_type_object_for_class(option_sound_volume_slider_class),
        unity_action_1_single_class,
        invokable_call_1_single_class,
        invokable_call_delegate_field,

        scroll_rect_common_type: get_type_object_for_class(scroll_rect_common_class),
        scroll_rect_m_viewport_field,
        scroll_rect_m_content_field,

        vlg_set_child_alignment_addr: get_method_addr(vertical_layout_group_class, c"set_childAlignment", 1),
        vlg_set_child_force_expand_width_addr: get_method_addr(vertical_layout_group_class, c"set_childForceExpandWidth", 1),
        vlg_set_child_control_width_addr: get_method_addr(vertical_layout_group_class, c"set_childControlWidth", 1),
        vlg_set_spacing_addr: get_method_addr(vertical_layout_group_class, c"set_spacing", 1),

        grid_layout_group_type: get_type_object_for_class(grid_layout_group_class),
        glg_set_child_alignment_addr: get_method_addr(grid_layout_group_class, c"set_childAlignment", 1),
        glg_set_constraint_count_addr: get_method_addr(grid_layout_group_class, c"set_constraintCount", 1),
        glg_set_cell_size_addr: get_method_addr(grid_layout_group_class, c"set_cellSize", 1),
        glg_set_spacing_addr: get_method_addr(grid_layout_group_class, c"set_spacing", 1),

        toggle_common_class,
        toggle_common_type: get_type_object_for_class(toggle_common_class),

        button_common_type: get_type_object_for_class(button_common_class),
        button_common_set_interactable_addr: get_method_addr(button_common_class, c"SetInteractable", 1),

        fitter_type,
        fitter_layout_field,
        fitter_set_size_addr,

        dialog_data_disp_stack_field,
        dialog_data_auto_close_field,
        dialog_data_obj_parent_field,
        dialog_data_contents_obj_field,
    })
}

pub fn init(umamusume: *const Il2CppImage) {
    //info!("init: DialogOptionHome entry, umamusume image={:p}", umamusume);
    get_class_or_return!(umamusume, Gallop, DialogOptionHome);
    if let Some(syms) = init_symbols(umamusume, DialogOptionHome) {
        let _ = SYMBOLS.set(syms);
    }
}
