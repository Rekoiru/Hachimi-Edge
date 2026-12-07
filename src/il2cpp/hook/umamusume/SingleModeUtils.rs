use std::ffi::{c_void, CStr};
use std::ptr::null_mut;

use crate::{
    core::{template, Hachimi},
    il2cpp::{
        api::{
            il2cpp_class_from_type, il2cpp_class_get_methods, il2cpp_class_get_name,
            il2cpp_method_get_param, il2cpp_method_get_param_count,
        },
        ext::{Il2CppStringExt, StringExt},
        symbols::get_method_addr,
        types::*,
    },
};

use super::{Localize, MasterSingleModeTurn::SingleModeTurn, TextId};

type GetMonthTextByTurnFn = extern "C" fn(turn_set_id: i32, turn: i32) -> *mut Il2CppString;
extern "C" fn GetMonthTextByTurn(turn_set_id: i32, turn: i32) -> *mut Il2CppString {
    if let Some(format) = &Hachimi::instance().localized_data.load().config.month_text_format {
        struct Context {
            turn: *mut Il2CppObject
        }

        impl template::Context for Context {
            fn on_filter_eval(&mut self, _name: &str, args: &[template::Token]) -> Option<String> {
                if args.len() != 0 { return None; }
                match _name {
                    "month" => {
                        let text = GetMonthText(SingleModeTurn::get_Month(self.turn));
                        Some(unsafe { (*text).as_utf16str().to_string() })
                    },
                    "half" => {
                        let half = SingleModeTurn::get_Half(self.turn);
                        let text = Localize::Get(TextId::from_name(
                            if half == 1 { "SingleMode0237" } else { "SingleMode0238" }
                        ));
                        Some(unsafe { (*text).as_utf16str().to_string() })
                    },
                    _ => None
                }
            }
        }

        let turn = GetMasterTurn(turn_set_id, turn);
        return Hachimi::instance().template_parser
            .eval_with_context(format, &mut Context { turn })
            .to_il2cpp_string()
    }

    get_orig_fn!(GetMonthTextByTurn, GetMonthTextByTurnFn)(turn_set_id, turn)
}

pub(super) fn format_year_month_parts(
    year_str: &str,
    month_str: &str,
    half_str: &str,
) -> Option<String> {
    let config = &Hachimi::instance().localized_data.load().config;
    let ym_format = config.year_month_text_format.as_ref()?;

    let month_text = if let Some(m_format) = config.month_text_format.as_ref() {
        struct MonthContext<'a> {
            month_str: &'a str,
            half_str: &'a str,
        }
        impl template::Context for MonthContext<'_> {
            fn on_filter_eval(&mut self, name: &str, args: &[template::Token]) -> Option<String> {
                if !args.is_empty() {
                    return None;
                }
                match name {
                    "month" => Some(self.month_str.to_owned()),
                    "half" => Some(self.half_str.to_owned()),
                    _ => None,
                }
            }
        }
        Hachimi::instance()
            .template_parser
            .eval_with_context(m_format, &mut MonthContext { month_str, half_str })
    } else {
        format!("{}{}", month_str, half_str)
    };

    struct YearMonthContext<'a> {
        year_str: &'a str,
        month_text: &'a str,
    }
    impl template::Context for YearMonthContext<'_> {
        fn on_filter_eval(&mut self, name: &str, args: &[template::Token]) -> Option<String> {
            if !args.is_empty() {
                return None;
            }
            match name {
                "year" => Some(self.year_str.to_owned()),
                "month_text" => Some(self.month_text.to_owned()),
                _ => None,
            }
        }
    }

    Some(
        Hachimi::instance()
            .template_parser
            .eval_with_context(ym_format, &mut YearMonthContext {
                year_str,
                month_text: &month_text,
            }),
    )
}

pub(super) fn format_year_month_text(degree: i32, turn: i32) -> Option<*mut Il2CppString> {
    // Only format Junior (1), Classic (2), Senior (3); let None/Final use the game's original text.
    if !(1..=3).contains(&degree) {
        return None;
    }

    let format = Hachimi::instance()
        .localized_data
        .load()
        .config
        .year_month_text_format
        .clone()?;

    if unsafe { GETMONTHTEXTBYTURN1_ADDR == 0 } {
        return None;
    }

    struct Context {
        degree: i32,
        turn: i32,
    }

    impl template::Context for Context {
        fn on_filter_eval(&mut self, name: &str, args: &[template::Token]) -> Option<String> {
            if !args.is_empty() {
                return None;
            }
            match name {
                "year" => {
                    let text_id = match self.degree {
                        1 => "SingleMode0017",
                        2 => "SingleMode0018",
                        3 => "SingleMode0019",
                        _ => return None,
                    };
                    let text = Localize::Get(TextId::from_name(text_id));
                    if text.is_null() {
                        None
                    } else {
                        Some(unsafe { (*text).as_utf16str().to_string() })
                    }
                }
                "month_text" => {
                    let text = GetMonthTextByTurn1(self.turn);
                    if text.is_null() {
                        None
                    } else {
                        Some(unsafe { (*text).as_utf16str().to_string() })
                    }
                }
                _ => None,
            }
        }
    }

    Some(
        Hachimi::instance()
            .template_parser
            .eval_with_context(&format, &mut Context { degree, turn })
            .to_il2cpp_string(),
    )
}

