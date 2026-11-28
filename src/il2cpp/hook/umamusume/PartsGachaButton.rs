use crate::{
    core::{hachimi::UITextConfig, Hachimi, game::Region},
    il2cpp::{
        ext::{Il2CppObjectExt, StringExt},
        hook::{
            UnityEngine_CoreModule::{Behaviour, Component, GameObject, RectTransform},
            UnityEngine_UI::{ContentSizeFitter, Text as UIText},
        },
        symbols::{get_field_from_name, get_field_object_value, get_method_addr},
        types::*
    }
};

use super::{GachaExecutableUnit, PartsHorizontalTextSet};
use std::collections::HashMap;
use std::sync::Mutex;
use std::ptr::null_mut;
use once_cell::sync::Lazy;

struct CachedPosition {
    base: Vector2_t,
    last_set: Vector2_t,
}

static ORIGINAL_POSITIONS: Lazy<Mutex<HashMap<usize, CachedPosition>>> = Lazy::new(|| Mutex::new(HashMap::new()));

static mut DAILY_TEXT_SET_FIELD: *mut FieldInfo = null_mut();
static mut DRAW_COUNT_TEXT_SET_FIELD: *mut FieldInfo = null_mut();
static mut DRAW_COUNT_TEXT_FIELD: *mut FieldInfo = null_mut();
static mut EXECUTABLE_FIELD: *mut FieldInfo = null_mut();

pub fn get_dailyTextSet(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { DAILY_TEXT_SET_FIELD })
}

pub fn get_drawCountTextSet(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { DRAW_COUNT_TEXT_SET_FIELD })
}

pub fn get_drawCountText(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { DRAW_COUNT_TEXT_FIELD })
}

pub fn get_executable(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { EXECUTABLE_FIELD })
}

type SetButtonTextFn = extern "C" fn(this: *mut Il2CppObject);

type InitializeJpFn = extern "C" fn(this: *mut Il2CppObject, executable: *mut Il2CppObject, card_type: i32, ticket_counter: *mut Il2CppObject, on_success: *mut Il2CppObject, is_only_one: bool, index: i32, is_small: bool, open_dialog_type: i32);
extern "C" fn InitializeJp(this: *mut Il2CppObject, executable: *mut Il2CppObject, card_type: i32, ticket_counter: *mut Il2CppObject, on_success: *mut Il2CppObject, is_only_one: bool, index: i32, is_small: bool, open_dialog_type: i32) {
    get_orig_fn!(InitializeJp, InitializeJpFn)(this, executable, card_type, ticket_counter, on_success, is_only_one, index, is_small, open_dialog_type);

    if this.is_null() || executable.is_null() {
        return;
    }

    apply_gacha_button_config(this, executable);
}

type InitializeOtherFn = extern "C" fn(this: *mut Il2CppObject, executable: *mut Il2CppObject, card_type: i32, ticket_counter: *mut Il2CppObject, on_success: *mut Il2CppObject, is_only_one: bool, index: i32);
extern "C" fn InitializeOther(this: *mut Il2CppObject, executable: *mut Il2CppObject, card_type: i32, ticket_counter: *mut Il2CppObject, on_success: *mut Il2CppObject, is_only_one: bool, index: i32) {
    get_orig_fn!(InitializeOther, InitializeOtherFn)(this, executable, card_type, ticket_counter, on_success, is_only_one, index);

    if this.is_null() || executable.is_null() {
        return;
    }

    apply_gacha_button_config(this, executable);
}

extern "C" fn SetButtonText(this: *mut Il2CppObject) {
    get_orig_fn!(SetButtonText, SetButtonTextFn)(this);
    if this.is_null() {
        return;
    }

    let executable = get_executable(this);
    if !executable.is_null() {
        apply_gacha_button_config(this, executable);
    }
}

fn get_text_set_slice(set: *mut Il2CppObject) -> &'static [*mut Il2CppObject] {
    if set.is_null() {
        return &[];
    }
    let text_array = PartsHorizontalTextSet::get_textArray(set);
    if text_array.is_null() {
        return &[];
    }
    unsafe {
        let length = (*text_array).max_length as usize;
        std::slice::from_raw_parts(
            (*text_array).vector.as_ptr() as *const *mut Il2CppObject,
            length
        )
    }
}

