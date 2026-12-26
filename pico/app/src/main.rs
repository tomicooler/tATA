#![no_std]
#![no_main]

#[cfg(all(feature = "rp2040", feature = "rp2350"))]
compile_error!("Features `rp2040` and `rp2350` are mutually exclusive.");

#[cfg(not(any(feature = "rp2040", feature = "rp2350")))]
compile_error!("Enable either the `rp2040` or `rp2350` feature.");

mod logger;

use atat::asynch::Client;
use atat::heapless::String;
use atat::{AtatIngress, DefaultDigester, Ingress, ResponseSlot, UrcChannel};
use cortex_m_rt::{ExceptionFrame, exception};
use defmt::*;
use embassy_executor::Spawner;
use embassy_futures::select::{Either3, select3};
use embassy_rp::Peri;
use embassy_rp::adc::{Adc, Channel, Config, InterruptHandler as AdcInterruptHandler};
#[cfg(feature = "rp2350")]
use embassy_rp::aon_timer::{AonTimer, Config as AonTimerConfig, DateTime, DayOfWeek};
use embassy_rp::bind_interrupts;
use embassy_rp::flash::{Async as FlashAsync, Flash};
use embassy_rp::gpio::{Level, Output, Pull};
#[cfg(feature = "rp2350")]
use embassy_rp::peripherals::POWMAN;
#[cfg(feature = "rp2040")]
use embassy_rp::peripherals::RTC;
use embassy_rp::peripherals::{DMA_CH0, FLASH, UART0, USB};
#[cfg(feature = "rp2040")]
use embassy_rp::rtc::{DateTime, DateTimeFilter, DayOfWeek, Rtc};
use embassy_rp::uart::{
    self, BufferedInterruptHandler, BufferedUart, BufferedUartRx, BufferedUartTx,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::{Channel as SyncChannel, Sender};
use embassy_sync::pubsub;
use embassy_time::{Duration, Timer, with_timeout};
use embedded_alloc::LlffHeap as Heap;
use panic_probe as _;
use pico_lib::service::{Configuration, DeviceStatus, Service};
use pico_lib::store::{
    KEY_CONFIG, KEY_STATUS, MAX_RECORD_SIZE, Store, decode_config, decode_status, encode_config,
    encode_status,
};
use sequential_storage::cache::{Cache, Uncached};
use sequential_storage::map::{MapConfig, MapStorage, Value};
use static_cell::StaticCell;

use embassy_rp::watchdog::{ResetReason, Watchdog};
use pico_lib::at;
use pico_lib::at::PicoHW;
use pico_lib::urc;

extern crate alloc;

#[global_allocator]
static HEAP: Heap = Heap::empty();

const INGRESS_BUF_SIZE: usize = 1024;
const URC_CAPACITY: usize = 16;
const URC_SUBSCRIBERS: usize = 1;
const ACTIONABLE_URC_CAPACITY: usize = 8;
#[cfg(feature = "rp2040")]
const FLASH_SIZE: usize = 2 * 1024 * 1024;
#[cfg(feature = "rp2040")]
const STORAGE_START: u32 = 0x1F_0000;
#[cfg(feature = "rp2040")]
const STORAGE_END: u32 = 0x20_0000;

#[cfg(feature = "rp2350")]
const FLASH_SIZE: usize = 4 * 1024 * 1024;
#[cfg(feature = "rp2350")]
const STORAGE_START: u32 = 0x3F_0000;
#[cfg(feature = "rp2350")]
const STORAGE_END: u32 = 0x40_0000;

bind_interrupts!(struct Irqs {
    UART0_IRQ => BufferedInterruptHandler<UART0>;
    ADC_IRQ_FIFO => AdcInterruptHandler;
    #[cfg(feature = "rp2040")]
    RTC_IRQ => embassy_rp::rtc::InterruptHandler;
    #[cfg(feature = "rp2350")]
    POWMAN_IRQ_TIMER => embassy_rp::aon_timer::InterruptHandler;
    DMA_IRQ_0 => embassy_rp::dma::InterruptHandler<DMA_CH0>;
    USBCTRL_IRQ => embassy_rp::usb::InterruptHandler<USB>;
});

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    info!("STARTING");
    {
        use core::mem::MaybeUninit;
        const HEAP_SIZE: usize = 4096;
        static HEAP_MEM: StaticCell<[MaybeUninit<u8>; HEAP_SIZE]> = StaticCell::new();
        unsafe { HEAP.init(HEAP_MEM.uninit().as_mut_ptr() as usize, HEAP_SIZE) }
    }
    let p = embassy_rp::init(Default::default());
    logger::spawn_usb(&spawner, p.USB, Irqs);

    Timer::after(Duration::from_secs(2)).await;
    info!("STARTED");

    let watchdog = Watchdog::new(p.WATCHDOG);
    log_reset_reason(&watchdog);
    spawner.spawn(watchdog_task(watchdog).unwrap());

    let mut pico = Pico {
        led: Output::new(p.PIN_25, Level::Low),
        power: Output::new(p.PIN_14, Level::Low),
        #[cfg(feature = "rp2040")]
        clock: BoardClock::new(p.RTC, Irqs),
        #[cfg(feature = "rp2350")]
        clock: BoardClock::new(p.POWMAN, Irqs),
    };

    let mut adc = Adc::new(p.ADC, Irqs, Config::default());
    let mut p26 = Channel::new_pin(p.PIN_26, Pull::None);
    let mut ts = Channel::new_temp_sensor(p.ADC_TEMP_SENSOR);

    let (tx_pin, rx_pin, uart) = (p.PIN_0, p.PIN_1, p.UART0);

    static INGRESS_BUF: StaticCell<[u8; INGRESS_BUF_SIZE]> = StaticCell::new();
    static TX_BUF: StaticCell<[u8; 1024]> = StaticCell::new();
    static RX_BUF: StaticCell<[u8; 512]> = StaticCell::new();
    let uart = BufferedUart::new(
        uart,
        tx_pin,
        rx_pin,
        Irqs,
        TX_BUF.init([0; 1024]),
        RX_BUF.init([0; 512]),
        uart::Config::default(),
    );
    let (writer, reader) = uart.split();
    let writer = ReliableUartTx(writer);

    static RES_SLOT: ResponseSlot<INGRESS_BUF_SIZE> = ResponseSlot::new();
    static URC_CHANNEL: UrcChannel<urc::Urc, URC_CAPACITY, URC_SUBSCRIBERS> = UrcChannel::new();
    let ingress = Ingress::new(
        DefaultDigester::<urc::Urc>::default(),
        INGRESS_BUF.init([0; INGRESS_BUF_SIZE]),
        &RES_SLOT,
        &URC_CHANNEL,
    );
    static BUF: StaticCell<[u8; 2048]> = StaticCell::new();
    let mut client = Client::new(
        writer,
        &RES_SLOT,
        BUF.init([0; 2048]),
        atat::Config::default(),
    );

    spawner.spawn(ingress_task(ingress, reader).unwrap());

    let flash = Flash::<FLASH, FlashAsync, FLASH_SIZE>::new(p.FLASH, p.DMA_CH0, Irqs);
    let mut store = FlashStore::new(flash);

    let default_cfg = Configuration {
        phone_number: String::new(),
        sms_password: String::try_from("12345").unwrap(),
        service_enabled: true,
        locator_poll_count: 60,
        check_period_seconds: 15 * 60,
        call_after_boot: true,
        debug_alerts: true,
        battery_alerts: true,
        detect_parking: true,
        keep_n_sms: 20,
    };
    let default_status = DeviceStatus {
        last_big_location_change: 0,
        location: None,
        park_location: None,
        battery: 1.0f32,
        last_battery_alert: 0,
    };

    let cfg = match store.load_config().await {
        Some(cfg) => cfg,
        None => {
            info!("No stored config found, saving defaults");
            store.save_config(&default_cfg).await;
            default_cfg
        }
    };
    let status = match store.load_status().await {
        Some(status) => status,
        None => {
            info!("No stored status found, starting fresh");
            default_status
        }
    };

    let mut service = Service::new(cfg, status);

    service.init(&mut client, &mut pico).await;

    // Subscribe only after `service.init` finishes, and continuously drain `URC_CHANNEL` in a
    // dedicated task so a burst of unsolicited lines (e.g. repeated `RING`s during a long GPS
    // refresh) can never fill `URC_CHANNEL` and deadlock `ingress_task`.
    static URC_EVENTS: SyncChannel<CriticalSectionRawMutex, urc::Urc, ACTIONABLE_URC_CAPACITY> =
        SyncChannel::new();
    let sub = URC_CHANNEL.subscribe().unwrap();
    spawner.spawn(urc_filter_task(sub, URC_EVENTS.sender()).unwrap());

    pico.clock.schedule_initial_alarm();

    loop {
        let call_remaining_ms = service
            .active_call_deadline_ms()
            .map(|deadline| (deadline - pico.rtc_now_millis()).max(0) as u64);
        let call_timeout = async {
            match call_remaining_ms {
                Some(ms) => Timer::after(Duration::from_millis(ms)).await,
                None => core::future::pending::<()>().await,
            }
        };

        match select3(
            pico.clock.wait_for_alarm(),
            URC_EVENTS.receive(),
            call_timeout,
        )
        .await
        {
            // Alarm triggered
            Either3::First(_) => {
                pico.set_led_high();
                let dt = pico.clock.now();
                info!(
                    "ALARM TRIGGERED! Now: {}-{:02}-{:02} {}:{:02}:{:02} Pin26 ADC: {} Temperature: {}",
                    dt.year,
                    dt.month,
                    dt.day,
                    dt.hour,
                    dt.minute,
                    dt.second,
                    adc.read(&mut p26).await.unwrap(),
                    convert_to_celsius(adc.read(&mut ts).await.unwrap())
                );

                if service.cfg.service_enabled {
                    service
                        .update_battery(&mut client, &mut pico, &mut store)
                        .await;
                    service.refresh(&mut client, &mut pico, &mut store).await;
                }

                pico.clock
                    .schedule_periodic_alarm(service.cfg.check_period_seconds);
                pico.set_led_low();
            }
            // Unsolicited Message
            Either3::Second(u) => {
                pico.set_led_high();
                let dt = pico.clock.now();
                info!(
                    "URC! Now: {}-{:02}-{:02} {}:{:02}:{:02} Pin26 ADC: {} Temperature: {}",
                    dt.year,
                    dt.month,
                    dt.day,
                    dt.hour,
                    dt.minute,
                    dt.second,
                    adc.read(&mut p26).await.unwrap(),
                    convert_to_celsius(adc.read(&mut ts).await.unwrap())
                );
                match u {
                    urc::Urc::ClipUrc(v) => {
                        service
                            .handle_incoming_call(&mut client, &mut pico, &v.number)
                            .await;
                    }
                    urc::Urc::NewMessageIndicationUrc(v) => {
                        service
                            .handle_sms(&mut client, &mut pico, &mut store, v.index as u32)
                            .await;
                    }
                    urc::Urc::NoCarrier
                    | urc::Urc::Busy
                    | urc::Urc::NoAnswer
                    | urc::Urc::NoDialtone => {
                        service.handle_call_ended();
                    }
                    _ => (),
                }
                pico.set_led_low();
            }
            // Active call timeout expired
            Either3::Third(_) => {
                pico.set_led_high();
                service.handle_call_timeout(&mut client, &mut pico).await;
                pico.set_led_low();
            }
        }
    }
}