type GetYearMonthText_ScenarioIdFn = extern "C" fn(scenario_id: i32, turn: i32) -> *mut Il2CppString;
extern "C" fn GetYearMonthText_ScenarioId(scenario_id: i32, turn: i32) -> *mut Il2CppString {
    if unsafe { GETDEGREETYPE_SCENARIOID_ADDR != 0 }
        && Hachimi::instance()
            .localized_data
            .load()
            .config
            .year_month_text_format
            .is_some()
    {
        let degree = GetDegreeType(scenario_id, turn);
        if let Some(res) = format_year_month_text(degree, turn) {
            return res;
        }
    }

    get_orig_fn!(GetYearMonthText_ScenarioId, GetYearMonthText_ScenarioIdFn)(scenario_id, turn)
}

fn get_method_2_addr_by_first_param(
    class: *mut Il2CppClass,
    name: &str,
    first_param_class_name: &str,
) -> usize {
    let mut iter: *mut c_void = null_mut();
    loop {
        let method = il2cpp_class_get_methods(class, &mut iter);
        if method.is_null() {
            break;
        }
        let method_name = unsafe { CStr::from_ptr((*method).name) };
        if method_name.to_str().ok() != Some(name) {
            continue;
        }
        if il2cpp_method_get_param_count(method) != 2 {
            continue;
        }
        let param = il2cpp_method_get_param(method, 0);
        if param.is_null() {
            continue;
        }
        let param_class = il2cpp_class_from_type(param);
        if param_class.is_null() {
            continue;
        }
        let param_name_ptr = il2cpp_class_get_name(param_class);
        if param_name_ptr.is_null() {
            continue;
        }
        let param_class_name = unsafe { CStr::from_ptr(param_name_ptr) };
        if param_class_name.to_str().ok() == Some(first_param_class_name) {
            return unsafe { (*method).methodPointer };
        }
    }
    warn!(
        "get_method_2_addr_by_first_param: SingleModeUtils::{}({}, int) = NULL",
        name, first_param_class_name
    );
    0
}

// MasterSingleModeTurn.SingleModeTurn
static mut GETMASTERTURN_ADDR: usize = 0;
impl_addr_wrapper_fn!(GetMasterTurn, GETMASTERTURN_ADDR, *mut Il2CppObject, turn_set_id: i32, turn: i32);

static mut GETMONTHTEXT_ADDR: usize = 0;
impl_addr_wrapper_fn!(GetMonthText, GETMONTHTEXT_ADDR, *mut Il2CppString, month: i32);

static mut GETDEGREETYPE_SCENARIOID_ADDR: usize = 0;
impl_addr_wrapper_fn!(GetDegreeType, GETDEGREETYPE_SCENARIOID_ADDR, i32, scenario_id: i32, turn: i32);

static mut GETMONTHTEXTBYTURN1_ADDR: usize = 0;
impl_addr_wrapper_fn!(GetMonthTextByTurn1, GETMONTHTEXTBYTURN1_ADDR, *mut Il2CppString, turn: i32);

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, SingleModeUtils);

    let GetMonthTextByTurn_addr = get_method_addr(SingleModeUtils, c"GetMonthTextByTurn", 2);
    let GetYearMonthText_ScenarioId_addr =
        get_method_2_addr_by_first_param(SingleModeUtils, "GetYearMonthText", "ScenarioId");

    new_hook!(GetMonthTextByTurn_addr, GetMonthTextByTurn);
    new_hook!(GetYearMonthText_ScenarioId_addr, GetYearMonthText_ScenarioId);

    unsafe {
        GETMASTERTURN_ADDR = get_method_addr(SingleModeUtils, c"GetMasterTurn", 2);
        GETMONTHTEXT_ADDR = get_method_addr(SingleModeUtils, c"GetMonthText", 1);
        GETDEGREETYPE_SCENARIOID_ADDR =
            get_method_2_addr_by_first_param(SingleModeUtils, "GetDegreeType", "ScenarioId");
        GETMONTHTEXTBYTURN1_ADDR = get_method_addr(SingleModeUtils, c"GetMonthTextByTurn", 1);
    }
}