fn apply_auto_layout(this: *mut Il2CppObject) {
    let daily_elements = get_text_set_slice(get_dailyTextSet(this));
    for (i, &text_obj) in daily_elements.iter().enumerate() {
        if text_obj.is_null() {
            continue;
        }
        UIText::set_fontSize(text_obj, 34);
        if i == 4 {
            UIText::set_resizeTextForBestFit(text_obj, true);
            UIText::set_resizeTextMaxSize(text_obj, 34);
            UIText::set_horizontalOverflow(text_obj, 0);
        }
    }

    let draw_elements = get_text_set_slice(get_drawCountTextSet(this));
    for (i, &text_obj) in draw_elements.iter().enumerate() {
        if text_obj.is_null() {
            continue;
        }
        match i {
            0 | 1 => {
                UIText::set_fontSize(text_obj, 34);
            }
            2 => {
                UIText::set_fontSize(text_obj, 34);
                UIText::set_resizeTextForBestFit(text_obj, true);
                UIText::set_resizeTextMaxSize(text_obj, 34);
                UIText::set_horizontalOverflow(text_obj, 0);
                let tr = Component::get_transform(text_obj);
                if !tr.is_null() {
                    RectTransform::set_sizeDelta(tr, Vector2_t { x: 100.0, y: 65.0 });
                }
            }
            3 => {
                let go = Component::get_gameObject(text_obj);
                if !go.is_null() {
                    GameObject::SetActive(go, false);
                }
            }
            _ => {}
        }
    }
}

fn apply_gacha_button_config(this: *mut Il2CppObject, executable: *mut Il2CppObject) {
    let config = &Hachimi::instance().localized_data.load().config;
    let Some(gacha_overrides) = config.gacha_buttons_override.as_ref() else {
        return;
    };

    if gacha_overrides.auto_adjust_layout && Hachimi::instance().game.region == Region::Japan {
        apply_auto_layout(this);
    }

    let button_config = select_button_config(executable, gacha_overrides);
    let Some((cfg, cfg_name)) = button_config else {
        return;
    };

    let text_set = get_drawCountTextSet(this);
    let daily_set = get_dailyTextSet(this);
    let draw_count_text = get_drawCountText(this);

    let is_daily = GachaExecutableUnit::get_IsDaily(executable);

    let draw_count = GachaExecutableUnit::get_DrawCount(executable);

    // apply text config
    if let Some(main_label) = find_main_label(text_set, daily_set, draw_count_text, is_daily) {
        apply_text_configuration(main_label, text_set, daily_set, cfg, cfg_name, draw_count);
    }

    // apply position offsets
    apply_position_offsets(text_set, daily_set, cfg);
}

fn select_button_config<'a>(
    executable: *mut Il2CppObject,
    gacha_overrides: &'a crate::core::hachimi::GachaButtonOverrides
) -> Option<(&'a UITextConfig, &'static str)> {
    let is_daily = GachaExecutableUnit::get_IsDaily(executable);
    let is_free = GachaExecutableUnit::get_IsFree(executable);
    let is_paid = GachaExecutableUnit::get_IsPaid(executable);

    // priority is daily > free > paid > default
    if is_daily {
        if let Some(cfg) = gacha_overrides.gacha_button_daily.as_ref() {
            return Some((cfg, "gacha_button_daily"));
        }
    }

    if is_free {
        if let Some(cfg) = gacha_overrides.gacha_button_free.as_ref() {
            return Some((cfg, "gacha_button_free"));
        }
    }

    if is_paid {
        if let Some(cfg) = gacha_overrides.gacha_button_paid.as_ref() {
            return Some((cfg, "gacha_button_paid"));
        }
    }

    if let Some(cfg) = gacha_overrides.gacha_button_default.as_ref() {
        return Some((cfg, "gacha_button_default"));
    }

    None
}

