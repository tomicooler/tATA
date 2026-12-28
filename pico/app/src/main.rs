#![no_std]
#![no_main]

#[cfg(all(feature = "rp2040", feature = "rp2350"))]
compile_error!("Features `rp2040` and `rp2350` are mutually exclusive.");

#[cfg(not(any(feature = "rp2040", feature = "rp2350")))]
compile_error!("Enable either the `rp2040` or `rp2350` feature.");

mod logger;

use atat::asynch::{AtatClient, Client};
use atat::heapless::String;
use atat::{AtatCmd, AtatIngress, Ingress, ResponseSlot, UrcChannel};
use cortex_m_rt::{ExceptionFrame, exception};
use defmt::*;
use embassy_executor::Spawner;
use embassy_futures::select::{Either5, select, select5};
use embassy_rp::Peri;
use embassy_rp::adc::{Adc, Channel, Config as AdcConfig};
#[cfg(feature = "rp2350")]
use embassy_rp::aon_timer::{AonTimer, Config as AonTimerConfig, DateTime, DayOfWeek};
use embassy_rp::bind_interrupts;
use embassy_rp::clocks::{
    AdcClkConfig, AdcClkSrc, ClockConfig, CoreVoltage, PeriClkSrc, PllConfig, RefClkConfig,
    RefClkSrc, SysClkConfig, SysClkSrc, UsbClkConfig, UsbClkSrc, XoscConfig,
};
#[cfg(feature = "rp2040")]
use embassy_rp::clocks::{RtcClkConfig, RtcClkSrc};
use embassy_rp::config::Config as RpConfig;
use embassy_rp::flash::{Async as FlashAsync, Flash};
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::interrupt::{InterruptExt, Priority};
use embassy_rp::pac;
#[cfg(feature = "rp2350")]
use embassy_rp::peripherals::POWMAN;
#[cfg(feature = "rp2040")]
use embassy_rp::peripherals::RTC;
use embassy_rp::peripherals::{ADC, ADC_TEMP_SENSOR, DMA_CH0, FLASH, PIN_26, UART0, USB};
#[cfg(feature = "rp2040")]
use embassy_rp::rtc::{DateTime, DateTimeFilter, DayOfWeek, Rtc};
use embassy_rp::uart::{
    self, BufferedInterruptHandler, BufferedUart, BufferedUartRx, BufferedUartTx,
};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::{Channel as SyncChannel, Sender};
use embassy_sync::pubsub;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use embedded_alloc::LlffHeap as Heap;
use embedded_io_async::{Read as AsyncRead, Write as AsyncWrite};
use panic_probe as _;
use pico_lib::network::{AtWake, FIXED_BAUD_RATE};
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

const INGRESS_BUF_SIZE: usize = 2048;
const URC_CAPACITY: usize = 16;
const URC_SUBSCRIBERS: usize = 1;
const ACTIONABLE_URC_CAPACITY: usize = 8;

/// Signaled by `usb_power_task` when USB/charging power (VBUS) rises from LOW to HIGH
/// while the Pico is already running on battery.
static CHARGE_STARTED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Signaled by `MonitoringUartRx` or `ResilientDigester` whenever a UART RX framing/read error
/// or corrupted URC is seen, prompting an `AT+CMGL="REC UNREAD",1` sweep in the main loop.
static SMS_SCAN_NEEDED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

