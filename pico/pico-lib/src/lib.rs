#![no_std]

extern crate alloc;

pub mod at;
pub mod battery;
pub mod call;
pub mod gps;
pub mod gsm;
pub mod hexstr;
pub mod location;
pub mod network;
pub mod protocol;
pub mod service;
pub mod sms;
pub mod store;
pub mod urc;
pub mod utils;

#[cfg(test)]
mod defmt_test_stub {
    #[defmt::global_logger]
    struct TestLogger;

    unsafe impl defmt::Logger for TestLogger {
        fn acquire() {}
        unsafe fn flush() {}
        unsafe fn release() {}
        unsafe fn write(_bytes: &[u8]) {}
    }

    defmt::timestamp!("");

    #[defmt::panic_handler]
    fn panic() -> ! {
        core::panic!("defmt::panic!")
    }
}
