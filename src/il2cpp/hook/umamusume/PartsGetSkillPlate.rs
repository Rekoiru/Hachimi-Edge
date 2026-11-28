use std::ptr::null_mut;

use crate::{
    core::{game::Region, Hachimi},
    il2cpp::{
        ext::Il2CppObjectExt,
        hook::{
            UnityEngine_CoreModule::{Behaviour, Component, RectTransform},
            UnityEngine_UI::Text,
        },
        symbols::{get_field_from_name, get_field_object_value, get_method_addr},
        types::*,
    },
};

static mut NAME_TEXT_FIELD: *mut FieldInfo = null_mut();
static mut NAME_CONTENT_SIZE_FITTER_FIELD: *mut FieldInfo = null_mut();

fn on_setup(this: *mut Il2CppObject) {
    if this.is_null() || unsafe { &*this }.name() != "PartsGetSkillPlate" {
        return;
    }

    if unsafe { !NAME_CONTENT_SIZE_FITTER_FIELD.is_null() } {
        let fitter: *mut Il2CppObject = get_field_object_value(this, unsafe { NAME_CONTENT_SIZE_FITTER_FIELD });
        if !fitter.is_null() {
            Behaviour::set_enabled(fitter, false);
        }
    }

    if unsafe { NAME_TEXT_FIELD.is_null() } {
        return;
    }

    let text: *mut Il2CppObject = get_field_object_value(this, unsafe { NAME_TEXT_FIELD });
    if text.is_null() {
        return;
    }

    Text::set_resizeTextForBestFit(text, true);
    Text::set_resizeTextMaxSize(text, 26);

    let text_tr = Component::get_transform(text);
    if !text_tr.is_null() {
        RectTransform::set_sizeDelta(text_tr, Vector2_t { x: 320.0, y: 68.0 });

        let mut anchored_pos = RectTransform::get_anchoredPosition(text_tr);
        anchored_pos.y = 3.29993;
        RectTransform::set_anchoredPosition(text_tr, anchored_pos);
    }
}

type SetUpCharacterLimitBreakSkillFn = extern "C" fn(this: *mut Il2CppObject, card_rarity_data: *mut Il2CppObject, next_card_rarity_data: *mut Il2CppObject, atlas: *mut Il2CppObject);
extern "C" fn SetUpCharacterLimitBreakSkill(this: *mut Il2CppObject, card_rarity_data: *mut Il2CppObject, next_card_rarity_data: *mut Il2CppObject, atlas: *mut Il2CppObject) {
    get_orig_fn!(SetUpCharacterLimitBreakSkill, SetUpCharacterLimitBreakSkillFn)(this, card_rarity_data, next_card_rarity_data, atlas);
    on_setup(this);
}

pub fn init(umamusume: *const Il2CppImage) {
    if Hachimi::instance().game.region != Region::Japan {
        return;
    }

    get_class_or_return!(umamusume, Gallop, PartsGetSkillPlate);

    unsafe {
        NAME_TEXT_FIELD = get_field_from_name(PartsGetSkillPlate, c"_nameText");
        NAME_CONTENT_SIZE_FITTER_FIELD = get_field_from_name(PartsGetSkillPlate, c"_nameContentsSizeFitter");
    }

    let SetUpCharacterLimitBreakSkill_addr = get_method_addr(PartsGetSkillPlate, c"SetUpCharacterLimitBreakSkill", 3);
    new_hook!(SetUpCharacterLimitBreakSkill_addr, SetUpCharacterLimitBreakSkill);
}