fn find_main_label(
    text_set: *mut Il2CppObject,
    daily_set: *mut Il2CppObject,
    draw_count_text: *mut Il2CppObject,
    is_daily: bool
) -> Option<*mut Il2CppObject> {

    // prioritize sets based on context
    let target_sets = if is_daily {
        [daily_set, text_set]
    } else {
        [text_set, daily_set]
    };

    // try to find active label in priority sets
    for &set in &target_sets {
        if let Some(label) = find_active_label_in_set(set) {
            return Some(label);
        }
    }

    // fallback to draw_count_text if available
    if !draw_count_text.is_null() {
        return Some(draw_count_text);
    }

    // try to find any non-null label if anything fails
    for &set in &target_sets {
        if let Some(label) = find_any_label_in_set(set) {
            return Some(label);
        }
    }

    None
}

fn find_active_label_in_set(set: *mut Il2CppObject) -> Option<*mut Il2CppObject> {
    use crate::il2cpp::hook::UnityEngine_CoreModule::{GameObject, Component};

    if set.is_null() {
        return None;
    }

    let set_go = Component::get_gameObject(set);
    if set_go.is_null() || !GameObject::get_activeSelf(set_go) {
        return None;
    }

    let text_array = PartsHorizontalTextSet::get_textArray(set);
    if text_array.is_null() { 
        return None;
    }

    let elements = unsafe {
        let length = (*text_array).max_length as usize;
        std::slice::from_raw_parts(
            (*text_array).vector.as_ptr() as *const *mut Il2CppObject,
            length
        )
    };

    for &text_obj in elements {
        if text_obj.is_null() {
            continue;
        }

        let label_go = Component::get_gameObject(text_obj);
        if !label_go.is_null() && GameObject::get_activeSelf(label_go) {
            return Some(text_obj);
        }
    }

    None
}

fn find_any_label_in_set(set: *mut Il2CppObject) -> Option<*mut Il2CppObject> {
    if set.is_null() {
        return None;
    }

    let text_array = PartsHorizontalTextSet::get_textArray(set);
    if text_array.is_null() {
        return None;
    }

    let elements = unsafe {
        let length = (*text_array).max_length as usize;
        if length == 0 {
            return None;
        }

        std::slice::from_raw_parts(
            (*text_array).vector.as_ptr() as *const *mut Il2CppObject,
            length
        )
    };

    elements.iter()
        .find(|&&text_obj| !text_obj.is_null())
        .copied()
}

fn apply_text_configuration(
    main_label: *mut Il2CppObject,
    text_set: *mut Il2CppObject,
    daily_set: *mut Il2CppObject,
    config: &UITextConfig,
    _config_name: &str,
    draw_count: i32
) {
    use crate::il2cpp::hook::UnityEngine_UI::Text as UIText;

    // apply text
    if let Some(text) = config.text.as_ref() {

        let mut final_text = text.clone();
        if text.contains("{0}") {
             final_text = text.replace("{0}", &draw_count.to_string());
        }

        UIText::set_text(main_label, final_text.to_il2cpp_string());

        // wipe other labels
        wipe_other_labels(main_label, text_set);
        wipe_other_labels(main_label, daily_set);
    }

    // apply font size
    if let Some(font_size) = config.font_size {
        UIText::set_fontSize(main_label, font_size);
    }

    if let Some(line_spacing) = config.line_spacing {
        UIText::set_lineSpacing(main_label, line_spacing);
    }

    if let Some(ho) = config.horizontal_overflow {
        UIText::set_horizontalOverflow(main_label, ho);
    }

    if let Some(vo) = config.vertical_overflow {
        UIText::set_verticalOverflow(main_label, vo);
    }

    if let Some(bf) = config.best_fit {
        UIText::set_resizeTextForBestFit(main_label, bf);
    }

    if let Some(min) = config.min_size {
        UIText::set_resizeTextMinSize(main_label, min);
    }

    if let Some(max) = config.max_size {
        UIText::set_resizeTextMaxSize(main_label, max);
    }

    if let Some(ta) = config.text_anchor {
        if (0..=8).contains(&ta) {
            UIText::set_alignment(main_label, unsafe { std::mem::transmute(ta) });
        }
    }

    if let Some(csf_enabled) = config.content_size_fitter {
        use crate::il2cpp::hook::UnityEngine_CoreModule::Component;
        let go = Component::get_gameObject(main_label);
        if !go.is_null() {
            let csf = GameObject::GetComponent(go, ContentSizeFitter::type_object());
            if !csf.is_null() {
                Behaviour::set_enabled(csf, csf_enabled);
            }
        }
    }
}

