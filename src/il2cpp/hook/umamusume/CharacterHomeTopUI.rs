use std::{collections::HashMap, ptr::null_mut, sync::Mutex};

use once_cell::sync::Lazy;

use crate::{
    core::{game::Region, hachimi::UITextConfig, Hachimi},
    il2cpp::{
        ext::{Il2CppStringExt, StringExt},
        symbols::{get_field_from_name, get_field_object_value, get_method_addr},
        types::*,
        hook::{
            UnityEngine_CoreModule::{Behaviour, Component, GameObject, Object, RectTransform},
            UnityEngine_UI::{ContentSizeFitter, Text as UIText},
        },
        utils::get_text_component,
    },
};

use super::{ButtonCommon, TextCommon};

static mut CARD_ROOT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUPPORT_CARD_ROOT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut TRAINED_CHARA_ROOT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut CHARACTER_CARD_CATALOG_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut CARD_LV_UP_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut HINT_LV_UP_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut CARD_LIMIT_BREAK_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut PIECE_EXCHANGE_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUPPORT_EDIT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUPPORT_SELL_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUPPORT_LIST_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut TRAINED_LIST_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut NEW_TEAM_EDIT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUPPORT_LV_UP_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUPPORT_LIMIT_BREAK_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut TEAM_EDIT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut TRANSFER_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut TRAINED_CHARA_ROOT_SHORT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUCCESSION_ONLY_CHARA_ROOT_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUCCESSION_ONLY_START_BUTTON_FIELD: *mut FieldInfo = null_mut();
static mut SUCCESSION_ONLY_LIST_BUTTON_FIELD: *mut FieldInfo = null_mut();

// WARNING: Intentionally never cleared or overwritten; Unity reuses these RectTransforms without resetting anchoredPosition, so "fixing" it causes offset drift.
static ORIGINAL_POSITIONS: Lazy<Mutex<HashMap<usize, Vector2_t>>> = Lazy::new(|| Mutex::new(HashMap::new()));

type UpdateViewFn = extern "C" fn(this: *mut Il2CppObject);

fn get_cardRootButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { CARD_ROOT_BUTTON_FIELD })
}

fn get_supportCardRootButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { SUPPORT_CARD_ROOT_BUTTON_FIELD })
}

fn get_trainedCharaRootButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { TRAINED_CHARA_ROOT_BUTTON_FIELD })
}

fn get_characterCardCatalogButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { CHARACTER_CARD_CATALOG_BUTTON_FIELD })
}

fn get_cardLvUpButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { CARD_LV_UP_BUTTON_FIELD })
}

fn get_hintLvUpButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { HINT_LV_UP_BUTTON_FIELD })
}

fn get_cardLimitBreakButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { CARD_LIMIT_BREAK_BUTTON_FIELD })
}

fn get_pieceExchangeButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { PIECE_EXCHANGE_BUTTON_FIELD })
}

fn get_supportEditButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { SUPPORT_EDIT_BUTTON_FIELD })
}

fn get_supportSellButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { SUPPORT_SELL_BUTTON_FIELD })
}

fn get_supportListButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { SUPPORT_LIST_BUTTON_FIELD })
}

fn get_trainedListButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    get_field_object_value(this, unsafe { TRAINED_LIST_BUTTON_FIELD })
}