/// Workaround for `embassy-rp` 0.10 `BufferedUart` TX wrap-around stall:
/// when the contiguous tail slice before ring wrap is < 16 bytes (RP2040/RP2350 PL011 TX FIFO
/// half-full interrupt threshold), TXRIS never re-triggers until `UART0_IRQ` is pended again.
struct ReliableUartTx(BufferedUartTx);

impl embedded_io_async::ErrorType for ReliableUartTx {
    type Error = uart::Error;
}

impl embedded_io_async::Write for ReliableUartTx {
    async fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        loop {
            match with_timeout(Duration::from_millis(10), self.0.write(buf)).await {
                Ok(res) => return res,
                Err(_) => cortex_m::peripheral::NVIC::pend(embassy_rp::pac::Interrupt::UART0_IRQ),
            }
        }
    }

    async fn flush(&mut self) -> Result<(), Self::Error> {
        loop {
            match with_timeout(Duration::from_millis(10), self.0.flush()).await {
                Ok(res) => return res,
                Err(_) => cortex_m::peripheral::NVIC::pend(embassy_rp::pac::Interrupt::UART0_IRQ),
            }
        }
    }
}

#[embassy_executor::task]
async fn urc_filter_task(
    mut sub: atat::UrcSubscription<'static, urc::Urc, URC_CAPACITY, URC_SUBSCRIBERS>,
    tx: Sender<'static, CriticalSectionRawMutex, urc::Urc, ACTIONABLE_URC_CAPACITY>,
) -> ! {
    loop {
        match sub.next_message().await {
            pubsub::WaitResult::Message(u) => match u {
                urc::Urc::ClipUrc(_)
                | urc::Urc::NewMessageIndicationUrc(_)
                | urc::Urc::NoCarrier
                | urc::Urc::Busy
                | urc::Urc::NoAnswer
                | urc::Urc::NoDialtone => {
                    if tx.try_send(u).is_err() {
                        warn!("Actionable URC queue full, dropping event");
                    }
                }
                _ => (),
            },
            pubsub::WaitResult::Lagged(b) => {
                info!("Urc Lagged messages: {}", b);
            }
        }
    }
}

