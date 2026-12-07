use crate::il2cpp::{symbols::get_method_addr, types::*};

static mut GET_RESERVEDRACEYEARMONTH_ADDR: usize = 0;
impl_addr_wrapper_fn!(get_ReservedRaceYearMonth, GET_RESERVEDRACEYEARMONTH_ADDR, *mut Il2CppObject, this: *mut Il2CppObject);

pub fn init(umamusume: *const Il2CppImage) {
    get_class_or_return!(umamusume, Gallop, SingleModeRaceEntryView);

    unsafe {
        GET_RESERVEDRACEYEARMONTH_ADDR = get_method_addr(SingleModeRaceEntryView, c"get_ReservedRaceYearMonth", 0);
    }
}