fn wipe_other_labels(main_label: *mut Il2CppObject, set: *mut Il2CppObject) {
    use crate::il2cpp::hook::UnityEngine_UI::Text as UIText;

    if set.is_null() {
        return;
    }

    let text_array = PartsHorizontalTextSet::get_textArray(set);
    if text_array.is_null() {
        return;
    }

    let elements = unsafe {
        let length = (*text_array).max_length as usize;
        std::slice::from_raw_parts(
            (*text_array).vector.as_ptr() as *const *mut Il2CppObject,
            length
        )
    };

    for &text_obj in elements {
        if !text_obj.is_null() && text_obj != main_label {
            UIText::set_text(text_obj, "".to_il2cpp_string());
        }
    }
}

fn apply_position_offsets(
    text_set: *mut Il2CppObject,
    daily_set: *mut Il2CppObject,
    config: &UITextConfig
) {
    if !text_set.is_null() {
        apply_rect_offset(text_set, config);
    }
    if !daily_set.is_null() {
        apply_rect_offset(daily_set, config);
    }
}

fn apply_rect_offset(obj: *mut Il2CppObject, config: &UITextConfig) {
    if obj.is_null() {
        return;
    }

    let offset_x = config.position_offset_x;
    let offset_y = config.position_offset_y;

    let has_rect_overrides = config.sizedelta_x.is_some()
        || config.sizedelta_y.is_some()
        || config.pivot_x.is_some()
        || config.pivot_y.is_some()
        || config.anchor_min_x.is_some()
        || config.anchor_min_y.is_some()
        || config.anchor_max_x.is_some()
        || config.anchor_max_y.is_some()
        || config.offset_min_x.is_some()
        || config.offset_min_y.is_some()
        || config.offset_max_x.is_some()
        || config.offset_max_y.is_some()
        || config.anchored_position_x.is_some()
        || config.anchored_position_y.is_some()
        || offset_x.is_some()
        || offset_y.is_some();

    if !has_rect_overrides {
        return;
    }

    let Some(rect_transform) = get_rect_transform(obj) else {
        return;
    };

    if config.sizedelta_x.is_some() || config.sizedelta_y.is_some() {
        let mut size_delta = RectTransform::get_sizeDelta(rect_transform);
        if let Some(x) = config.sizedelta_x { size_delta.x = x; }
        if let Some(y) = config.sizedelta_y { size_delta.y = y; }
        RectTransform::set_sizeDelta(rect_transform, size_delta);
    }

    if config.pivot_x.is_some() || config.pivot_y.is_some() {
        let mut pivot = RectTransform::get_pivot(rect_transform);
        if let Some(x) = config.pivot_x { pivot.x = x; }
        if let Some(y) = config.pivot_y { pivot.y = y; }
        RectTransform::set_pivot(rect_transform, pivot);
    }

    if config.anchor_min_x.is_some() || config.anchor_min_y.is_some() {
        let mut anchor_min = RectTransform::get_anchorMin(rect_transform);
        if let Some(x) = config.anchor_min_x { anchor_min.x = x; }
        if let Some(y) = config.anchor_min_y { anchor_min.y = y; }
        RectTransform::set_anchorMin(rect_transform, anchor_min);
    }

    if config.anchor_max_x.is_some() || config.anchor_max_y.is_some() {
        let mut anchor_max = RectTransform::get_anchorMax(rect_transform);
        if let Some(x) = config.anchor_max_x { anchor_max.x = x; }
        if let Some(y) = config.anchor_max_y { anchor_max.y = y; }
        RectTransform::set_anchorMax(rect_transform, anchor_max);
    }

    if config.offset_min_x.is_some() || config.offset_min_y.is_some() {
        let mut offset_min = RectTransform::get_offsetMin(rect_transform);
        if let Some(x) = config.offset_min_x { offset_min.x = x; }
        if let Some(y) = config.offset_min_y { offset_min.y = y; }
        RectTransform::set_offsetMin(rect_transform, offset_min);
    }

    if config.offset_max_x.is_some() || config.offset_max_y.is_some() {
        let mut offset_max = RectTransform::get_offsetMax(rect_transform);
        if let Some(x) = config.offset_max_x { offset_max.x = x; }
        if let Some(y) = config.offset_max_y { offset_max.y = y; }
        RectTransform::set_offsetMax(rect_transform, offset_max);
    }

    if config.anchored_position_x.is_some() || config.anchored_position_y.is_some()
        || offset_x.is_some() || offset_y.is_some()
    {
        let current_pos = RectTransform::get_anchoredPosition(rect_transform);
        let ox = offset_x.unwrap_or(0.0);
        let oy = offset_y.unwrap_or(0.0);
        let new_pos = compute_and_cache_position(
            rect_transform,
            current_pos,
            config.anchored_position_x,
            config.anchored_position_y,
            ox,
            oy,
        );
        RectTransform::set_anchoredPosition(rect_transform, new_pos);
    }
}