#[embassy_executor::task]
async fn ingress_task(
    mut ingress: Ingress<
        'static,
        DefaultDigester<urc::Urc>,
        urc::Urc,
        INGRESS_BUF_SIZE,
        URC_CAPACITY,
        URC_SUBSCRIBERS,
    >,
    mut reader: BufferedUartRx,
) -> ! {
    info!("INGRESS TASK SPAWNED");
    ingress.read_from(&mut reader).await
}

fn log_reset_reason(watchdog: &Watchdog) {
    let wdog = match watchdog.reset_reason() {
        Some(ResetReason::TimedOut) => "TimedOut",
        Some(ResetReason::Forced) => "Forced",
        None => "None",
    };
    #[cfg(feature = "rp2040")]
    {
        let r = embassy_rp::pac::VREG_AND_CHIP_RESET.chip_reset().read();
        info!(
            "RESET REASON: watchdog={} had_por={} had_run={} had_psm_restart={}",
            wdog,
            r.had_por(),
            r.had_run(),
            r.had_psm_restart(),
        );
    }
    #[cfg(feature = "rp2350")]
    {
        let r = embassy_rp::pac::POWMAN.chip_reset().read();
        info!(
            "RESET REASON: watchdog={} had_por={} had_bor={} had_run_low={} had_dp_reset_req={} had_glitch_detect={}",
            wdog,
            r.had_por(),
            r.had_bor(),
            r.had_run_low(),
            r.had_dp_reset_req(),
            r.had_glitch_detect(),
        );
    }
}

