use std::{collections::HashMap, fs, io::Write, path::{Path, PathBuf}, ptr::null_mut, sync::Mutex};

use once_cell::sync::Lazy;

use crate::{core::{hachimi::UITextConfig, utils::{get_file_modified_time, load_rgba_png_file}}, il2cpp::{ext::{Il2CppStringExt, StringExt}, types::*}};

use super::{
    hook::{
        mscorlib,
        UnityEngine_CoreModule::{Behaviour, Component, GameObject, RectTransform, Texture, Texture2D, Transform},
        UnityEngine_ImageConversionModule::ImageConversion,
        UnityEngine_UI::{ContentSizeFitter, Text},
    },
    symbols::{get_assembly_image, get_class, get_method_addr_cached, Array}
};

// WARNING: Intentionally never cleared or overwritten; Unity reuses RectTransforms without resetting anchoredPosition.
static ORIGINAL_POSITIONS: Lazy<Mutex<HashMap<usize, Vector2_t>>> = Lazy::new(|| Mutex::new(HashMap::new()));

#[allow(dead_code)]
pub fn print_stack_trace() {
    let mscorlib = get_assembly_image(c"mscorlib.dll").expect("mscorlib");
    let environment_class = get_class(mscorlib, c"System", c"Environment").expect("System.Environment");
    let get_fn_addr = get_method_addr_cached(environment_class, c"get_StackTrace", 0);
    let get_fn: extern "C" fn() -> *mut Il2CppString = unsafe { std::mem::transmute(get_fn_addr) };
    debug!("{}", unsafe { (*get_fn()).as_utf16str() });
}

pub fn get_texture_diff_path<P: AsRef<Path>>(path: P) -> PathBuf {
    let mut diff_path = path.as_ref().to_owned();
    diff_path.set_extension("diff.png");
    diff_path
}

pub fn replace_texture_with_diff<P: AsRef<Path>>(texture: *mut Il2CppObject, path: P, mark_non_readable: bool) -> bool {
    replace_texture_with_diff_ex(texture, &path, get_texture_diff_path(&path), mark_non_readable, true)
}

pub fn replace_texture_with_diff_ex<P1: AsRef<Path>, P2: AsRef<Path>>(
    texture: *mut Il2CppObject, path: P1, diff_path: P2, mark_non_readable: bool, allow_fallback: bool
) -> bool {
    let Some(diff_mtime) = get_file_modified_time(&diff_path) else {
        // No diff, try to load image directly
        return if allow_fallback {
            Texture2D::load_image_file(texture, &path, mark_non_readable)
        }
        else {
            false
        }
    };

    if let Some(image_mtime) = get_file_modified_time(&path) {
        if diff_mtime < image_mtime {
            // Try to load image, otherwise generate it
            // SAFETY: Path has been guaranteed to be a file in mtime check
            if unsafe { Texture2D::load_image_file_unsafe(texture, &path, mark_non_readable) } {
                return true;
            }
        }
    }

    let Some((mut pixels, diff_info)) = load_rgba_png_file(&diff_path) else {
        error!("Failed to load texture diff: {}", diff_path.as_ref().display());
        if fs::remove_file(&diff_path).is_ok() {
            warn!("Removed corrupted texture diff, it will be re-downloaded on the next update: {}", diff_path.as_ref().display());
        }
        if allow_fallback {
            return Texture2D::load_image_file(texture, &path, mark_non_readable);
        }
        return false;
    };

    let width = Texture::GetDataWidth(texture) as usize;
    let height = Texture::GetDataHeight(texture) as usize;

    if width as u32 != diff_info.width || height as u32 != diff_info.height {
        error!(
            "Texture diff size mismatch (expected {}x{}, got {}x{}): {}",
            width, height, diff_info.width, diff_info.height, diff_path.as_ref().display()
        );
        return false;
    }

    let new_texture = Texture2D::render_to_texture(texture);
    let orig_pixels_array = Texture2D::GetPixels32(new_texture, 0);
    let orig_pixels = unsafe { orig_pixels_array.as_slice() };
    
    // Apply diff (reuse/write directly into diff pixels buffer)
    for y in 0..height {
        for x in 0..width {
            let start = (y * width + x) * 4;
            let end = start + 4;
            let pixel = &mut pixels[start..end];
            if pixel[3] == 0 {
                // Use original pixel if diff pixel is transparent
                // Original image is flipped
                let orig_pixel = &orig_pixels[(height - y - 1) * width + x];
                pixel.copy_from_slice(orig_pixel.as_slice());
            }
            else if pixel == [255, 0, 255, 255] {
                // Make pixel transparent if it's #FF00FF
                pixel.fill(0);
            }
            // else keep the diff pixel
        }
    }

    // 1MiB should be enough for most images
    let mut png_buffer = Vec::with_capacity(std::cmp::min(pixels.len(), 1048576));
    let mut encoder = png::Encoder::new(&mut png_buffer, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);

    { // Scope to drop writer and release borrow to png buffer
        let mut writer = match encoder.write_header() {
            Ok(v) => v,
            Err(e) => {
                error!("Failed to write PNG header: {}", e);
                return false;
            }
        };

        if let Err(e) = writer.write_image_data(&pixels) {
            error!("Failed to write PNG image: {}", e);
            return false;
        }
    }

    // Reclaim some memory...
    std::mem::drop(pixels);

    // Create output dir
    let Some(path_dir) = path.as_ref().parent() else {
        return false;
    };
    match std::fs::create_dir_all(path_dir) {
        Ok(_) => (),
        Err(e) => {
            error!("Failed to create directory: {}", e);
            return false;
        }
    }

    // Write to file
    let mut out_file = match std::fs::File::create(&path) {
        Ok(v) => v,
        Err(e) => {
            error!("Failed to create file: {}", e);
            return false;
        }
    };

    if let Err(e) = out_file.write(&png_buffer) {
        error!("Failed to write to file: {}", e);
        return false;
    }

    // And finally load image to texture
    let png_array = Array::<u8>::new(mscorlib::Byte::class(), png_buffer.len());
    unsafe { png_array.as_slice().copy_from_slice(&png_buffer); }
    ImageConversion::LoadImage(texture, png_array.this, mark_non_readable);

    true
}