fn get_supportLvUpButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region != Region::Japan {
        get_field_object_value(this, unsafe { SUPPORT_LV_UP_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_supportLimitBreakButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region != Region::Japan {
        get_field_object_value(this, unsafe { SUPPORT_LIMIT_BREAK_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_newTeamEditButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region == Region::Japan {
        get_field_object_value(this, unsafe { NEW_TEAM_EDIT_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_teamEditButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region != Region::Japan {
        get_field_object_value(this, unsafe { TEAM_EDIT_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_transferButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region == Region::Japan {
        get_field_object_value(this, unsafe { TRANSFER_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_trainedCharaRootShortButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region == Region::Japan {
        get_field_object_value(this, unsafe { TRAINED_CHARA_ROOT_SHORT_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_successionOnlyCharaRootButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region == Region::Japan {
        get_field_object_value(this, unsafe { SUCCESSION_ONLY_CHARA_ROOT_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_successionOnlyStartButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region == Region::Japan {
        get_field_object_value(this, unsafe { SUCCESSION_ONLY_START_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn get_successionOnlyListButton(this: *mut Il2CppObject) -> *mut Il2CppObject {
    if Hachimi::instance().game.region == Region::Japan {
        get_field_object_value(this, unsafe { SUCCESSION_ONLY_LIST_BUTTON_FIELD })
    } else {
        null_mut()
    }
}

fn is_valid_enhancement_context(this: *mut Il2CppObject) -> bool {
    let card_button = get_cardRootButton(this);
    if card_button.is_null() {
        return false;
    }

    let game_object = Component::get_gameObject(card_button);
    if game_object.is_null() {
        return false;
    }

    let button_name = Object::get_name(game_object);
    if button_name.is_null() {
        return false;
    }

    let button_name_str = unsafe { (*button_name).as_utf16str().to_string() };
    let button_name_lower = button_name_str.to_lowercase();

    // skip unwanted contexts
    const EXCLUDED_CONTEXTS: &[&str] = &[
        "story", "race", "circle", "shop",
        "gacha", "mission", "present"
    ];

    for &context in EXCLUDED_CONTEXTS {
        if button_name_lower.contains(context) {
            return false;
        }
    }

    // only proceed if we're in enhance menu
    button_name_lower.contains("umamusume")
}

fn apply_button_configs(this: *mut Il2CppObject) {
    let config = &Hachimi::instance().localized_data.load().config;
    let Some(overrides) = config.home_buttons_override.as_ref() else { return };

    macro_rules! apply { ($cfg:ident, $getter:ident) => {
        if let Some(c) = overrides.$cfg.as_ref() {
            let b = $getter(this);
            if !b.is_null() {
                apply_button_config(b, c, stringify!($cfg), overrides.disable_top_text);
            }
        }
    }}

    apply!(root_trainee_button, get_cardRootButton);
    apply!(root_support_card_button, get_supportCardRootButton);
    apply!(root_veteran_button, get_trainedCharaRootButton);
    apply!(trainee_list_button, get_characterCardCatalogButton);
    apply!(trainee_potential_lvl_up_button, get_cardLvUpButton);
    apply!(trainee_hint_lvl_up_button, get_hintLvUpButton);
    apply!(trainee_star_unlock_button, get_cardLimitBreakButton);
    apply!(trainee_star_piece_storage_button, get_pieceExchangeButton);
    apply!(support_card_deck_button, get_supportEditButton);
    apply!(support_card_storage_button, get_supportSellButton);
    apply!(support_card_list_button, get_supportListButton);
    apply!(support_lvl_up_button, get_supportLvUpButton);
    apply!(support_uncap_button, get_supportLimitBreakButton);
    apply!(veteran_list_button, get_trainedListButton);

    // handle conditional layout difference between regions safely
    if Hachimi::instance().game.region == Region::Japan {
        apply!(veteran_edit_team_button, get_newTeamEditButton);
    } else {
        // fallback translation mapping for target layouts inside alternative regions
        apply!(veteran_edit_team_button, get_teamEditButton);
    }

    apply!(root_veteran_short_button, get_trainedCharaRootShortButton);
    apply!(root_legacies_button, get_successionOnlyCharaRootButton);
    apply!(veteran_transfer_requests_button, get_transferButton);
    apply!(legacies_scout_button, get_successionOnlyStartButton);
    apply!(legacies_list_button, get_successionOnlyListButton);
}

fn apply_button_config(button: *mut Il2CppObject, config: &UITextConfig, config_name: &str, disable_top_text: bool) {
    let text_components = collect_text_components(button, config_name);
    if text_components.is_empty() {
        return;
    }

    if disable_top_text {
        let (disable_idx, main_idx) = if config_name == "legacies_scout_button" {
            (1, 0)
        } else {
            (0, 1)
        };

        if let Some(&disable_comp) = text_components.get(disable_idx) {
            if !disable_comp.is_null() {
                let go = Component::get_gameObject(disable_comp);
                if !go.is_null() {
                    GameObject::SetActive(go, false);
                }
            }
        }

        if let Some(&main_comp) = text_components.get(main_idx) {
            if !main_comp.is_null() {
                apply_text_config(main_comp, config, 0);
                apply_position_offset(main_comp, config, 0);
            }
        }
        return;
    }

    for (index, &text_component) in text_components.iter().enumerate() {
        if text_component.is_null() { continue; }
        apply_text_config(text_component, config, index);
        apply_position_offset(text_component, config, index);
    }
}

fn collect_text_components(button: *mut Il2CppObject, config_name: &str) -> Vec<*mut Il2CppObject> {
    // we need to find some strings in some problematic buttons
    if config_name == "legacies_scout_button" {
        let tr = Component::get_transform(button);
        if tr.is_null() {
            return Vec::new();
        }
        return vec![
            get_text_component(tr, "まとめて獲得"), // text
            get_text_component(tr, "継承専用ウマ娘"), // text_top
        ];
    }

    let game_object = Component::get_gameObject(button);
    if game_object.is_null() {
        return Vec::new();
    }

    let mut text_components = Vec::new();

    let target_text = ButtonCommon::get_TargetText(button);
    if !target_text.is_null() {
        text_components.push(target_text);
    }

    let text_objects = GameObject::GetComponentsInChildren(game_object, TextCommon::type_object(), true);
    if text_objects.this.is_null() {
        return text_components;
    }

    let text_slice = unsafe { text_objects.as_slice() };
    for text_obj in text_slice.iter() {
        if !text_components.contains(text_obj) {
            text_components.push(*text_obj);
        }
    }

    text_components
}

fn apply_text_config(text_component: *mut Il2CppObject, config: &UITextConfig, index: usize) {
    // index 0 and rest is 'text', index 1 is 'text_top'
    let text_to_apply = if index == 1 {
        config.text_top.as_ref()
    } else {
        config.text.as_ref()
    };

    if let Some(text) = text_to_apply {
        UIText::set_text(text_component, text.to_il2cpp_string());
    }

    if let Some(font_size) = config.font_size {
        UIText::set_fontSize(text_component, font_size);
    }

    if let Some(line_spacing) = config.line_spacing {
        UIText::set_lineSpacing(text_component, line_spacing);
    }

    if let Some(ho) = config.horizontal_overflow {
        UIText::set_horizontalOverflow(text_component, ho);
    }

    if let Some(vo) = config.vertical_overflow {
        UIText::set_verticalOverflow(text_component, vo);
    }

    if let Some(bf) = config.best_fit {
        UIText::set_resizeTextForBestFit(text_component, bf);
    }

    if let Some(min) = config.min_size {
        UIText::set_resizeTextMinSize(text_component, min);
    }

    if let Some(max) = config.max_size {
        UIText::set_resizeTextMaxSize(text_component, max);
    }

    if let Some(ta) = config.text_anchor {
        if (0..=8).contains(&ta) {
            UIText::set_alignment(text_component, unsafe { std::mem::transmute(ta) });
        }
    }

    if let Some(csf_enabled) = config.content_size_fitter {
        let go = Component::get_gameObject(text_component);
        if !go.is_null() {
            let csf = GameObject::GetComponent(go, ContentSizeFitter::type_object());
            if !csf.is_null() {
                Behaviour::set_enabled(csf, csf_enabled);
            }
        }
    }
}

fn apply_position_offset(text_component: *mut Il2CppObject, config: &UITextConfig, index: usize) {
    let offset_x = if index == 1 { config.position_offset_x_top } else { config.position_offset_x };
    let offset_y = if index == 1 { config.position_offset_y_top } else { config.position_offset_y };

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

    let Some(rect_transform) = get_rect_transform(text_component) else { return };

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
        let (base_x, base_y) = get_or_store_original_position(rect_transform, current_pos.x, current_pos.y);

        let new_x = config.anchored_position_x.unwrap_or(base_x) + offset_x.unwrap_or(0.0);
        let new_y = config.anchored_position_y.unwrap_or(base_y) + offset_y.unwrap_or(0.0);

        RectTransform::set_anchoredPosition(rect_transform, Vector2_t { x: new_x, y: new_y });
    }
}

fn get_rect_transform(text_component: *mut Il2CppObject) -> Option<*mut Il2CppObject> {
    let text_go = Component::get_gameObject(text_component);
    if text_go.is_null() {
        return None;
    }

    let rt_type = RectTransform::type_object();
    if rt_type.is_null() {
        return None;
    }

    let rect_transform = GameObject::GetComponentInChildren(text_go, rt_type, true);
    if rect_transform.is_null() {
        None
    } else {
        Some(rect_transform)
    }
}

fn get_or_store_original_position(rect_transform: *mut Il2CppObject, current_x: f32, current_y: f32) -> (f32, f32) {
    let Ok(mut original_pos_map) = ORIGINAL_POSITIONS.lock() else {
        return (current_x, current_y);
    };
    let base_pos_ref = original_pos_map.entry(rect_transform as usize).or_insert_with(|| {
        Vector2_t { x: current_x, y: current_y }
    });
    (base_pos_ref.x, base_pos_ref.y)
}

// enhance menu hook
extern "C" fn UpdateView(this: *mut Il2CppObject) {
    if this.is_null() {
        get_orig_fn!(UpdateView, UpdateViewFn)(this);
        return;
    }

    // validate context before proceeding
    if !is_valid_enhancement_context(this) {
        get_orig_fn!(UpdateView, UpdateViewFn)(this);
        return;
    }

    // call the UI first
    get_orig_fn!(UpdateView, UpdateViewFn)(this);

    // apply configs for enhance menu after calling UI
    apply_button_configs(this);
}

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, CharacterHomeTopUI);

    unsafe {
        CARD_ROOT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_cardRootButton");
        SUPPORT_CARD_ROOT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_supportCardRootButton");
        TRAINED_CHARA_ROOT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_trainedCharaRootButton");
        CHARACTER_CARD_CATALOG_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_characterCardCatalogButton");
        CARD_LV_UP_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_cardLvUpButton");
        HINT_LV_UP_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_hintLvUpButton");
        CARD_LIMIT_BREAK_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_cardLimitBreakButton");
        PIECE_EXCHANGE_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_pieceExchangeButton");
        SUPPORT_EDIT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_supportEditButton");
        SUPPORT_SELL_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_supportSellButton");
        SUPPORT_LIST_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_supportListButton");
        TRAINED_LIST_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_trainedListButton");

        if Hachimi::instance().game.region == Region::Japan {
            NEW_TEAM_EDIT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_newTeamEditButton");
            TRANSFER_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_transferButton");
            TRAINED_CHARA_ROOT_SHORT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_trainedCharaRootShortButton");
            SUCCESSION_ONLY_CHARA_ROOT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_successionOnlyCharaRootButton");
            SUCCESSION_ONLY_START_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_successionOnlyStartButton");
            SUCCESSION_ONLY_LIST_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_successionOnlyListButton");
        } else {
            TEAM_EDIT_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_teamEditButton");
            SUPPORT_LV_UP_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_supportLvUpButton");
            SUPPORT_LIMIT_BREAK_BUTTON_FIELD = get_field_from_name(CharacterHomeTopUI, c"_supportLimitBreakButton");
        }
    }

    let UpdateView_addr = get_method_addr(CharacterHomeTopUI, c"UpdateView", 0);
    new_hook!(UpdateView_addr, UpdateView);
}