#[exception]
unsafe fn HardFault(ef: &ExceptionFrame) -> ! {
    let msp = cortex_m::register::msp::read();
    error!(
        "HARDFAULT: pc={:#010x} lr={:#010x} xpsr={:#010x} msp={:#010x} r0={:#010x} r1={:#010x} r2={:#010x} r3={:#010x} r12={:#010x}",
        ef.pc(),
        ef.lr(),
        ef.xpsr(),
        msp,
        ef.r0(),
        ef.r1(),
        ef.r2(),
        ef.r3(),
        ef.r12(),
    );
    loop {
        cortex_m::asm::nop();
    }
}

#[embassy_executor::task]
async fn watchdog_task(mut watchdog: Watchdog) -> ! {
    info!("WATCHDOG TASK SPAWNED");
    const WATCHDOG_TIMEOUT: Duration = Duration::from_millis(6000);
    watchdog.start(WATCHDOG_TIMEOUT);
    loop {
        Timer::after_millis(2000).await;
        debug!("    WATCHDOG FEED");
        watchdog.feed(WATCHDOG_TIMEOUT);
    }
}

fn convert_to_celsius(raw_temp: u16) -> f32 {
    // According to the temperature sensor section of the RP2040/RP2350 datasheets
    let temp = 27.0 - (raw_temp as f32 * 3.3 / 4096.0 - 0.706) / 0.001721;
    let sign = if temp < 0.0 { -1.0 } else { 1.0 };
    let rounded_temp_x10: i16 = ((temp * 10.0) + 0.5 * sign) as i16;
    (rounded_temp_x10 as f32) / 10.0
}

struct FlashStore<'d> {
    storage: MapStorage<
        u8,
        Flash<'d, FLASH, FlashAsync, FLASH_SIZE>,
        Cache<Uncached, Uncached, Uncached, u8>,
    >,
    data_buf: [u8; MAX_RECORD_SIZE + 16],
}

impl<'d> FlashStore<'d> {
    fn new(flash: Flash<'d, FLASH, FlashAsync, FLASH_SIZE>) -> Self {
        let storage = MapStorage::new(
            flash,
            const { MapConfig::new(STORAGE_START..STORAGE_END) },
            Cache::new_uncached(),
        );
        Self {
            storage,
            data_buf: [0u8; MAX_RECORD_SIZE + 16],
        }
    }