pub fn get_text_component(tr: *mut Il2CppObject, path: &str) -> *mut Il2CppObject {
    if tr.is_null() {
        return null_mut();
    }
    let found_tr = Transform::Find(tr, path.to_il2cpp_string());
    if found_tr.is_null() {
        return null_mut();
    }
    Component::GetComponent(found_tr, Text::type_object())
}

pub fn get_rect_transform(obj: *mut Il2CppObject) -> Option<*mut Il2CppObject> {
    if obj.is_null() {
        return None;
    }

    let go = Component::get_gameObject(obj);
    if go.is_null() {
        return None;
    }

    let rt_type = RectTransform::type_object();
    if rt_type.is_null() {
        return None;
    }

    let rect_transform = GameObject::GetComponent(go, rt_type);
    if !rect_transform.is_null() {
        return Some(rect_transform);
    }

    let rect_transform = GameObject::GetComponentInChildren(go, rt_type, true);
    if rect_transform.is_null() {
        None
    } else {
        Some(rect_transform)
    }
}

pub fn apply_text_params(text_component: *mut Il2CppObject, config: &UITextConfig) {
    if text_component.is_null() {
        return;
    }

    if let Some(font_size) = config.font_size {
        Text::set_fontSize(text_component, font_size);
    }

    if let Some(line_spacing) = config.line_spacing {
        Text::set_lineSpacing(text_component, line_spacing);
    }

    if let Some(ho) = config.horizontal_overflow {
        Text::set_horizontalOverflow(text_component, ho);
    }

    if let Some(vo) = config.vertical_overflow {
        Text::set_verticalOverflow(text_component, vo);
    }

    if let Some(bf) = config.best_fit {
        Text::set_resizeTextForBestFit(text_component, bf);
    }

    if let Some(min) = config.min_size {
        Text::set_resizeTextMinSize(text_component, min);
    }

    if let Some(max) = config.max_size {
        Text::set_resizeTextMaxSize(text_component, max);
    }

    if let Some(ta) = config.text_anchor {
        if (0..=8).contains(&ta) {
            Text::set_alignment(text_component, unsafe { std::mem::transmute(ta) });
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

pub fn apply_text_config(text_component: *mut Il2CppObject, config: &UITextConfig, index: usize) {
    if text_component.is_null() {
        return;
    }

    let text_to_apply = if index == 1 {
        config.text_top.as_ref()
    } else {
        config.text.as_ref()
    };

    if let Some(text) = text_to_apply {
        Text::set_text(text_component, text.to_il2cpp_string());
    }

    apply_text_params(text_component, config);
}

pub fn apply_position_offset(obj: *mut Il2CppObject, config: &UITextConfig, index: usize) {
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

    let Some(rect_transform) = get_rect_transform(obj) else { return };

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
        let (base_x, base_y) = match ORIGINAL_POSITIONS.lock() {
            Ok(mut original_pos_map) => {
                let base_pos_ref = original_pos_map.entry(rect_transform as usize).or_insert(current_pos);
                (base_pos_ref.x, base_pos_ref.y)
            }
            Err(_) => (current_pos.x, current_pos.y),
        };

        let new_x = config.anchored_position_x.unwrap_or(base_x) + offset_x.unwrap_or(0.0);
        let new_y = config.anchored_position_y.unwrap_or(base_y) + offset_y.unwrap_or(0.0);

        RectTransform::set_anchoredPosition(rect_transform, Vector2_t { x: new_x, y: new_y });
    }
}