fn signal_sms_scan() {
    SMS_SCAN_NEEDED.signal(());
}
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
    let mut p = embassy_rp::init(low_power_clock_config());
    init_low_power_hardware();

    // PIN_24 is VBUS sense on both Raspberry Pi Pico (RP2040) and Pico 2 (RP2350).
    // Only spin up PLL_USB + USB CDC-ACM while VBUS is present; when running on battery
    // (or after the car ignition turns off USB power), PLL_USB and USBCTRL power down and
    // the MCU runs directly off the 12 MHz XOSC crystal.
    let vbus = Input::new(p.PIN_24, Pull::None);
    let booted_on_usb = vbus.is_high();
    if booted_on_usb {
        enter_usb_clocks();
    } else {
        enter_battery_clocks();
    }
    spawner.spawn(usb_power_task(p.USB, vbus, booted_on_usb).unwrap());

    if booted_on_usb {
        Timer::after(Duration::from_secs(2)).await;
    }
    info!("STARTED (usb_vbus={})", booted_on_usb);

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

    let (tx_pin, rx_pin, uart) = (p.PIN_0, p.PIN_1, p.UART0);

    static INGRESS_BUF: StaticCell<[u8; INGRESS_BUF_SIZE]> = StaticCell::new();
    static TX_BUF: StaticCell<[u8; 1024]> = StaticCell::new();
    static RX_BUF: StaticCell<[u8; 1024]> = StaticCell::new();
    let mut uart_cfg = uart::Config::default();
    uart_cfg.baudrate = FIXED_BAUD_RATE;
    let mut uart = BufferedUart::new(
        uart,
        tx_pin,
        rx_pin,
        Irqs,
        TX_BUF.init([0; 1024]),
        RX_BUF.init([0; 1024]),
        uart_cfg,
    );
    // Keep UART0_IRQ at highest priority so UART bursts (e.g. NITZ URCs, +CMGR, +CENG)
    // always preempt USB / GPIO / DMA interrupts before the 32-byte PL011 RX FIFO can overflow.
    embassy_rp::interrupt::UART0_IRQ.set_priority(Priority::P0);
    embassy_rp::interrupt::USBCTRL_IRQ.set_priority(Priority::P2);
    ensure_modem_baud(&mut uart, &mut pico).await;
    let (writer, reader) = uart.split();
    let writer = ReliableUartTx(writer);
    let reader = MonitoringUartRx(reader);

    static RES_SLOT: ResponseSlot<INGRESS_BUF_SIZE> = ResponseSlot::new();
    static URC_CHANNEL: UrcChannel<urc::Urc, URC_CAPACITY, URC_SUBSCRIBERS> = UrcChannel::new();
    let ingress = Ingress::new(
        urc::ResilientDigester::new(signal_sms_scan as fn()),
        INGRESS_BUF.init([0; INGRESS_BUF_SIZE]),
        &RES_SLOT,
        &URC_CHANNEL,
    );
    static BUF: StaticCell<[u8; 2048]> = StaticCell::new();
    let raw_client = Client::new(
        writer,
        &RES_SLOT,
        BUF.init([0; 2048]),
        atat::Config::default(),
    );
    let mut client = WakingAtatClient::new(raw_client);

    spawner.spawn(ingress_task(ingress, reader).unwrap());

    let flash = Flash::<FLASH, FlashAsync, FLASH_SIZE>::new(p.FLASH, p.DMA_CH0, Irqs);
    let mut store = FlashStore::new(flash);

    let default_cfg = Configuration {
        phone_number: String::new(),
        sms_password: String::try_from("12345").unwrap(),
        service_enabled: true,
        locator_poll_count: 60,
        check_period_seconds: 15 * 60,
        call_on_power: true,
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

    // Sweep any SMS messages received while powered off or during boot/init.
    service
        .process_unread_sms(&mut client, &mut pico, &mut store)
        .await;

    pico.clock.schedule_initial_alarm();
    // Discard any VBUS / UART-glitch signals seen during `service.init` and the initial sweep.
    CHARGE_STARTED.reset();
    SMS_SCAN_NEEDED.reset();

    const GLITCH_SCAN_COOLDOWN: Duration = Duration::from_secs(5);
    let mut last_glitch_scan: Option<Instant> = None;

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

        match select5(
            pico.clock.wait_for_alarm(),
            URC_EVENTS.receive(),
            call_timeout,
            CHARGE_STARTED.wait(),
            SMS_SCAN_NEEDED.wait(),
        )
        .await
        {
            // Alarm triggered
            Either5::First(_) => {
                pico.set_led_high();
                let dt = pico.clock.now();
                let (p26_raw, temp_c) =
                    read_diagnostics(&mut p.ADC, &mut p.PIN_26, &mut p.ADC_TEMP_SENSOR);
                info!(
                    "ALARM TRIGGERED! Now: {}-{:02}-{:02} {}:{:02}:{:02} Pin26 ADC: {} Temperature: {}",
                    dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second, p26_raw, temp_c
                );

                // Always sweep unread SMS on periodic wake so commands (e.g. `service on`)
                // cannot stay stranded even if a one-shot `+CMTI` URC was lost.
                service
                    .process_unread_sms(&mut client, &mut pico, &mut store)
                    .await;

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
            Either5::Second(u) => {
                pico.set_led_high();
                let dt = pico.clock.now();
                let (p26_raw, temp_c) =
                    read_diagnostics(&mut p.ADC, &mut p.PIN_26, &mut p.ADC_TEMP_SENSOR);
                info!(
                    "URC! Now: {}-{:02}-{:02} {}:{:02}:{:02} Pin26 ADC: {} Temperature: {}",
                    dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second, p26_raw, temp_c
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
            Either5::Third(_) => {
                pico.set_led_high();
                service.handle_call_timeout(&mut client, &mut pico).await;
                pico.set_led_low();
            }
            // USB / charging power connected while running on battery
            Either5::Fourth(_) => {
                pico.set_led_high();
                service
                    .handle_charging_started(&mut client, &mut pico, Instant::now().as_millis())
                    .await;
                pico.set_led_low();
            }
            // UART RX framing error or corrupt URC: sweep unread SMS after a short debounce
            Either5::Fifth(_) => {
                // Coalesce multi-byte framing bursts and let any immediately following valid
                // URC (e.g. `+CLIP` after a mangled `RING`) drain first.
                Timer::after(Duration::from_millis(500)).await;
                if let Some(prev) = last_glitch_scan {
                    let elapsed = Instant::now().saturating_duration_since(prev);
                    if elapsed < GLITCH_SCAN_COOLDOWN {
                        Timer::after(GLITCH_SCAN_COOLDOWN - elapsed).await;
                    }
                }
                SMS_SCAN_NEEDED.reset();
                last_glitch_scan = Some(Instant::now());
                pico.set_led_high();
                info!("UART RX glitch detected; sweeping unread SMS");
                service
                    .process_unread_sms(&mut client, &mut pico, &mut store)
                    .await;
                pico.set_led_low();
            }
        }
    }
}

/// Wraps `BufferedUartRx` so any UART RX framing/overrun/break error signals `SMS_SCAN_NEEDED`,
/// allowing the main loop to recover unread SMS whose one-shot `+CMTI` URC was lost.
struct MonitoringUartRx(BufferedUartRx);

impl embedded_io_async::ErrorType for MonitoringUartRx {
    type Error = uart::Error;
}

impl embedded_io_async::Read for MonitoringUartRx {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        let res = self.0.read(buf).await;
        if res.is_err() {
            SMS_SCAN_NEEDED.signal(());
        }
        res
    }
}

const LEGACY_BAUD_RATE: u32 = 115_200;

async fn uart_write_reliable(uart: &mut BufferedUart, data: &[u8]) {
    let mut written = 0;
    while written < data.len() {
        match with_timeout(Duration::from_millis(10), uart.write(&data[written..])).await {
            Ok(Ok(n)) => written += n,
            Ok(Err(_)) => break,
            Err(_) => cortex_m::peripheral::NVIC::pend(embassy_rp::pac::Interrupt::UART0_IRQ),
        }
    }
    let _ = with_timeout(Duration::from_millis(20), uart.flush()).await;
}

async fn uart_drain_rx(uart: &mut BufferedUart) {
    let mut scratch = [0u8; 64];
    while let Ok(Ok(n)) = with_timeout(Duration::from_millis(5), uart.read(&mut scratch)).await {
        if n == 0 {
            break;
        }
    }
}

/// Sends a wake pulse (`\x1bAT\r`), waits 150 ms for SIM868 `AT+CSCLK=2` wakeup, then sends
/// `AT\r` and returns `true` if `OK` is observed within 300 ms at the current UART baud rate.
async fn probe_at_ok(uart: &mut BufferedUart) -> bool {
    uart_drain_rx(uart).await;
    uart_write_reliable(uart, b"\x1bAT\r").await;
    Timer::after(Duration::from_millis(150)).await;
    uart_drain_rx(uart).await;
    uart_write_reliable(uart, b"AT\r").await;

    let mut resp = [0u8; 64];
    let mut len = 0usize;
    let deadline = Instant::now() + Duration::from_millis(300);
    while Instant::now() < deadline && len < resp.len() {
        let rem = deadline.saturating_duration_since(Instant::now());
        match with_timeout(rem, uart.read(&mut resp[len..])).await {
            Ok(Ok(n)) if n > 0 => {
                len += n;
                if resp[..len].windows(2).any(|w| w == b"OK") {
                    return true;
                }
            }
            Ok(Err(_)) => continue,
            _ => break,
        }
    }
    false
}

/// One-time seamless migration for SIM868 modules whose NVRAM still has `AT+IPR=115200` saved
/// from older firmware. If the modem already answers at `FIXED_BAUD_RATE` (38400, or factory
/// autobaud `AT+IPR=0`), this finishes in ~160 ms. Otherwise it checks `115200` (powering on
/// once if needed), disables `AT+CSCLK`, switches to `38400`, and persists with `AT&W`.
async fn ensure_modem_baud(uart: &mut BufferedUart, pico: &mut Pico<'_>) {
    uart.set_baudrate(FIXED_BAUD_RATE);
    if probe_at_ok(uart).await {
        uart_drain_rx(uart).await;
        return;
    }

    for attempt in 0..2 {
        uart.set_baudrate(LEGACY_BAUD_RATE);
        if probe_at_ok(uart).await {
            info!(
                "SIM868 responded at legacy {} baud; migrating to {} baud",
                LEGACY_BAUD_RATE, FIXED_BAUD_RATE
            );
            // Disable slow-clock sleep before AT&W so AT+CSCLK=2 is not saved into NVRAM.
            uart_write_reliable(uart, b"AT+CSCLK=0\r").await;
            Timer::after(Duration::from_millis(100)).await;
            uart_drain_rx(uart).await;

            // SIM800/SIM868 switches UART baud immediately after issuing OK for AT+IPR.
            uart_write_reliable(uart, b"AT+IPR=38400\r").await;
            Timer::after(Duration::from_millis(100)).await;
            uart_drain_rx(uart).await;

            uart.set_baudrate(FIXED_BAUD_RATE);
            if probe_at_ok(uart).await {
                uart_write_reliable(uart, b"AT&W\r").await;
                Timer::after(Duration::from_millis(150)).await;
                uart_drain_rx(uart).await;
                info!("SIM868 migrated and saved at {} baud", FIXED_BAUD_RATE);
            }
            return;
        }

        if attempt == 0 {
            info!("SIM868 unresponsive during baud check, toggling power");
            pico.power_on().await;
            uart.set_baudrate(FIXED_BAUD_RATE);
            if probe_at_ok(uart).await {
                uart_drain_rx(uart).await;
                return;
            }
        }
    }

    uart.set_baudrate(FIXED_BAUD_RATE);
    uart_drain_rx(uart).await;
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

/// Wraps `atat::asynch::Client` to wake SIM868 from `AT+CSCLK=2` automatic slow-clock sleep
/// before sending commands after an idle interval.
///
/// Per SIM800 AT Command Manual §6.2.20 and SIM868 Hardware Design §5.4.1.3–5.4.1.4:
/// - SIM868 enters sleep after 5 s of UART RXD inactivity (with no active call/interrupt).
/// - To wake from sleep mode 2, send at least one character (the first byte is discarded),
///   wait > 100 ms, then send AT commands.
/// - `last_activity` is refreshed whenever a command completes without timing out, so chained
///   exchanges like `AT+CMGS` -> `AtSMSData` (< 50 ms apart) never inject wake bytes.
struct WakingAtatClient<'a, W: AsyncWrite, const INGRESS_BUF_SIZE: usize> {
    inner: Client<'a, W, INGRESS_BUF_SIZE>,
    last_activity: Option<Instant>,
}

const MODEM_SLEEP_IDLE_THRESHOLD: Duration = Duration::from_millis(4_000);
const MODEM_WAKE_SETTLE: Duration = Duration::from_millis(150);

impl<'a, W: AsyncWrite, const INGRESS_BUF_SIZE: usize> WakingAtatClient<'a, W, INGRESS_BUF_SIZE> {
    fn new(inner: Client<'a, W, INGRESS_BUF_SIZE>) -> Self {
        Self {
            inner,
            last_activity: None,
        }
    }

    async fn wake_if_idle(&mut self) {
        let needs_wake = match self.last_activity {
            None => true,
            Some(t) => t.elapsed() >= MODEM_SLEEP_IDLE_THRESHOLD,
        };
        if !needs_wake {
            return;
        }

        // Send ESC + wake pulse directly on UART TX and wait >= 100 ms for SIM868 to exit sleep.
        // ESC also cancels any unfinished AT+CMGS `>` prompt left open across a warm Pico reset.
        let writer = self.inner.inner();
        let _ = with_timeout(Duration::from_millis(200), writer.write_all(b"\x1bAT\r")).await;
        let _ = with_timeout(Duration::from_millis(200), writer.flush()).await;
        Timer::after(MODEM_WAKE_SETTLE).await;

        // `Client::send` resets `ResponseSlot` before writing, discarding any OK/ERROR from the
        // raw wake pulse and verifying UART synchronization before the caller's command runs.
        if self.inner.send(&AtWake).await.is_ok() {
            self.last_activity = Some(Instant::now());
        }
    }

    fn record_result<R>(&mut self, res: &Result<R, atat::Error>) {
        match res {
            Err(atat::Error::Timeout) => self.last_activity = None,
            _ => self.last_activity = Some(Instant::now()),
        }
    }
}

impl<W: AsyncWrite, const INGRESS_BUF_SIZE: usize> embedded_io_async::ErrorType
    for WakingAtatClient<'_, W, INGRESS_BUF_SIZE>
{
    type Error = atat::Error;
}

impl<W: AsyncWrite, const INGRESS_BUF_SIZE: usize> AtatClient
    for WakingAtatClient<'_, W, INGRESS_BUF_SIZE>
{
    type Writer = W;

    fn inner(&mut self) -> &mut Self::Writer {
        self.inner.inner()
    }

    async fn send_with<Cmd: AtatCmd>(
        &mut self,
        cmd: &Cmd,
        write: impl AsyncFnOnce(
            &mut Self::Writer,
        )
            -> Result<(), <Self::Writer as embedded_io_async::ErrorType>::Error>,
    ) -> Result<Cmd::Response, atat::Error> {
        self.wake_if_idle().await;
        let res = self.inner.send_with(cmd, write).await;
        self.record_result(&res);
        res
    }

    async fn send<Cmd: AtatCmd>(&mut self, cmd: &Cmd) -> Result<Cmd::Response, atat::Error> {
        self.wake_if_idle().await;
        let res = self.inner.send(cmd).await;
        self.record_result(&res);
        res
    }
}

// ---------------------------------------------------------------------------
// Low-power clock & VBUS-gated USB management (RP2040 & RP2350)
// ---------------------------------------------------------------------------

/// Configures RP2040 / RP2350 without `PLL_SYS` and with `clk_ref`, `clk_peri`, `clk_adc`, and
/// `clk_rtc` (RP2040) all sourced directly from the 12 MHz `XOSC` crystal.
///
/// This keeps UART0 (38400 baud, exact 0.000% divisor error), `embassy-time` (1 MHz tick), watchdog, ADC, and
/// RTC / AonTimer completely invariant while `PLL_USB` and `clk_sys` (48 MHz <-> 12 MHz) toggle
/// dynamically based on USB VBUS presence.
fn low_power_clock_config() -> RpConfig {
    let mut clocks = ClockConfig::default();
    clocks.rosc = None;
    clocks.xosc = Some(XoscConfig {
        hz: 12_000_000,
        sys_pll: None,
        usb_pll: Some(PllConfig {
            refdiv: 1,
            fbdiv: 120,
            post_div1: 6,
            post_div2: 5,
        }),
        delay_multiplier: 128,
    });
    clocks.ref_clk = RefClkConfig {
        src: RefClkSrc::Xosc,
        div: 1,
    };
    clocks.sys_clk = SysClkConfig {
        src: SysClkSrc::Ref,
        div_int: 1,
        div_frac: 0,
    };
    clocks.peri_clk_src = Some(PeriClkSrc::Xosc);
    clocks.usb_clk = Some(UsbClkConfig {
        src: UsbClkSrc::PllUsb,
        div: 1,
        phase: 0,
    });
    clocks.adc_clk = Some(AdcClkConfig {
        src: AdcClkSrc::Xosc,
        div: 1,
        phase: 0,
    });
    #[cfg(feature = "rp2040")]
    {
        clocks.rtc_clk = Some(RtcClkConfig {
            src: RtcClkSrc::Xosc,
            div_int: 256,
            div_frac: 0,
            phase: 0,
        });
    }
    clocks.core_voltage = CoreVoltage::V1_10;
    RpConfig::new(clocks)
}

/// Powers down the unused ring oscillator and holds unused peripherals in reset.
fn init_low_power_hardware() {
    // 1. Disable ROSC now that clk_ref and clk_sys run off XOSC.
    pac::ROSC
        .ctrl()
        .write(|w| w.set_enable(pac::rosc::vals::Enable::DISABLE));

    // 2. Put unused peripherals back into reset (embassy_rp::clocks::init unresets all of them).
    pac::RESETS.reset().modify(|w| {
        w.set_i2c0(true);
        w.set_i2c1(true);
        w.set_spi0(true);
        w.set_spi1(true);
        w.set_pwm(true);
        w.set_pio0(true);
        w.set_pio1(true);
        w.set_uart1(true);
        w.set_jtag(true);
        #[cfg(feature = "rp2350")]
        {
            w.set_pio2(true);
            w.set_hstx(true);
        }
    });
}

/// Switches `clk_sys` to 12 MHz `XOSC`, disables `clk_usb`, resets `USBCTRL`, and powers down
/// `PLL_USB` for minimum battery current draw.
fn enter_battery_clocks() {
    use pac::clocks::vals::ClkSysCtrlSrc;

    logger::set_usb_active(false);
    embassy_rp::interrupt::USBCTRL_IRQ.disable();
    embassy_rp::interrupt::USBCTRL_IRQ.unpend();

    // Hold USB controller in reset and gate clk_usb.
    pac::RESETS.reset().modify(|w| w.set_usbctrl(true));
    pac::CLOCKS.clk_usb_ctrl().modify(|w| w.set_enable(false));

    // Glitchlessly switch clk_sys back to CLK_REF (12 MHz XOSC).
    let c = pac::CLOCKS;
    c.clk_sys_ctrl()
        .modify(|w| w.set_src(ClkSysCtrlSrc::CLK_REF));
    #[cfg(feature = "rp2040")]
    while c.clk_sys_selected().read() != (1 << ClkSysCtrlSrc::CLK_REF as u32) {}
    #[cfg(feature = "rp2350")]
    while c.clk_sys_selected().read()
        != pac::clocks::regs::ClkSysSelected(1 << ClkSysCtrlSrc::CLK_REF as u32)
    {}

    // Power down PLL_USB completely.
    pac::PLL_USB.pwr().write(|w| {
        w.set_pd(true);
        w.set_vcopd(true);
        w.set_postdivpd(true);
        w.set_dsmpd(true);
    });
}

/// Powers up `PLL_USB` (48 MHz), switches `clk_sys` to 48 MHz, enables `clk_usb`, and brings
/// `USBCTRL` out of reset for USB CDC-ACM logging.
fn enter_usb_clocks() {
    use pac::clocks::vals::{ClkSysCtrlAuxsrc, ClkSysCtrlSrc, ClkUsbCtrlAuxsrc};

    // 1. Power up PLL_USB (12 MHz * 120 / (6 * 5) = 48 MHz) if currently powered down.
    let pll = pac::PLL_USB;
    if pll.pwr().read().pd() || !pll.cs().read().lock() {
        pll.pwr().write(|w| {
            w.set_pd(true);
            w.set_vcopd(true);
            w.set_postdivpd(true);
            w.set_dsmpd(true);
        });
        cortex_m::asm::delay(10);
        pll.cs().write(|w| w.set_refdiv(1));
        pll.fbdiv_int().write(|w| w.set_fbdiv_int(120));
        pll.pwr().write(|w| {
            w.set_pd(false);
            w.set_vcopd(false);
            w.set_postdivpd(true);
            w.set_dsmpd(true);
        });
        while !pll.cs().read().lock() {}
        pll.prim().write(|w| {
            w.set_postdiv1(6);
            w.set_postdiv2(5);
        });
        pll.pwr().modify(|w| w.set_postdivpd(false));
        cortex_m::asm::delay(100);
    }

    // 2. Glitchlessly switch clk_sys from CLK_REF -> PLL_USB (48 MHz).
    // Per RP2040/RP2350 datasheet §2.15.2.1, AUXSRC must be changed in a separate write
    // while SRC is still CLK_REF before switching SRC to CLKSRC_CLK_SYS_AUX.
    let c = pac::CLOCKS;
    c.clk_sys_ctrl()
        .modify(|w| w.set_src(ClkSysCtrlSrc::CLK_REF));
    #[cfg(feature = "rp2040")]
    while c.clk_sys_selected().read() != (1 << ClkSysCtrlSrc::CLK_REF as u32) {}
    #[cfg(feature = "rp2350")]
    while c.clk_sys_selected().read()
        != pac::clocks::regs::ClkSysSelected(1 << ClkSysCtrlSrc::CLK_REF as u32)
    {}
    c.clk_sys_ctrl()
        .modify(|w| w.set_auxsrc(ClkSysCtrlAuxsrc::CLKSRC_PLL_USB));
    c.clk_sys_ctrl()
        .modify(|w| w.set_src(ClkSysCtrlSrc::CLKSRC_CLK_SYS_AUX));
    #[cfg(feature = "rp2040")]
    while c.clk_sys_selected().read() != (1 << ClkSysCtrlSrc::CLKSRC_CLK_SYS_AUX as u32) {}
    #[cfg(feature = "rp2350")]
    while c.clk_sys_selected().read()
        != pac::clocks::regs::ClkSysSelected(1 << ClkSysCtrlSrc::CLKSRC_CLK_SYS_AUX as u32)
    {}

    // 3. Enable clk_usb and release USBCTRL from reset.
    c.clk_usb_div().write(|w| w.set_int(1));
    c.clk_usb_ctrl().write(|w| {
        w.set_auxsrc(ClkUsbCtrlAuxsrc::CLKSRC_PLL_USB);
        w.set_enable(true);
    });
    pac::RESETS.reset().modify(|w| w.set_usbctrl(false));
    while !pac::RESETS.reset_done().read().usbctrl() {}

    logger::set_usb_active(true);
}

#[embassy_executor::task]
async fn usb_power_task(
    mut usb: Peri<'static, USB>,
    mut vbus: Input<'static>,
    mut usb_clocks_on: bool,
) -> ! {
    loop {
        if vbus.is_low() {
            if usb_clocks_on {
                enter_battery_clocks();
                usb_clocks_on = false;
            }
            vbus.wait_for_high().await;
            Timer::after_millis(50).await;
            if vbus.is_low() {
                continue;
            }
            enter_usb_clocks();
            CHARGE_STARTED.signal(());
            info!("USB VBUS connected, CDC logger enabled");
        } else if !usb_clocks_on {
            enter_usb_clocks();
        }

        select(logger::run_usb_cdc(usb.reborrow(), Irqs), async {
            loop {
                vbus.wait_for_low().await;
                Timer::after_millis(50).await;
                if vbus.is_low() {
                    break;
                }
            }
        })
        .await;

        enter_battery_clocks();
        usb_clocks_on = false;
        info!("USB VBUS disconnected, entered 12 MHz battery clock mode");
    }
}

/// Reads diagnostic ADC channels on demand in blocking mode (~8 us per conversion) and
/// immediately drops the ADC/temperature sensor drivers so their analog bias circuitry stays
/// powered off (~150+ uA saved while idle) and `WFE` never stalls with `clk_adc` sleep-gated.
fn read_diagnostics(
    adc_peri: &mut Peri<'static, ADC>,
    pin26: &mut Peri<'static, PIN_26>,
    temp_sensor: &mut Peri<'static, ADC_TEMP_SENSOR>,
) -> (u16, f32) {
    let mut adc = Adc::new_blocking(adc_peri.reborrow(), AdcConfig::default());
    let mut p26 = Channel::new_pin(pin26.reborrow(), Pull::None);
    let mut ts = Channel::new_temp_sensor(temp_sensor.reborrow());
    let p26_raw = adc.blocking_read(&mut p26).unwrap_or(0);
    let temp_raw = adc.blocking_read(&mut ts).unwrap_or(0);
    (p26_raw, convert_to_celsius(temp_raw))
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
        urc::ResilientDigester,
        urc::Urc,
        INGRESS_BUF_SIZE,
        URC_CAPACITY,
        URC_SUBSCRIBERS,
    >,
    mut reader: MonitoringUartRx,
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
        //   - Serial port becomes active at t > 3.2s after PWRKEY falls
        // Note: on SIM868 this pulse acts as a power toggle, so `network::init` probes AT
        // before and between toggles.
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