    async fn load_config(&mut self) -> Option<Configuration> {
        match self
            .storage
            .fetch_item::<&[u8]>(&mut self.data_buf, &KEY_CONFIG)
            .await
        {
            Ok(Some(bytes)) => match decode_config(bytes) {
                Some(cfg) => Some(cfg),
                None => {
                    warn!("Stored config invalid or schema mismatch, using defaults");
                    None
                }
            },
            Ok(None) => None,
            Err(e) => {
                warn!("Flash read error (config): {:?}", e);
                None
            }
        }
    }

    async fn load_status(&mut self) -> Option<DeviceStatus> {
        match self
            .storage
            .fetch_item::<&[u8]>(&mut self.data_buf, &KEY_STATUS)
            .await
        {
            Ok(Some(bytes)) => match decode_status(bytes) {
                Some(status) => Some(status),
                None => {
                    warn!("Stored status invalid or schema mismatch, using defaults");
                    None
                }
            },
            Ok(None) => None,
            Err(e) => {
                warn!("Flash read error (status): {:?}", e);
                None
            }
        }
    }
}

impl Store for FlashStore<'_> {
    async fn save_config(&mut self, cfg: &Configuration) {
        let mut enc_buf = [0u8; MAX_RECORD_SIZE];
        let Ok(encoded) = encode_config(cfg, &mut enc_buf) else {
            warn!("Failed to encode config for flash");
            return;
        };
        if let Err(e) = self
            .storage
            .store_item_generic::<dyn Value + Sync>(&mut self.data_buf, &KEY_CONFIG, &encoded)
            .await
        {
            warn!("Flash write error (config): {:?}", e);
        }
    }

    async fn save_status(&mut self, status: &DeviceStatus) {
        let mut enc_buf = [0u8; MAX_RECORD_SIZE];
        let Ok(encoded) = encode_status(status, &mut enc_buf) else {
            warn!("Failed to encode status for flash");
            return;
        };
        if let Err(e) = self
            .storage
            .store_item_generic::<dyn Value + Sync>(&mut self.data_buf, &KEY_STATUS, &encoded)
            .await
        {
            warn!("Flash write error (status): {:?}", e);
        }
    }
}

#[cfg(feature = "rp2040")]
struct BoardClock<'a> {
    rtc: Rtc<'a, RTC>,
    alarm_target_ms: Option<u64>,
}

#[cfg(feature = "rp2040")]
impl<'a> BoardClock<'a> {
    fn new(rtc: Peri<'a, RTC>, irqs: Irqs) -> Self {
        let mut rtc = Rtc::new(rtc, irqs);
        if !rtc.is_running() {
            let now = DateTime {
                year: 2000,
                month: 1,
                day: 1,
                day_of_week: DayOfWeek::Saturday,
                hour: 0,
                minute: 0,
                second: 0,
            };
            rtc.set_datetime(now).unwrap();
            // The rp2040 chip will always add a Feb 29th on every year that is divisible by 4,
            // but this may be incorrect (e.g. on century years)
            rtc.set_leap_year_check(false);
        }
        Self {
            rtc,
            alarm_target_ms: None,
        }
    }

    fn now(&self) -> DateTime {
        self.rtc.now().unwrap()
    }

    fn now_millis(&self) -> i64 {
        self.now().timestamp_millis().unwrap() as i64
    }

    fn set_time_millis(&mut self, millis: i64) {
        let old_ms = self.now_millis().max(0) as u64;
        let new_ms = millis.max(0) as u64;
        self.rtc
            .set_datetime(DateTime::from_timestamp_millis(new_ms).unwrap())
            .unwrap();
        if let Some(alarm_ms) = self.alarm_target_ms {
            let remaining = alarm_ms.saturating_sub(old_ms).max(1000);
            self.schedule_alarm_at(new_ms.saturating_add(remaining));
        }
    }

    fn schedule_initial_alarm(&mut self) {
        self.schedule_alarm_secs(30);
    }

    fn schedule_periodic_alarm(&mut self, check_period_seconds: u32) {
        self.schedule_alarm_secs(check_period_seconds.max(1) as u64);
    }

    fn schedule_alarm_secs(&mut self, secs: u64) {
        let target_ms = (self.now_millis().max(0) as u64).saturating_add(secs.saturating_mul(1000));
        self.schedule_alarm_at(target_ms);
    }

    fn schedule_alarm_at(&mut self, target_ms: u64) {
        self.alarm_target_ms = Some(target_ms);
        let target = DateTime::from_timestamp_millis(target_ms).unwrap();
        self.rtc.schedule_alarm(
            DateTimeFilter::default()
                .year(target.year)
                .month(target.month)
                .day(target.day)
                .hour(target.hour)
                .minute(target.minute)
                .second(target.second),
        );
    }