fn get_rect_transform(obj: *mut Il2CppObject) -> Option<*mut Il2CppObject> {
    use crate::il2cpp::hook::UnityEngine_CoreModule::{Component, GameObject, RectTransform};

    let go = Component::get_gameObject(obj);
    if go.is_null() {
        return None;
    }

    let rt_type = RectTransform::type_object();
    if rt_type.is_null() { 
        return None; 
    }

    // try GetComponent first
    let rect_transform = unsafe {
        let get_component_addr = get_method_addr((*go).klass(), c"GetComponent", 1);
        if get_component_addr != 0 {
            type GetComponentFn = extern "C" fn(*mut Il2CppObject, *mut Il2CppObject) -> *mut Il2CppObject;
            let get_component: GetComponentFn = std::mem::transmute(get_component_addr);
            get_component(go, rt_type)
        } else {
            null_mut()
        }
    };

    // fallback to GetComponentInChildren
    if rect_transform.is_null() {
        let rect_transform = GameObject::GetComponentInChildren(go, rt_type, true);
        if rect_transform.is_null() {
            None
        } else {
            Some(rect_transform)
        }
    } else {
        Some(rect_transform)
    }
}

fn compute_and_cache_position(
    rect_transform: *mut Il2CppObject,
    current: Vector2_t,
    anchored_x: Option<f32>,
    anchored_y: Option<f32>,
    ox: f32,
    oy: f32,
) -> Vector2_t {
    let Ok(mut map) = ORIGINAL_POSITIONS.lock() else {
        return Vector2_t {
            x: anchored_x.unwrap_or(current.x) + ox,
            y: anchored_y.unwrap_or(current.y) + oy,
        };
    };

    let (base_x, base_y) = match map.get(&(rect_transform as usize)) {
        // Reuse cached base only if current still matches what we last wrote (button was reused without reset)
        Some(cached)
            if (current.x - cached.last_set.x).abs() < 1e-3
                && (current.y - cached.last_set.y).abs() < 1e-3 =>
        {
            (cached.base.x, cached.base.y)
        }
        _ => (current.x, current.y),
    };

    let target_x = anchored_x.unwrap_or(base_x) + ox;
    let target_y = anchored_y.unwrap_or(base_y) + oy;

    map.insert(
        rect_transform as usize,
        CachedPosition {
            base: Vector2_t { x: base_x, y: base_y },
            last_set: Vector2_t { x: target_x, y: target_y },
        },
    );

    Vector2_t { x: target_x, y: target_y }
}

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, PartsGachaButton);

    unsafe {
        DAILY_TEXT_SET_FIELD = get_field_from_name(PartsGachaButton, c"_dailyTextSet");
        DRAW_COUNT_TEXT_SET_FIELD = get_field_from_name(PartsGachaButton, c"_drawCountTextSet");
        DRAW_COUNT_TEXT_FIELD = get_field_from_name(PartsGachaButton, c"_drawCountText");
        EXECUTABLE_FIELD = get_field_from_name(PartsGachaButton, c"_executable");
    }

    if Hachimi::instance().game.region == Region::Japan {
        let Initialize_addr = get_method_addr(PartsGachaButton, c"Initialize", 8);
        new_hook!(Initialize_addr, InitializeJp);
    }
    else {
        let Initialize_addr = get_method_addr(PartsGachaButton, c"Initialize", 6);
        new_hook!(Initialize_addr, InitializeOther);
    }

    let SetButtonText_addr = get_method_addr(PartsGachaButton, c"SetButtonText", 0);
    new_hook!(SetButtonText_addr, SetButtonText);
}