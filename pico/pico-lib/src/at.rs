use atat::atat_derive::AtatResp;
use defmt::Format;

#[derive(Debug, Format, Clone, AtatResp)]
pub struct NoResponse;

pub trait PicoHW {
    fn sleep(&mut self, millis: u64) -> impl core::future::Future<Output = ()> + Send;
    fn set_led_high(&mut self);
    fn set_led_low(&mut self);
    fn power_on(&mut self) -> impl core::future::Future<Output = ()> + Send;
    fn power_off(&mut self) -> impl core::future::Future<Output = ()> + Send;
    fn rtc_now_millis(&mut self) -> i64;
    fn set_rtc_time(&mut self, millis: i64);
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
pub mod tests {
    use alloc::string::String as AString;
    use alloc::{collections::vec_deque::VecDeque, vec::Vec as AVec};
    use atat::{AtatCmd, heapless::Vec};

    use crate::at::PicoHW;

    pub fn zeros() -> Vec<u8, 127> {
        let mut buffer = Vec::<u8, 127>::new();
        for _ in 0..127 {
            let _ = buffer.push(0u8);
        }
        return buffer;
    }

    #[macro_export]
    macro_rules! cmd_serialization_tests {
        ($($name:ident: $value:expr,)*) => {
        $(
            #[test]
            fn $name() {
                let (cmd, text) = $value;
                let mut buffer = crate::at::tests::zeros();
                let written = cmd.write(&mut buffer);
                assert_eq!(text.len(), written);
                assert_eq!(core::str::from_utf8(&buffer[..written]).unwrap(), text);
            }
        )*
        }
    }

    #[derive(Default)]
    pub struct MockWriter;

    impl embedded_io_async::ErrorType for MockWriter {
        type Error = core::convert::Infallible;
    }

    impl embedded_io_async::Write for MockWriter {
        async fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
            Ok(buf.len())
        }

        async fn flush(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    #[derive(Default)]
    pub struct ClientMock<'a> {
        pub sent_commands: VecDeque<AString>,
        pub results: VecDeque<Result<&'a [u8], atat::InternalError<'a>>>,
        writer: MockWriter,
    }

    impl atat::asynch::AtatClient for ClientMock<'_> {
        type Writer = MockWriter;

        fn inner(&mut self) -> &mut Self::Writer {
            &mut self.writer
        }

        async fn send_with<Cmd: AtatCmd>(
            &mut self,
            _cmd: &Cmd,
            _write: impl AsyncFnOnce(
                &mut Self::Writer,
            ) -> Result<
                (),
                <Self::Writer as embedded_io_async::ErrorType>::Error,
            >,
        ) -> Result<Cmd::Response, atat::Error> {
            unimplemented!("send_with is not implemented for ClientMock")
        }

        async fn send<Cmd: AtatCmd>(&mut self, cmd: &Cmd) -> Result<Cmd::Response, atat::Error> {
            let mut buffer = crate::at::tests::zeros();
            let written = cmd.write(&mut buffer);
            let trimmed = core::str::from_utf8(&buffer[..written]).unwrap();
            self.sent_commands.push_back(AString::from(trimmed));
            cmd.parse(self.results.pop_front().expect("missing result"))
        }
    }

    #[derive(Default)]
    pub struct PicoMock {
        pub sleep_calls: AVec<u64>,
        pub set_led_high_calls: u32,
        pub set_led_low_calls: u32,
        pub power_on_calls: u32,
        pub power_off_calls: u32,
        pub uptime_millis: i64,
    }

    impl PicoHW for PicoMock {
        async fn sleep(&mut self, millis: u64) {
            self.sleep_calls.push(millis);
        }

        fn set_led_high(&mut self) {
            self.set_led_high_calls += 1;
        }

        fn set_led_low(&mut self) {
            self.set_led_low_calls += 1;
        }

        async fn power_on(&mut self) {
            self.power_on_calls += 1;
        }

        async fn power_off(&mut self) {
            self.power_off_calls += 1;
        }

        fn rtc_now_millis(&mut self) -> i64 {
            return self.uptime_millis;
        }

        fn set_rtc_time(&mut self, millis: i64) {
            self.uptime_millis = millis;
        }
    }
}
