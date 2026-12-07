use crate::il2cpp::{symbols::get_method_addr, types::*};

use super::SingleModeUtils;

type GetYearMonthTextFn = extern "C" fn(this: *mut Il2CppObject, degree: i32, display_turn: i32) -> *mut Il2CppString;
extern "C" fn GetYearMonthText(this: *mut Il2CppObject, degree: i32, display_turn: i32) -> *mut Il2CppString {
    if let Some(res) = SingleModeUtils::format_year_month_text(degree, display_turn) {
        return res;
    }

    get_orig_fn!(GetYearMonthText, GetYearMonthTextFn)(this, degree, display_turn)
}

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, SingleModeRaceEntryViewModel);

    let GetYearMonthText_addr = get_method_addr(SingleModeRaceEntryViewModel, c"GetYearMonthText", 2);

    new_hook!(GetYearMonthText_addr, GetYearMonthText);
}
