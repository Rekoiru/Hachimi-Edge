use crate::{
    core::Hachimi,
    il2cpp::{
        ext::{Il2CppStringExt, StringExt},
        hook::UnityEngine_UI::Text,
        symbols::get_method_addr,
        types::*,
    },
};

use super::{Localize, SingleModeRaceEntryView, SingleModeUtils, TextId};

static mut GETVIEW_ADDR: usize = 0;
impl_addr_wrapper_fn!(GetView, GETVIEW_ADDR, *mut Il2CppObject, this: *mut Il2CppObject);

fn get_localize_str(name: &str) -> Option<String> {
    let s = Localize::Get(TextId::from_name(name));
    if s.is_null() {
        None
    } else {
        Some(unsafe { (*s).as_utf16str().to_string() })
    }
}

type SetupReservedRaceFn = extern "C" fn(this: *mut Il2CppObject);
extern "C" fn SetupReservedRace(this: *mut Il2CppObject) {
    get_orig_fn!(SetupReservedRace, SetupReservedRaceFn)(this);

    if Hachimi::instance()
        .localized_data
        .load()
        .config
        .year_month_text_format
        .is_none()
    {
        return;
    }

    let view = GetView(this);
    if view.is_null() {
        return;
    }

    let reserved_year_month = SingleModeRaceEntryView::get_ReservedRaceYearMonth(view);
    if reserved_year_month.is_null() {
        return;
    }

    let raw_ptr = Text::get_text(reserved_year_month);
    if raw_ptr.is_null() {
        return;
    }
    let raw = unsafe { (*raw_ptr).as_utf16str().to_string() };
    if raw.is_empty() {
        return;
    }

    let year_ids = [
        "SingleMode0017",
        "SingleMode0018",
        "SingleMode0019",
        "Outgame619034",
        "Outgame619035",
        "Outgame619036",
    ];
    let Some((year_str, rest)) = year_ids.iter().find_map(|id| {
        let y = get_localize_str(id)?;
        if y.is_empty() {
            return None;
        }
        raw.strip_prefix(&y).map(|r| (y, r))
    }) else {
        return;
    };

    let half_ids = ["SingleMode0237", "SingleMode0238"];
    let Some((month_str, half_str)) = half_ids.iter().find_map(|id| {
        let h = get_localize_str(id)?;
        if h.is_empty() {
            return None;
        }
        rest.strip_suffix(&h).map(|m| (m, h))
    }) else {
        return;
    };

    if let Some(formatted) = SingleModeUtils::format_year_month_parts(&year_str, month_str, &half_str)
    {
        Text::set_text(reserved_year_month, formatted.to_il2cpp_string());
    }
}

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, SingleModeRaceEntryViewController);

    let SetupReservedRace_addr =
        get_method_addr(SingleModeRaceEntryViewController, c"SetupReservedRace", 0);

    new_hook!(SetupReservedRace_addr, SetupReservedRace);

    unsafe {
        GETVIEW_ADDR = get_method_addr(SingleModeRaceEntryViewController, c"GetView", 0);
    }
}
