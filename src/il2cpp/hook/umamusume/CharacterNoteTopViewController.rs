use crate::{
    core::{hachimi::UITextConfig, Hachimi},
    il2cpp::{
        ext::StringExt,
        hook::{
            UnityEngine_CoreModule::{Component, GameObject, RectTransform},
            UnityEngine_TextRenderingModule::TextAnchor,
            UnityEngine_UI::Text,
        },
        symbols::get_method_addr,
        types::*,
        utils::{apply_position_offset, apply_text_config, get_rect_transform},
    },
};

use super::{ButtonCommon, CharacterNoteTopView, TextCommon, ViewControllerBase};

type InitializeViewFn = extern "C" fn(this: *mut Il2CppObject) -> *mut Il2CppObject;
extern "C" fn InitializeView(this: *mut Il2CppObject) -> *mut Il2CppObject {
    let view = ViewControllerBase::GetView(this);
    let config = &Hachimi::instance().localized_data.load().config;

    if let Some(config) = config.character_note_top_gallery_button.as_ref() {
        let gallery_button = CharacterNoteTopView::get_ButtonGallery(view);
        apply_gallery_button_config(
            gallery_button,
            config,
            Vector2_t { x: 240.0, y: 110.0 },
            Vector2_t { x: -41.0, y: 3.0 },
        );
    }

    if let Some(config) = config.character_note_top_talk_gallery_button.as_ref() {
        let talk_gallery_button = CharacterNoteTopView::get_ButtonTalkGallery(view);
        apply_gallery_button_config(
            talk_gallery_button,
            config,
            Vector2_t { x: 210.0, y: 110.0 },
            Vector2_t { x: -10.0, y: 3.0 },
        );
    }

    get_orig_fn!(InitializeView, InitializeViewFn)(this)
}

fn apply_gallery_button_config(
    button: *mut Il2CppObject,
    config: &UITextConfig,
    default_size_delta: Vector2_t,
    default_anchored_pos: Vector2_t,
) {
    if button.is_null() {
        return;
    }

    let target_text = ButtonCommon::get_TargetText(button);
    if target_text.is_null() {
        return;
    }

    if config.text.is_some() {
        let game_object = Component::get_gameObject(button);
        if !game_object.is_null() {
            let text_objects = GameObject::GetComponentsInChildren(game_object, TextCommon::type_object(), true);
            if !text_objects.this.is_null() {
                let empty_str = "".to_il2cpp_string();
                for &mut text_object in unsafe { text_objects.as_slice() } {
                    if !text_object.is_null() && text_object != target_text {
                        Text::set_text(text_object, empty_str);
                        let go = Component::get_gameObject(text_object);
                        if !go.is_null() {
                            GameObject::SetActive(go, false);
                        }
                    }
                }
            }
        }

        Text::set_horizontalOverflow(target_text, 1);
        Text::set_alignment(target_text, TextAnchor::UpperLeft);
    }

    Text::set_lineSpacing(target_text, 0.6);
    apply_text_config(target_text, config, 0);

    if let Some(rect_transform) = get_rect_transform(target_text) {
        RectTransform::set_sizeDelta(rect_transform, default_size_delta);
        RectTransform::set_anchoredPosition(rect_transform, default_anchored_pos);
    }

    apply_position_offset(target_text, config, 0);
}

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, CharacterNoteTopViewController);

    let InitializeView_addr = get_method_addr(CharacterNoteTopViewController, c"InitializeView", 0);

    new_hook!(InitializeView_addr, InitializeView);
}