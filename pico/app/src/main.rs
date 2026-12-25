#![no_std]
#![no_main]

use atat::asynch::Client;
use atat::heapless::String;
use atat::{AtatIngress, DefaultDigester, Ingress, ResponseSlot, UrcChannel};
use defmt::*;
use embassy_executor::Spawner;
use embassy_futures::select::{Either3, select3};
use embassy_rp::adc::{Adc, Channel, Config, InterruptHandler as AdcInterruptHandler};
use embassy_rp::bind_interrupts;
use embassy_rp::flash::{Async as FlashAsync, Flash};
use embassy_rp::gpio::{Level, Output, Pull};
use embassy_rp::peripherals::{DMA_CH0, FLASH, RTC, UART0};
use embassy_rp::rtc::{DateTime, DateTimeFilter, DayOfWeek, Rtc};
use embassy_rp::uart::{self, BufferedInterruptHandler, BufferedUart, BufferedUartRx};
use embassy_sync::pubsub;
use embassy_time::{Duration, Timer};
use embedded_alloc::LlffHeap as Heap;
use pico_lib::service::{Configuration, DeviceStatus, Service};
use pico_lib::store::{
    KEY_CONFIG, KEY_STATUS, MAX_RECORD_SIZE, Store, decode_config, decode_status, encode_config,
    encode_status,
};
use sequential_storage::cache::{Cache, Uncached};
use sequential_storage::map::{MapConfig, MapStorage, Value};
use static_cell::StaticCell;
use {defmt_rtt as _, panic_probe as _};

use embassy_rp::watchdog::Watchdog;
use pico_lib::at;
use pico_lib::at::PicoHW;
use pico_lib::urc;

extern crate alloc;

#[global_allocator]
static HEAP: Heap = Heap::empty();

const INGRESS_BUF_SIZE: usize = 1024;
const URC_CAPACITY: usize = 16;
const URC_SUBSCRIBERS: usize = 3;
const FLASH_SIZE: usize = 2 * 1024 * 1024;
const STORAGE_START: u32 = 0x1F_0000;
const STORAGE_END: u32 = 0x20_0000;

bind_interrupts!(struct Irqs {
    UART0_IRQ => BufferedInterruptHandler<UART0>;
    ADC_IRQ_FIFO => AdcInterruptHandler;
    RTC_IRQ => embassy_rp::rtc::InterruptHandler;
    DMA_IRQ_0 => embassy_rp::dma::InterruptHandler<DMA_CH0>;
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

    Timer::after(Duration::from_secs(2)).await;
    info!("STARTED");

    let watchdog = Watchdog::new(p.WATCHDOG);
    spawner.spawn(watchdog_task(watchdog).unwrap());

    let mut pico = Pico {
        led: Output::new(p.PIN_25, Level::Low),
        power: Output::new(p.PIN_14, Level::Low),
        rtc: Rtc::new(p.RTC, Irqs),
    };

    if !pico.rtc.is_running() {
        let now = DateTime {
            year: 2000,
            month: 1,
            day: 1,
            day_of_week: DayOfWeek::Saturday,
            hour: 0,
            minute: 0,
            second: 0,
        };
        pico.rtc.set_datetime(now).unwrap();
        // The rp2040 chip will always add a Feb 29th on every year that is divisible by 4,
        // but this may be incorrect (e.g. on century years)
        pico.rtc.set_leap_year_check(false);
    }

    let mut adc = Adc::new(p.ADC, Irqs, Config::default());
    let mut p26 = Channel::new_pin(p.PIN_26, Pull::None);
    let mut ts = Channel::new_temp_sensor(p.ADC_TEMP_SENSOR);

    let (tx_pin, rx_pin, uart) = (p.PIN_0, p.PIN_1, p.UART0);

    static INGRESS_BUF: StaticCell<[u8; INGRESS_BUF_SIZE]> = StaticCell::new();
    static TX_BUF: StaticCell<[u8; 512]> = StaticCell::new();
    static RX_BUF: StaticCell<[u8; 512]> = StaticCell::new();
    let uart = BufferedUart::new(
        uart,
        tx_pin,
        rx_pin,
        Irqs,
        TX_BUF.init([0; 512]),
        RX_BUF.init([0; 512]),
        uart::Config::default(),
    );
    let (writer, reader) = uart.split();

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

    let mut sub = URC_CHANNEL.subscribe().unwrap();

    let flash = Flash::<FLASH, FlashAsync, FLASH_SIZE>::new(p.FLASH, p.DMA_CH0, Irqs);
    let mut store = FlashStore::new(flash);

    let default_cfg = Configuration {
        phone_number: String::try_from("+36301234567").unwrap(),
        sms_password: String::try_from("12345").unwrap(),
        apn: String::try_from("online").unwrap(),
        service_enabled: true,
        locator_poll_count: 10,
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
    pico.rtc
        .schedule_alarm(DateTimeFilter::default().second(30));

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

        match select3(pico.rtc.wait_for_alarm(), sub.next_message(), call_timeout).await {
            // Alarm triggered
            Either3::First(_) => {
                pico.set_led_high();
                let dt = pico.rtc.now().unwrap();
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

                let check_period_minutes =
                    ((service.cfg.check_period_seconds + 59) / 60).clamp(1, 59) as u8;
                pico.rtc.schedule_alarm(
                    DateTimeFilter::default().minute((dt.minute + check_period_minutes) % 60),
                );
                pico.set_led_low();
            }
            // Unsolicited Message
            Either3::Second(m) => {
                pico.set_led_high();
                let dt = pico.rtc.now().unwrap();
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
                match &m {
                    pubsub::WaitResult::Message(u) => match u {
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
                    },
                    pubsub::WaitResult::Lagged(b) => {
                        info!("Urc Lagged messages: {}", b);
                    }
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
    // According to chapter 4.9.5. Temperature Sensor in RP2040 datasheet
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

struct Pico<'a> {
    led: Output<'a>,
    power: Output<'a>,
    rtc: Rtc<'a, RTC>,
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
        let dt = self.rtc.now().unwrap();
        dt.timestamp_millis().unwrap() as i64
    }

    fn set_rtc_time(&mut self, millis: i64) {
        self.rtc
            .set_datetime(DateTime::from_timestamp_millis(millis as u64).unwrap())
            .unwrap();
    }
}