    async fn wait_for_alarm(&mut self) {
        self.rtc.wait_for_alarm().await;
        self.alarm_target_ms = None;
    }
}

#[cfg(feature = "rp2350")]
struct BoardClock<'a> {
    timer: AonTimer<'a>,
    alarm_target_ms: Option<u64>,
}

#[cfg(feature = "rp2350")]
impl<'a> BoardClock<'a> {
    fn new(powman: Peri<'a, POWMAN>, irqs: Irqs) -> Self {
        let mut timer = AonTimer::new(powman, irqs, AonTimerConfig::default());
        if !timer.is_running() {
            let now = DateTime {
                year: 2000,
                month: 1,
                day: 1,
                day_of_week: DayOfWeek::Saturday,
                hour: 0,
                minute: 0,
                second: 0,
            };
            timer.set_datetime(now).unwrap();
            timer.start();
        }
        Self {
            timer,
            alarm_target_ms: None,
        }
    }

    fn now(&self) -> DateTime {
        self.timer.now_as_datetime().unwrap()
    }

    fn now_millis(&self) -> i64 {
        self.timer.now() as i64
    }

    fn set_time_millis(&mut self, millis: i64) {
        let old_ms = self.timer.now();
        let new_ms = millis.max(0) as u64;
        let was_running = self.timer.is_running();
        if was_running {
            self.timer.stop();
        }
        self.timer.set_counter(new_ms);
        if was_running {
            self.timer.start();
        }
        if let Some(alarm_ms) = self.alarm_target_ms {
            let remaining = alarm_ms.saturating_sub(old_ms).max(1);
            let next_alarm = new_ms.saturating_add(remaining);
            self.alarm_target_ms = Some(next_alarm);
            let _ = self.timer.set_alarm(next_alarm);
        }
    }

    fn schedule_initial_alarm(&mut self) {
        self.schedule_alarm_secs(30);
    }

    fn schedule_periodic_alarm(&mut self, check_period_seconds: u32) {
        self.schedule_alarm_secs(check_period_seconds.max(1) as u64);
    }

    fn schedule_alarm_secs(&mut self, secs: u64) {
        let alarm_ms = self.timer.now().saturating_add(secs.saturating_mul(1000));
        self.alarm_target_ms = Some(alarm_ms);
        let _ = self.timer.set_alarm(alarm_ms);
    }

    async fn wait_for_alarm(&mut self) {
        self.timer.wait_for_alarm().await;
        self.alarm_target_ms = None;
    }
}

struct Pico<'a> {
    led: Output<'a>,
    power: Output<'a>,
    clock: BoardClock<'a>,
}

impl at::PicoHW for Pico<'_> {
    async fn sleep(&mut self, millis: u64) {
        Timer::after(Duration::from_millis(millis)).await
    }

    fn set_led_high(&mut self) {
        self.led.set_high();
    }

    fn set_led_low(&mut self) {
        self.led.set_low();
    }

    async fn power_on(&mut self) {
        // SIM868_Series_Hardware_Design_V1.07.pdf §5.3.1 (Figure 15, p. 26)
        //   - Pull PWRKEY low for t > 1s (PIN_14 high drives the NPN inverter)
        //   - Keep below 1.5s so an already-on module is not triggered to power off
        //   - Serial port becomes active at t > 3.2s after PWRKEY falls
        info!("Sim868 power on");
        self.led.set_high();
        self.power.set_high();
        Timer::after_millis(1200).await;
        self.power.set_low();
        self.led.set_low();

        Timer::after_millis(3500).await;
        info!("Sim868 power on sequence complete");
    }

    async fn power_off(&mut self) {
        // SIM868_Series_Hardware_Design_V1.07.pdf §5.3.2.1 & §5.3.2.3 (Figures 16-17, pp. 27-28)
        //   - Pull PWRKEY low for 1.5s < T1 < 33s (> 33s forces a restart)
        //   - STATUS goes low at T2 >= 2s from falling edge, then wait T3 > 800ms before power on
        info!("Sim868 power off");
        self.led.set_high();
        self.power.set_high();
        Timer::after_millis(1600).await;
        self.power.set_low();
        self.led.set_low();

        Timer::after_millis(3000).await;
        info!("Sim868 power off sequence complete");
    }

    fn rtc_now_millis(&mut self) -> i64 {
        self.clock.now_millis()
    }

    fn set_rtc_time(&mut self, millis: i64) {
        self.clock.set_time_millis(millis);
    }
}
