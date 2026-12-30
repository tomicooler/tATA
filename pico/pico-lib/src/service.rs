use core::cmp::{max, min};

use alloc::format;
use alloc::string::ToString;
use atat::heapless::String;
use defmt::{debug, info};
use libm::pow;
use serde::{Deserialize, Serialize};

use crate::call::{dial_number, hangup};
use crate::gsm::{CellInfo, MAX_CELL_TOWERS};
use crate::location::Location;
use crate::protocol::{
    Action, CarLocation, CellTower, ConfigUpdate, DeviceConfig, EventType, HumanCommand,
    PROTOCOL_PREFIX, PROTOCOL_VERSION, ParkLocation, Payload, Position, ProtectorEvent,
    StatusUpdate, decode_command_payload, encode_event, format_human_status, parse_human_command,
};
use crate::sms::{SmsStat, read_sms, send_sms};
use crate::store::Store;
use crate::utils::{
    get_distance_in_meters, is_distance_big_enough, is_valid_unix_millis, truncate_to_heapless,
};
use crate::{battery, call, gps, gsm, network, sms};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Configuration {
    // The phone number is used for alerting
    //  - call at start up (charge -> device restart -> call)
    //  - call when the device is moved out from the parking zone
    //  - battery alert
    //  - SMS notifications
    //  - answer incoming call from this number
    pub phone_number: String<30>,
    // Password for the SMS commands
    pub sms_password: String<30>,

    // The device wakes up every check_period_seconds and
    // refreshes the device's location, battery, parking state, etc
    pub service_enabled: bool,
    // How long to poll for a GPS fix (~1 second per poll)
    pub locator_poll_count: u16,
    // The period interval to run the service logic
    pub check_period_seconds: u32,

    // Call the phone_number on boot and when USB charging starts
    pub call_on_power: bool,
    // Debug park location updates, car theft etc (with the tATA app)
    pub debug_alerts: bool,
    // Send low battery alert
    pub battery_alerts: bool,
    // Detect parking
    pub detect_parking: bool,

    // Keep only the newest N SMS message
    pub keep_n_sms: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub last_big_location_change: i64,
    pub location: Option<Location>,
    pub park_location: Option<Location>,
    pub battery: f32,
    pub last_battery_alert: i64,
}

pub struct Service {
    pub cfg: Configuration,
    pub status: DeviceStatus,
    pub active_call_deadline_ms: Option<i64>,
    pub last_charge_call_uptime_ms: Option<u64>,
    pub last_cells: atat::heapless::Vec<CellInfo, MAX_CELL_TOWERS>,
}

impl Service {
    pub fn new(cfg: Configuration, status: DeviceStatus) -> Self {
        Self {
            cfg,
            status,
            active_call_deadline_ms: None,
            last_charge_call_uptime_ms: None,
            last_cells: atat::heapless::Vec::new(),
        }
    }

    pub fn active_call_deadline_ms(&self) -> Option<i64> {
        self.active_call_deadline_ms
    }

    pub fn handle_call_ended(&mut self) {
        if self.active_call_deadline_ms.take().is_some() {
            info!("Service: active call ended");
        }
    }

    pub async fn handle_call_timeout<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
    ) {
        if self.active_call_deadline_ms.take().is_some() {
            info!("Service: active call timed out, hanging up");
            hangup(client, pico).await.ok();
        }
    }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn parse_on_off(value: &str) -> Result<bool, &'static str> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("expected on/off"),
    }
}

fn is_valid_phone(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if value.len() > 30 {
        return false;
    }
    let digits = value.strip_prefix('+').unwrap_or(value);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

impl Configuration {
    pub fn format_public_summary(&self) -> alloc::string::String {
        format!(
            "phone:{}\ndbg:{}\npolls:{}\nchecksecs:{}\nbat:{}\npowercall:{}\nkeepsms:{}\nservice:{}",
            self.phone_number.as_str(),
            on_off(self.debug_alerts),
            self.locator_poll_count,
            self.check_period_seconds,
            on_off(self.battery_alerts),
            on_off(self.call_on_power),
            self.keep_n_sms,
            on_off(self.service_enabled),
        )
    }

    pub fn to_proto(&self) -> DeviceConfig {
        DeviceConfig {
            phone_number: self.phone_number.as_str().to_string(),
            service_enabled: self.service_enabled,
            locator_poll_count: self.locator_poll_count as u32,
            check_period_seconds: self.check_period_seconds,
            call_on_power: self.call_on_power,
            debug_alerts: self.debug_alerts,
            battery_alerts: self.battery_alerts,
            detect_parking: self.detect_parking,
            keep_n_sms: self.keep_n_sms,
        }
    }

    fn set_phone(&mut self, value: &str) -> Result<(), &'static str> {
        if !is_valid_phone(value) {
            return Err("invalid phone");
        }
        self.phone_number = String::<30>::try_from(value).map_err(|_| "invalid phone")?;
        Ok(())
    }

    fn set_password(&mut self, value: &str) -> Result<(), &'static str> {
        if value.is_empty() || value.contains('/') {
            return Err("invalid pass");
        }
        self.sms_password = String::<30>::try_from(value).map_err(|_| "invalid pass")?;
        Ok(())
    }

    fn set_polls(&mut self, polls: u32) -> Result<(), &'static str> {
        if !(1..=300).contains(&polls) {
            return Err("polls out of range 1..300");
        }
        self.locator_poll_count = polls as u16;
        Ok(())
    }

    fn set_check_period_seconds(&mut self, secs: u32) -> Result<(), &'static str> {
        if !(60..=86400).contains(&secs) {
            return Err("checksecs out of range 60..86400");
        }
        self.check_period_seconds = secs;
        Ok(())
    }

    fn set_keep_n_sms(&mut self, n: u32) -> Result<(), &'static str> {
        if !(1..=100).contains(&n) {
            return Err("keepsms out of range 1..100");
        }
        self.keep_n_sms = n;
        Ok(())
    }

    fn apply_kv(&mut self, key: &str, value: &str) -> Result<(), &'static str> {
        match key {
            "phone" => self.set_phone(value)?,
            "pass" => self.set_password(value)?,
            "dbg" => self.debug_alerts = parse_on_off(value)?,
            "bat" => self.battery_alerts = parse_on_off(value)?,
            "powercall" => self.call_on_power = parse_on_off(value)?,
            "polls" => {
                let polls: u32 = value.parse().map_err(|_| "invalid polls")?;
                self.set_polls(polls)?;
            }
            "checksecs" => {
                let secs: u32 = value.parse().map_err(|_| "invalid checksecs")?;
                self.set_check_period_seconds(secs)?;
            }
            "keepsms" => {
                let n: u32 = value.parse().map_err(|_| "invalid keepsms")?;
                self.set_keep_n_sms(n)?;
            }
            _ => return Err("unknown config key"),
        }
        Ok(())
    }

    pub fn apply_proto_update(&mut self, update: &ConfigUpdate) -> Result<(), &'static str> {
        if let Some(phone) = update.phone_number.as_deref() {
            self.set_phone(phone)?;
        }
        if let Some(pass) = update.sms_password.as_deref() {
            self.set_password(pass)?;
        }
        if let Some(polls) = update.locator_poll_count {
            self.set_polls(polls)?;
        }
        if let Some(secs) = update.check_period_seconds {
            self.set_check_period_seconds(secs)?;
        }
        if let Some(call_on_power) = update.call_on_power {
            self.call_on_power = call_on_power;
        }
        if let Some(debug_alerts) = update.debug_alerts {
            self.debug_alerts = debug_alerts;
        }
        if let Some(battery_alerts) = update.battery_alerts {
            self.battery_alerts = battery_alerts;
        }
        if let Some(detect_parking) = update.detect_parking {
            self.detect_parking = detect_parking;
        }
        if let Some(keep_n_sms) = update.keep_n_sms {
            self.set_keep_n_sms(keep_n_sms)?;
        }
        Ok(())
    }
}

const FIVE_MINUTES_IN_MILLIS: u64 = 5 * 60 * 1_000;
const TWENTY_FIVE_MINUTES_IN_MILLIS: u64 = 5 * FIVE_MINUTES_IN_MILLIS;
const CHARGE_CALL_COOLDOWN_MS: u64 = 60_000;
const MINIMUM_PARK_LOCATION_ACCURACY_IN_METERS: f64 = 500.0;
const MAX_PROTO_CELL_TOWERS: usize = 3;
// Keeps GSM 7-bit (AT+CSCS="IRA") status SMS within the 160-character single-SMS limit.
const MAX_PROTO_SMS_CHARS: usize = 160;

impl Service {
    pub async fn init<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
    ) {
        info!("######### CONFIGURATION #########");
        info!("  phone_number: {}", &self.cfg.phone_number);
        info!("  sms_password: ***");
        info!("");
        info!("  service_enabled: {}", self.cfg.service_enabled);
        info!("  locator_poll_count: {}", &self.cfg.locator_poll_count);
        info!("  check_period_seconds: {}", &self.cfg.check_period_seconds);
        info!("");
        info!("  call_on_power: {}", &self.cfg.call_on_power);
        info!("  debug_alerts: {}", &self.cfg.debug_alerts);
        info!("  battery_alerts: {}", &self.cfg.battery_alerts);
        info!("  detect_parking: {}", &self.cfg.detect_parking);
        info!("");
        info!("  keep_n_sms: {}", &self.cfg.keep_n_sms);
        info!("#################################");

        // 3x long flash after boot
        for _ in 0..3 {
            pico.set_led_high();
            pico.sleep(500).await;
            pico.set_led_low();
            pico.sleep(500).await;
        }

        info!("Service: init network");
        network::init(client, pico).await;
        info!("Service: init call");
        call::init(client, pico).await;
        info!("Service: init sms");
        sms::init(client, pico).await;
        sms::prune_old_sms(client, pico, self.cfg.keep_n_sms).await;
        info!("Service: init rtc time");
        if let Some(net_now) = network::get_network_unix_timestamp_millis(client, pico).await {
            pico.set_rtc_time(net_now);
            info!("Service: init rtc time succeeded (cellular clock)");
        } else {
            info!("Service: init rtc time deferred (no cellular clock yet)");
        }

        // 10x short flash after init
        for _ in 0..10 {
            pico.set_led_high();
            pico.sleep(100).await;
            pico.set_led_low();
            pico.sleep(100).await;
        }

        if self.cfg.call_on_power {
            self.call_paired_phone(client, pico).await;
        }

        // Enable SIM868 automatic slow-clock sleep only after all init commands (AT+CLIP=1,
        // SMS setup, pruning, AT+CCLK?, powercall) have completed.
        network::enable_auto_sleep(client).await;
    }

    /// Called when USB/charging power (VBUS) transitions from LOW to HIGH while running on
    /// battery. Triggers the paired phone call when `call_on_power` is enabled, subject to
    /// a short cooldown (`CHARGE_CALL_COOLDOWN_MS`) so brief ignition-crank dropouts do not
    /// trigger duplicate calls.
    pub async fn handle_charging_started<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        now_uptime_ms: u64,
    ) {
        if !self.cfg.call_on_power || self.cfg.phone_number.is_empty() {
            return;
        }
        if self.active_call_deadline_ms.is_some() {
            info!("Service: skipping charge-start call because a call is already active");
            return;
        }
        if let Some(last) = self.last_charge_call_uptime_ms
            && now_uptime_ms.saturating_sub(last) < CHARGE_CALL_COOLDOWN_MS
        {
            info!("Service: skipping charge-start call due to cooldown");
            return;
        }

        info!("Service: charging started, calling paired phone");
        self.call_paired_phone(client, pico).await;
        if self.active_call_deadline_ms.is_some() {
            self.last_charge_call_uptime_ms = Some(now_uptime_ms);
        }
    }

    pub async fn handle_incoming_call<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        phone_number: &String<30>,
    ) {
        if !self.cfg.phone_number.is_empty() && &self.cfg.phone_number == phone_number {
            pico.sleep(2000).await;
            call::answer_incoming_call(client, pico).await;
            self.active_call_deadline_ms =
                Some(pico.rtc_now_millis() + FIVE_MINUTES_IN_MILLIS as i64);
        } else {
            call::hangup_incoming_call(client, pico).await;
        }
    }

    /// Fallback when `RING` arrives cleanly but the accompanying `+CLIP` URC was lost to a
    /// UART framing error: queries `AT+CLCC` to retrieve the ringing caller's number and
    /// routes it through `handle_incoming_call`.
    pub async fn handle_ring_without_clip<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
    ) {
        if let Some(caller) = call::get_incoming_caller_number(client, pico).await {
            info!("Service: recovered incoming caller via AT+CLCC");
            self.handle_incoming_call(client, pico, &caller).await;
        }
    }

    pub async fn handle_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW, S: Store>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
        index: u32,
    ) {
        self.handle_sms_inner(client, pico, store, index).await;
        sms::prune_old_sms(client, pico, self.cfg.keep_n_sms).await;
    }

    /// Sweeps any `REC UNREAD` SMS messages currently stored in SIM868 memory (e.g. received
    /// while powered off/booting, or whose one-shot `+CMTI` URC was corrupted on UART RX).
    /// Returns the number of unread messages processed.
    pub async fn process_unread_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW, S: Store>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
    ) -> u32 {
        let indices = sms::list_unread_sms_indices(client, pico).await;
        if indices.is_empty() {
            return 0;
        }
        info!(
            "Service: processing {} unread SMS message(s)",
            indices.len()
        );
        let mut processed = 0u32;
        for index in indices {
            self.handle_sms_inner(client, pico, store, index).await;
            processed += 1;
        }
        sms::prune_old_sms(client, pico, self.cfg.keep_n_sms).await;
        processed
    }

    async fn handle_sms_inner<T: atat::asynch::AtatClient, U: crate::at::PicoHW, S: Store>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
        index: u32,
    ) {
        if let Ok(sms) = read_sms(client, pico, index).await {
            if sms.stat == SmsStat::ReceivedUnread {
                // Fallback RTC sync from carrier SMSC timestamp when board clock is not yet synced.
                let old_now = pico.rtc_now_millis();
                if !is_valid_unix_millis(old_now) && is_valid_unix_millis(sms.unix_timestamp_millis)
                {
                    let delta = sms.unix_timestamp_millis - old_now;
                    pico.set_rtc_time(sms.unix_timestamp_millis);
                    if let Some(deadline) = self.active_call_deadline_ms.as_mut() {
                        *deadline += delta;
                    }
                    info!("Service: synced RTC from incoming SMS timestamp");
                }

                let mut parts = sms.message.trim().split('/');
                let (Some(prefix), Some(command)) = (parts.next(), parts.next()) else {
                    return;
                };

                if prefix == PROTOCOL_PREFIX {
                    if parts.next().is_some() {
                        return;
                    }
                    self.handle_proto_sms(client, pico, store, sms.phone_number.as_str(), command)
                        .await;
                    return;
                }

                if prefix == "$tATA" && command == "config" {
                    self.handle_config_sms(client, pico, store, sms.phone_number.as_str(), parts)
                        .await;
                    return;
                }

                if prefix != "$tATA" {
                    info!("not a tATA command");
                    return;
                }

                let (Some(password), None) = (parts.next(), parts.next()) else {
                    return;
                };
                if self.cfg.sms_password != password {
                    info!("invalid password");
                    return;
                }

                let Ok(cmd) = parse_human_command(command) else {
                    info!("could not parse human command");
                    return;
                };
                let Ok(phone_number) = String::<30>::try_from(sms.phone_number.as_str()) else {
                    info!("sender phone number too long");
                    return;
                };

                match cmd {
                    HumanCommand::Location => {
                        debug!("Service: action refresh location (human)");
                        self.update_battery(client, pico, store).await;
                        self.refresh(client, pico, store).await;
                        self.send_human_status(client, pico, &phone_number).await;
                    }
                    HumanCommand::Call => {
                        debug!("Service: action call back (human)");
                        self.start_call(client, pico, &phone_number).await;
                    }
                    HumanCommand::Park(enable) => {
                        debug!(
                            "Service: action {} (human)",
                            if enable {
                                "enable park"
                            } else {
                                "disable park"
                            }
                        );
                        self.apply_park(enable);
                        store.save_status(&self.status).await;
                    }
                    HumanCommand::Service(enable) => {
                        debug!(
                            "Service: action {} (human)",
                            if enable {
                                "enable service"
                            } else {
                                "disable service"
                            }
                        );
                        if self.cfg.service_enabled != enable {
                            self.cfg.service_enabled = enable;
                            store.save_config(&self.cfg).await;
                        }
                    }
                }
            }
        }
    }

    async fn handle_proto_sms<T: atat::asynch::AtatClient, U: crate::at::PicoHW, S: Store>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
        sender: &str,
        payload_b64: &str,
    ) {
        let cmd = match decode_command_payload(payload_b64) {
            Ok(cmd) => cmd,
            Err(e) => {
                info!("Service: invalid proto command: {}", e);
                return;
            }
        };
        if self.cfg.sms_password != cmd.password.as_str() {
            info!("invalid password");
            return;
        }
        let Ok(phone_number) = String::<30>::try_from(sender) else {
            info!("sender phone number too long");
            return;
        };

        let Some(action) = cmd.action else {
            return;
        };

        match action {
            Action::Call(true) => {
                debug!("Service: action call back");
                self.start_call(client, pico, &phone_number).await;
            }
            Action::Refresh(true) => {
                debug!("Service: action refresh location");
                self.update_battery(client, pico, store).await;
                self.refresh(client, pico, store).await;
                self.send_proto_status(client, pico, &phone_number, EventType::Unspecified)
                    .await;
            }
            Action::SetPark(enable) => {
                debug!(
                    "Service: action {}",
                    if enable {
                        "enable park"
                    } else {
                        "disable park"
                    }
                );
                self.apply_park(enable);
                store.save_status(&self.status).await;
                self.send_proto_status(client, pico, &phone_number, EventType::Unspecified)
                    .await;
            }
            Action::SetService(enable) => {
                debug!(
                    "Service: action {}",
                    if enable {
                        "enable service"
                    } else {
                        "disable service"
                    }
                );
                if self.cfg.service_enabled != enable {
                    self.cfg.service_enabled = enable;
                    store.save_config(&self.cfg).await;
                }
                self.send_proto_status(client, pico, &phone_number, EventType::Unspecified)
                    .await;
            }
            Action::GetConfig(true) => {
                debug!("Service: action get config");
                let event = ProtectorEvent {
                    version: PROTOCOL_VERSION,
                    payload: Some(Payload::Config(self.cfg.to_proto())),
                };
                self.send_proto_event(client, pico, &phone_number, &event)
                    .await;
            }
            Action::SetConfig(update) => {
                debug!("Service: action set config");
                let mut next = self.cfg.clone();
                let payload = match next.apply_proto_update(&update) {
                    Ok(()) => {
                        self.cfg = next;
                        store.save_config(&self.cfg).await;
                        Payload::Config(self.cfg.to_proto())
                    }
                    Err(e) => {
                        info!("Service: proto config update rejected: {}", e);
                        Payload::ConfigError(e.to_string())
                    }
                };
                let event = ProtectorEvent {
                    version: PROTOCOL_VERSION,
                    payload: Some(payload),
                };
                self.send_proto_event(client, pico, &phone_number, &event)
                    .await;
            }
            _ => (),
        }
    }

    fn apply_park(&mut self, enable: bool) {
        if enable {
            if let Some(location) = self.status.location {
                self.save_park_location(location);
            } else {
                self.clear_park_location();
            }
        } else {
            self.clear_park_location();
        }
    }

    async fn handle_config_sms<
        'a,
        T: atat::asynch::AtatClient,
        U: crate::at::PicoHW,
        S: Store,
        I: Iterator<Item = &'a str>,
    >(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
        sender: &str,
        mut parts: I,
    ) {
        let Some(password) = parts.next() else {
            return;
        };
        if self.cfg.sms_password != password {
            info!("invalid password");
            return;
        }
        let Ok(phone_number) = String::<30>::try_from(sender) else {
            info!("sender phone number too long");
            return;
        };

        let mut next = self.cfg.clone();
        let mut count = 0usize;
        let mut error: Option<&'static str> = None;

        for pair in parts.filter(|s| !s.is_empty()) {
            let Some((key, value)) = pair.split_once(':') else {
                error = Some("expected key:value");
                break;
            };
            if let Err(e) = next.apply_kv(key, value) {
                error = Some(e);
                break;
            }
            count += 1;
        }

        if error.is_none() && count == 0 {
            error = Some("empty config");
        }

        let reply = if let Some(err) = error {
            info!("Service: config update rejected: {}", err);
            format!("Config error: {}", err)
        } else {
            self.cfg = next;
            store.save_config(&self.cfg).await;
            self.cfg.format_public_summary()
        };

        send_sms(
            client,
            pico,
            &phone_number,
            &truncate_to_heapless::<160>(reply.as_str()),
        )
        .await;
    }

    pub async fn update_battery<T: atat::asynch::AtatClient, U: crate::at::PicoHW, S: Store>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
    ) {
        info!("Service: trying to update battery");
        if let Some(b) = battery::get_battery(client, pico).await {
            self.status.battery = max(0u8, min(100u8, b.bcl)) as f32 / 100.0f32;
            info!("Service: battery updated {}", self.status.battery);

            const BATTERY_LOW: f32 = 0.25;
            const TWENTY_FOUR_HOURS: i64 = 24 * 60 * 60 * 1000;

            if self.status.battery < BATTERY_LOW
                && self.cfg.battery_alerts
                && !self.cfg.phone_number.is_empty()
            {
                let now = pico.rtc_now_millis();
                if !is_valid_unix_millis(now) {
                    info!("Service: skipping battery alert because RTC time is not synced");
                } else if (now - self.status.last_battery_alert) > TWENTY_FOUR_HOURS {
                    self.status.last_battery_alert = now;
                    let message = format!("Battery alert {:.2} %!", self.status.battery * 100.0);
                    send_sms(
                        client,
                        pico,
                        &self.cfg.phone_number,
                        &truncate_to_heapless::<160>(&message),
                    )
                    .await;
                }
            }
            store.save_status(&self.status).await;
        }
    }

    pub async fn refresh<T: atat::asynch::AtatClient, U: crate::at::PicoHW, S: Store>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        store: &mut S,
    ) {
        info!("Service: trying to update location");

        let min_ts = self.status.location.map(|l| l.unix_timestamp_millis);
        let new_location =
            gps::get_gps_location(client, pico, self.cfg.locator_poll_count, min_ts).await;
        let Some(mut new_location) = new_location else {
            // No GPS fix: capture serving + neighboring GSM cell towers via AT+CENG
            // (zero mobile data required) so status replies can still provide a cell estimate.
            self.last_cells = gsm::get_cell_towers(client, pico).await;
            return;
        };
        self.last_cells.clear();

        info!("Location received {}", new_location);

        let old_now = pico.rtc_now_millis();
        if is_valid_unix_millis(new_location.unix_timestamp_millis)
            && (new_location.unix_timestamp_millis - old_now).abs() > 60_000
        {
            let delta = new_location.unix_timestamp_millis - old_now;
            pico.set_rtc_time(new_location.unix_timestamp_millis);
            if let Some(deadline) = self.active_call_deadline_ms.as_mut() {
                *deadline += delta;
            }
            network::set_modem_clock_utc(client, new_location.unix_timestamp_millis).await;
        }

        let mut accuracy = f64::max(new_location.accuracy, 0.0);
        // Ported from the Android app: convert 68% confidence radius and widen it
        // (10m -> ~15m, 100m -> ~200m, 3000m -> ~10000m) to reduce false alarms
        // from noisy garage GPS fixes and GSM cell-tower fallbacks.
        accuracy = accuracy / 0.68;
        accuracy = pow(accuracy, 1.15);
        new_location.accuracy = accuracy;

        info!("Location after accuracy adjusted {}", new_location);

        let last_location = self.status.location;
        let park_location = self.status.park_location;
        self.save_location(new_location);

        if let Some(p) = park_location {
            if is_distance_big_enough(&new_location, &p) {
                // Car Theft detected
                self.send_debug_message(client, pico, EventType::CarTheftDetected)
                    .await;
                self.clear_park_location();
                self.status.last_big_location_change = new_location.unix_timestamp_millis;
                self.call_paired_phone(client, pico).await;
            } else {
                // Update park location (accuracy might have improved)
                //
                // Should not break the location based car theft detection when the car is moved slowly.
                // The maximum amount of car movement in meters before the park location is not
                // updated anymore is less then park_start_accuracy * 2.
                //
                //  max_movement < park_start_accuracy * 2
                //
                // input:
                //  M : minimum_park_location_accuracy / 2
                //  X : park_start_accuracy
                //
                // output:
                //   sum X * 2 ^ (1-i), i=1 to log2(X / M)
                //
                // e.g:
                //   sum 600 * 2 ^ (1-i), i=1 to log2(600 / 75)
                //
                // http://www.wolframalpha.com/input/?i=sum+600+*+2+%5E+%281-i%29%2C+i%3D1+to+log2%28600+%2F+75%29
                let distance = get_distance_in_meters(
                    new_location.latitude,
                    new_location.longitude,
                    p.latitude,
                    p.longitude,
                );
                if distance <= p.accuracy {
                    if f64::max(
                        new_location.accuracy * 2f64,
                        MINIMUM_PARK_LOCATION_ACCURACY_IN_METERS,
                    ) < p.accuracy
                    {
                        self.save_park_location(new_location);
                        self.send_debug_message(client, pico, EventType::ParkingUpdated)
                            .await;
                    }
                }
            }
        } else if self.cfg.detect_parking {
            if let Some(last_location) = last_location {
                if is_distance_big_enough(&new_location, &last_location) {
                    self.status.last_big_location_change = new_location.unix_timestamp_millis;
                } else if new_location.unix_timestamp_millis - self.status.last_big_location_change
                    > TWENTY_FIVE_MINUTES_IN_MILLIS as i64
                {
                    // Parking detected
                    self.save_park_location(new_location);
                    self.send_debug_message(client, pico, EventType::ParkingDetected)
                        .await;
                }
            } else {
                self.status.last_big_location_change = new_location.unix_timestamp_millis;
            }
        }

        store.save_status(&self.status).await;
    }

    async fn start_call<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
        phone_number: &String<30>,
    ) {
        if dial_number(client, pico, phone_number).await.is_ok() {
            self.active_call_deadline_ms =
                Some(pico.rtc_now_millis() + FIVE_MINUTES_IN_MILLIS as i64);
        }
    }

    async fn call_paired_phone<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &mut self,
        client: &mut T,
        pico: &mut U,
    ) {
        info!("Service: call paired phone='{}'", &self.cfg.phone_number);
        if !self.cfg.phone_number.is_empty() {
            let phone_number = self.cfg.phone_number.clone();
            self.start_call(client, pico, &phone_number).await;
        }
    }

    async fn send_debug_message<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &self,
        client: &mut T,
        pico: &mut U,
        event_type: EventType,
    ) {
        info!(
            "Service: send debug message dbg='{}' phone='{}' event_type='{}'",
            self.cfg.debug_alerts, &self.cfg.phone_number, event_type as i32
        );
        if self.cfg.debug_alerts && !self.cfg.phone_number.is_empty() {
            self.send_proto_status(client, pico, &self.cfg.phone_number, event_type)
                .await;
        }
    }

    fn build_status_update(&self, event_type: EventType) -> StatusUpdate {
        let car_location = self.status.location.as_ref().map(|l| CarLocation {
            position: Some(Position {
                latitude: l.latitude,
                longitude: l.longitude,
            }),
            accuracy: l.accuracy as f32,
            battery: self.status.battery,
            timestamp_ms: l.unix_timestamp_millis,
        });

        let park_location = self.status.park_location.as_ref().map(|l| ParkLocation {
            position: Some(Position {
                latitude: l.latitude,
                longitude: l.longitude,
            }),
            accuracy: l.accuracy as f32,
        });

        let cell_towers = self
            .last_cells
            .iter()
            .take(MAX_PROTO_CELL_TOWERS)
            .map(|c| CellTower {
                mcc: c.mcc as u32,
                mnc: c.mnc as u32,
                lac: c.lac as u32,
                cell_id: c.cell_id,
                signal_dbm: c.signal_dbm,
            })
            .collect();

        StatusUpdate {
            car_location,
            park_location,
            event_type: event_type as i32,
            service_enabled: Some(self.cfg.service_enabled),
            cell_towers,
            battery: Some(self.status.battery),
        }
    }

    async fn send_human_status<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &self,
        client: &mut T,
        pico: &mut U,
        phone_number: &String<30>,
    ) {
        let message = format_human_status(&self.build_status_update(EventType::Unspecified));
        if !message.is_empty() {
            send_sms(
                client,
                pico,
                phone_number,
                &truncate_to_heapless::<160>(message.as_str()),
            )
            .await;
        }
    }

    async fn send_proto_status<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &self,
        client: &mut T,
        pico: &mut U,
        phone_number: &String<30>,
        event_type: EventType,
    ) {
        let mut status = self.build_status_update(event_type);
        let mut event = ProtectorEvent {
            version: PROTOCOL_VERSION,
            payload: Some(Payload::Status(status.clone())),
        };
        // Trim trailing neighbor cell towers if needed so the encoded SMS fits in a single GSM-7 SMS.
        while encode_event(&event).len() > MAX_PROTO_SMS_CHARS && status.cell_towers.len() > 1 {
            status.cell_towers.pop();
            event.payload = Some(Payload::Status(status.clone()));
        }
        self.send_proto_event(client, pico, phone_number, &event)
            .await;
    }

    async fn send_proto_event<T: atat::asynch::AtatClient, U: crate::at::PicoHW>(
        &self,
        client: &mut T,
        pico: &mut U,
        phone_number: &String<30>,
        event: &ProtectorEvent,
    ) {
        let message = encode_event(event);
        if message.len() > 160 {
            info!(
                "Service: truncating SMS message from {} to 160 bytes",
                message.len()
            );
        }
        send_sms(
            client,
            pico,
            phone_number,
            &truncate_to_heapless::<160>(message.as_str()),
        )
        .await;
    }

    fn save_location(&mut self, location: Location) {
        self.status.location = Some(location);
    }

    fn save_park_location(&mut self, location: Location) {
        self.status.park_location = Some(Location {
            accuracy: f64::max(location.accuracy, MINIMUM_PARK_LOCATION_ACCURACY_IN_METERS),
            ..location
        });
    }

    fn clear_park_location(&mut self) {
        self.status.park_location = None;
    }
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::at::tests::{ClientMock, PicoMock};
    use crate::hexstr::encode_utf16_hex_string;
    use crate::store::tests::StoreMock;

    fn test_service() -> Service {
        Service::new(
            Configuration {
                phone_number: String::try_from("+36301234567").unwrap(),
                sms_password: String::try_from("12345").unwrap(),
                service_enabled: true,
                locator_poll_count: 1,
                check_period_seconds: 15 * 60,
                call_on_power: false,
                debug_alerts: true,
                battery_alerts: true,
                detect_parking: true,
                keep_n_sms: 20,
            },
            DeviceStatus {
                last_big_location_change: 0,
                location: None,
                park_location: None,
                battery: 1.0,
                last_battery_alert: 0,
            },
        )
    }

    fn cmgr_response(stat: &str, sender: &str, message: &str) -> alloc::string::String {
        let sender_hex: String<256> = encode_utf16_hex_string(sender.as_bytes()).unwrap();
        let msg_hex: String<640> = encode_utf16_hex_string(message.as_bytes()).unwrap();
        format!("+CMGR: \"{stat}\",\"{sender_hex}\",\"\",\"26/01/10,17:25:32+04\"\r\n{msg_hex}\r\n")
    }

    fn push_read_unread<'a>(client: &mut ClientMock<'a>, resp: &'a [u8]) {
        client.results.push_back(Ok(b"")); // AT+CSCS="UCS2"
        client.results.push_back(Ok(resp)); // AT+CMGR=<idx>,1
        client.results.push_back(Ok(resp)); // AT+CMGR=<idx> (mark-read)
    }

    fn push_sms_ok(client: &mut ClientMock<'_>) {
        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        // Exercise direct AT+CMGS fallback in service-layer tests; the verified
        // AT+CMGW -> AT+CMGR -> AT+CMSS -> AT+CMGD path is covered in sms::tests.
        client.results.push_back(Err(atat::InternalError::Error)); // AT+CMGW fails -> fallback
        client.results.push_back(Ok(b"")); // AT+CMGS
        client.results.push_back(Ok(b"+CMGS: 1")); // AtSMSData
    }

    fn push_no_prune(client: &mut ClientMock<'_>) {
        client
            .results
            .push_back(Ok(b"+CPMS: \"SM\",1,20,\"SM\",1,20,\"SM\",1,20\r\n"));
    }

    #[tokio::test]
    async fn test_handle_incoming_call_paired_answers() {
        let mut service = test_service();
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        let mut pico = PicoMock::default();

        let paired = String::<30>::try_from("+36301234567").unwrap();
        service
            .handle_incoming_call(&mut client, &mut pico, &paired)
            .await;

        assert_eq!(pico.sleep_calls.as_slice(), &[2000]);
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "ATA\r");
    }

    #[tokio::test]
    async fn test_handle_incoming_call_unknown_hangs_up() {
        let mut service = test_service();
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        let mut pico = PicoMock::default();

        let unknown = String::<30>::try_from("+36309999999").unwrap();
        service
            .handle_incoming_call(&mut client, &mut pico, &unknown)
            .await;

        assert!(pico.sleep_calls.is_empty());
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "ATH\r");
    }

    #[tokio::test]
    async fn test_update_battery_scales_and_rate_limits_alert() {
        let mut service = test_service();
        let mut client = ClientMock::default();
        let mut pico = PicoMock {
            uptime_millis: 946_684_800_000, // 2000-01-01 (unsynced RTC)
            ..Default::default()
        };
        let mut store = StoreMock::default();

        // Low battery with unsynced RTC must NOT send an alert (prevents reboot-loop SMS spam)
        // and must NOT overwrite `last_battery_alert`.
        client.results.push_back(Ok(b"+CBC: 0,20,3700\r\n"));
        service
            .update_battery(&mut client, &mut pico, &mut store)
            .await;
        assert!((service.status.battery - 0.20).abs() < 1e-6);
        assert_eq!(service.status.last_battery_alert, 0);
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "AT+CBC\r");

        // Once RTC is validly synced, low battery sends the alert and records timestamp.
        client.sent_commands.clear();
        pico.uptime_millis = 1_767_271_200_000; // 2026-01-01
        client.results.push_back(Ok(b"+CBC: 0,20,3700\r\n"));
        push_sms_ok(&mut client);
        service
            .update_battery(&mut client, &mut pico, &mut store)
            .await;

        assert!((service.status.battery - 0.20).abs() < 1e-6);
        assert_eq!(service.status.last_battery_alert, 1_767_271_200_000);
        assert_eq!(store.saved_statuses.len(), 2);
        assert_eq!(client.sent_commands.len(), 5);
        assert_eq!(client.sent_commands[4], "Battery alert 20.00 %!\x1a");

        // Second low-battery reading within 24 hours must not send another SMS.
        client.sent_commands.clear();
        pico.uptime_millis += 23 * 60 * 60 * 1000;
        client.results.push_back(Ok(b"+CBC: 0,15,3600\r\n"));
        service
            .update_battery(&mut client, &mut pico, &mut store)
            .await;

        assert!((service.status.battery - 0.15).abs() < 1e-6);
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "AT+CBC\r");

        // After 24 hours have elapsed, another low-battery alert is sent.
        client.sent_commands.clear();
        pico.uptime_millis += 60 * 60 * 1000 + 1;
        let expected_second_alert_ts = pico.uptime_millis;
        client.results.push_back(Ok(b"+CBC: 0,10,3500\r\n"));
        push_sms_ok(&mut client);
        service
            .update_battery(&mut client, &mut pico, &mut store)
            .await;

        assert!((service.status.battery - 0.10).abs() < 1e-6);
        assert_eq!(service.status.last_battery_alert, expected_second_alert_ts);
        assert_eq!(client.sent_commands.len(), 5);
        assert_eq!(client.sent_commands[4], "Battery alert 10.00 %!\x1a");
    }

    #[tokio::test]
    async fn test_handle_sms_syncs_unsynced_rtc_from_smsc_timestamp() {
        let mut service = test_service();
        let mut pico = PicoMock {
            uptime_millis: 946_684_800_000, // 2000-01-01 (unsynced)
            ..Default::default()
        };
        let mut store = StoreMock::default();

        let resp = cmgr_response("REC UNREAD", "+36301234567", "$tATA/service off/12345");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;

        // cmgr_response uses "26/01/10,17:25:32+04" -> 2026-01-10T16:25:32Z
        assert_eq!(pico.uptime_millis, 1_768_062_332_000);
        assert!(!service.cfg.service_enabled);
    }

    #[tokio::test]
    async fn test_handle_sms_wrong_password_and_extra_slash_ignored() {
        let mut service = test_service();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();

        for body in ["$tATA/service off/wrong", "$tATA/service off/12345/extra"] {
            let resp = cmgr_response("REC UNREAD", "+36301234567", body);
            let mut client = ClientMock::default();
            push_read_unread(&mut client, resp.as_bytes());
            push_no_prune(&mut client);
            service
                .handle_sms(&mut client, &mut pico, &mut store, 1)
                .await;
            assert!(service.cfg.service_enabled);
            assert_eq!(client.sent_commands.len(), 4);
        }
        assert!(store.saved_configs.is_empty());
    }

    #[tokio::test]
    async fn test_handle_sms_too_long_sender_does_not_panic() {
        let mut service = test_service();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();
        let long_sender = "+3630123456789012345678901234567890";
        let resp = cmgr_response("REC UNREAD", long_sender, "$tATA/service off/12345");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;
        assert!(service.cfg.service_enabled);
    }

    #[tokio::test]
    async fn test_handle_sms_service_and_park_commands() {
        let mut service = test_service();
        service.status.location = Some(Location {
            latitude: 47.0,
            longitude: 19.0,
            accuracy: 25.0,
            unix_timestamp_millis: 1_767_300_000_000,
        });
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();

        let off_resp = cmgr_response("REC UNREAD", "+36301234567", "$tATA/service off/12345");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, off_resp.as_bytes());
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;
        assert!(!service.cfg.service_enabled);
        assert_eq!(store.saved_configs.len(), 1);

        let park_on = cmgr_response("REC UNREAD", "+36301234567", "$tATA/park on/12345");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, park_on.as_bytes());
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 2)
            .await;
        let park = service.status.park_location.unwrap();
        assert_eq!(park.accuracy, MINIMUM_PARK_LOCATION_ACCURACY_IN_METERS);
        assert_eq!(store.saved_statuses.len(), 1);

        let park_off = cmgr_response("REC UNREAD", "+36301234567", "$tATA/park off/12345");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, park_off.as_bytes());
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 3)
            .await;
        assert!(service.status.park_location.is_none());
        assert_eq!(store.saved_statuses.len(), 2);
    }

    #[tokio::test]
    async fn test_handle_config_sms_updates_persists_and_replies_without_password() {
        let mut service = test_service();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();

        // Trailing slash omitted intentionally.
        let body = "$tATA/config/12345/phone:+36307654321/pass:98765/dbg:off/polls:180/checksecs:10800/bat:off/powercall:off/keepsms:5";
        let resp = cmgr_response("REC UNREAD", "+36301234567", body);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;

        assert_eq!(service.cfg.phone_number.as_str(), "+36307654321");
        assert_eq!(service.cfg.sms_password.as_str(), "98765");
        assert!(!service.cfg.debug_alerts);
        assert_eq!(service.cfg.locator_poll_count, 180);
        assert_eq!(service.cfg.check_period_seconds, 10800);
        assert!(!service.cfg.battery_alerts);
        assert!(!service.cfg.call_on_power);
        assert_eq!(service.cfg.keep_n_sms, 5);
        assert_eq!(store.saved_configs.len(), 1);

        let expected_reply = "phone:+36307654321\ndbg:off\npolls:180\nchecksecs:10800\nbat:off\npowercall:off\nkeepsms:5\nservice:on";
        assert!(!expected_reply.contains("98765"));
        assert_eq!(client.sent_commands[6], format!("{expected_reply}\x1a"));

        // Old password must now be rejected.
        let bad = cmgr_response("REC UNREAD", "+36301234567", "$tATA/config/12345/dbg:on/");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, bad.as_bytes());
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 2)
            .await;
        assert!(!service.cfg.debug_alerts);
        assert_eq!(client.sent_commands.len(), 4);
    }

    #[tokio::test]
    async fn test_handle_config_sms_rejects_atomically() {
        let mut service = test_service();
        let original = service.cfg.clone();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();

        for body in [
            "$tATA/config/12345/dbg:off/polls:301/",
            "$tATA/config/12345/parkdet:off/",
            "$tATA/config/12345/checksecs:10/",
            "$tATA/config/12345/checksecs:86401/",
            "$tATA/config/12345/phone:abc/",
            "$tATA/config/12345/",
        ] {
            let resp = cmgr_response("REC UNREAD", "+36301234567", body);
            let mut client = ClientMock::default();
            push_read_unread(&mut client, resp.as_bytes());
            push_sms_ok(&mut client);
            push_no_prune(&mut client);
            service
                .handle_sms(&mut client, &mut pico, &mut store, 1)
                .await;
            assert_eq!(service.cfg, original);
            assert!(store.saved_configs.is_empty());
            assert!(
                client
                    .sent_commands
                    .iter()
                    .any(|c| c.starts_with("AT+CMGS="))
            );
        }
    }

    #[tokio::test]
    async fn test_refresh_detects_parking_then_theft() {
        let mut service = test_service();
        let mut pico = PicoMock {
            uptime_millis: 1_767_300_000_000,
            ..Default::default()
        };
        let mut store = StoreMock::default();

        // 1. Initial fix at 2026-01-01 12:00:00
        let fix1 = b"+CGNSINF: 1,1,20260101120000.000,47.000000,19.000000,100.0,0.0,0.0,1,,1.0,2.0,1.0,,8,6,2,,40,5.0,5.0\r\n";
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(fix1));
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(b"")); // AT+CCLK write
        service.refresh(&mut client, &mut pico, &mut store).await;
        assert!(service.status.park_location.is_none());
        assert!(service.status.location.is_some());
        assert_eq!(store.saved_statuses.len(), 1);
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c == "AT+CCLK=\"26/01/01,12:00:00+00\"\r")
        );

        // 2. Stationary fix 30 minutes later -> detects parking and sends debug SMS
        let fix2 = b"+CGNSINF: 1,1,20260101123000.000,47.000000,19.000000,100.0,0.0,0.0,1,,1.0,2.0,1.0,,8,6,2,,40,5.0,5.0\r\n";
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(fix2));
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(b"")); // AT+CCLK write
        push_sms_ok(&mut client);
        service.refresh(&mut client, &mut pico, &mut store).await;
        assert_eq!(
            service.status.park_location.unwrap().accuracy,
            MINIMUM_PARK_LOCATION_ACCURACY_IN_METERS
        );
        assert_eq!(store.saved_statuses.len(), 2);
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("AT+CMGS="))
        );

        // 2b. ~330 m GPS drift stays inside the 500 m minimum park radius -> no theft alert
        let fix_drift = b"+CGNSINF: 1,1,20260101123500.000,47.003000,19.000000,100.0,0.0,0.0,1,,1.0,2.0,1.0,,8,6,2,,40,5.0,5.0\r\n";
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(fix_drift));
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(b"")); // AT+CCLK write
        service.refresh(&mut client, &mut pico, &mut store).await;
        assert!(service.status.park_location.is_some());
        assert_eq!(store.saved_statuses.len(), 3);
        assert!(
            !client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("ATD") || c.starts_with("AT+CMGS="))
        );

        // 3. Large move -> sends theft debug SMS, clears park location, starts non-blocking call
        let fix3 = b"+CGNSINF: 1,1,20260101124000.000,47.050000,19.050000,100.0,50.0,0.0,1,,1.0,2.0,1.0,,8,6,2,,40,5.0,5.0\r\n";
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(fix3));
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(b"")); // AT+CCLK write
        push_sms_ok(&mut client);
        client.results.push_back(Ok(b"")); // ATD
        service.refresh(&mut client, &mut pico, &mut store).await;

        assert!(service.status.park_location.is_none());
        assert_eq!(store.saved_statuses.len(), 4);
        assert_eq!(service.status.last_big_location_change, 1_767_271_200_000);
        assert!(service.active_call_deadline_ms().is_some());
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("AT+CMGS="))
        );
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("ATD+36301234567"))
        );
        assert!(!client.sent_commands.iter().any(|c| c == "AT+CHUP;\r"));

        // Timeout hangs up and clears active call state.
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"")); // AT+CHUP;
        service.handle_call_timeout(&mut client, &mut pico).await;
        assert!(service.active_call_deadline_ms().is_none());
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "AT+CHUP;\r");
    }

    #[tokio::test]
    async fn test_handle_call_ended_clears_deadline() {
        let mut service = test_service();
        let mut pico = PicoMock {
            uptime_millis: 1_767_271_200_000,
            ..Default::default()
        };
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"")); // ATD
        service.call_paired_phone(&mut client, &mut pico).await;
        assert_eq!(
            service.active_call_deadline_ms(),
            Some(1_767_271_200_000 + FIVE_MINUTES_IN_MILLIS as i64)
        );

        // Remote hangup URC clears deadline without sending AT+CHUP;.
        service.handle_call_ended();
        assert!(service.active_call_deadline_ms().is_none());
        let mut client = ClientMock::default();
        service.handle_call_timeout(&mut client, &mut pico).await;
        assert!(client.sent_commands.is_empty());
    }

    #[tokio::test]
    async fn test_refresh_falls_back_to_ceng_cells_when_gps_has_no_fix() {
        let mut service = test_service();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();
        let mut client = ClientMock::default();
        // GPS returns no fix
        client.results.push_back(Ok(b"")); // AT+CGNSPWR=1
        client
            .results
            .push_back(Ok(b"+CGNSINF: 1,0,,,,,,,,,,,,,,,,,,,"));
        client.results.push_back(Ok(b"")); // AT+CGNSPWR=0
        // Fallback queries AT+CENG (no GPRS)
        client.results.push_back(Ok(b"")); // AT+CENG=3
        client.results.push_back(Ok(
            b"+CENG: 3,0\r\n+CENG: 0,216,30,1a2b,3c4d,12,40\r\n+CENG: 1,216,30,1a2b,3c4e,15,32\r\n",
        ));
        client.results.push_back(Ok(b"")); // AT+CENG=0

        service.refresh(&mut client, &mut pico, &mut store).await;

        assert!(service.status.location.is_none());
        assert_eq!(service.last_cells.len(), 2);
        assert_eq!(service.last_cells[0].lac, 0x1a2b);
        assert_eq!(service.last_cells[0].cell_id, 0x3c4d);
        assert_eq!(service.last_cells[0].signal_dbm, -73);

        let status = service.build_status_update(EventType::Unspecified);
        assert_eq!(status.cell_towers.len(), 2);
        assert_eq!(status.cell_towers[0].mcc, 216);
        assert_eq!(status.cell_towers[0].mnc, 30);
        assert_eq!(status.cell_towers[0].lac, 0x1a2b);
        assert_eq!(status.cell_towers[0].cell_id, 0x3c4d);
        assert_eq!(status.cell_towers[0].signal_dbm, -73);
        assert_eq!(status.battery, Some(1.0));
        assert!(store.saved_statuses.is_empty());

        // Subsequent GPS fix clears stale cell fallback list.
        let fix = b"+CGNSINF: 1,1,20260101120000.000,47.000000,19.000000,100.0,0.0,0.0,1,,1.0,2.0,1.0,,8,6,2,,40,5.0,5.0\r\n";
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(fix));
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(b"")); // AT+CCLK write
        service.refresh(&mut client, &mut pico, &mut store).await;
        assert!(service.status.location.is_some());
        assert!(service.last_cells.is_empty());
    }

    #[tokio::test]
    async fn test_send_proto_status_caps_cell_towers_within_single_sms() {
        use crate::protocol::decode_event;

        let mut service = test_service();
        service.status.location = Some(Location {
            latitude: 47.497912,
            longitude: 19.040235,
            accuracy: 25.0,
            unix_timestamp_millis: 1_767_271_200_000,
        });
        for i in 0..6u32 {
            let _ = service.last_cells.push(CellInfo {
                mcc: 216,
                mnc: 25,
                lac: 0x0cef,
                cell_id: 0x206a + i,
                signal_dbm: -85 - i as i32,
            });
        }

        let mut client = ClientMock::default();
        push_sms_ok(&mut client);
        let mut pico = PicoMock::default();
        let to = String::<30>::try_from("+36301234567").unwrap();
        service
            .send_proto_status(&mut client, &mut pico, &to, EventType::Unspecified)
            .await;

        assert_eq!(client.sent_commands.len(), 4);
        assert_eq!(client.sent_commands[0], "AT+CSCS=\"IRA\"\r");
        // GSM-7 body + Ctrl-Z must stay <= 161 bytes (160 chars).
        assert!(
            client.sent_commands[3].len() <= MAX_PROTO_SMS_CHARS + 1,
            "AtSMSData len {} exceeds {}",
            client.sent_commands[3].len(),
            MAX_PROTO_SMS_CHARS + 1
        );
        let body = client.sent_commands[3].strip_suffix('\x1a').unwrap();
        let event = decode_event(body).unwrap();
        let Some(Payload::Status(st)) = event.payload else {
            panic!("expected Status payload");
        };
        assert!(!st.cell_towers.is_empty());
        assert!(st.cell_towers.len() <= MAX_PROTO_CELL_TOWERS);
        assert_eq!(st.cell_towers[0].cell_id, 0x206a);
    }

    #[tokio::test]
    async fn test_handle_proto_get_and_set_config() {
        use crate::protocol::{TataCommand, encode_command};

        let mut service = test_service();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();

        // get_config replies with public DeviceConfig (no password field).
        let get_cmd = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "12345".to_string(),
            action: Some(Action::GetConfig(true)),
        });
        let resp = cmgr_response("REC UNREAD", "+36301234567", &get_cmd);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("AT+CMGS="))
        );

        // set_config updates atomically and saves to store.
        let set_cmd = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "12345".to_string(),
            action: Some(Action::SetConfig(ConfigUpdate {
                phone_number: Some("+36307654321".to_string()),
                sms_password: Some("98765".to_string()),
                locator_poll_count: Some(15),
                check_period_seconds: Some(300),
                call_on_power: Some(false),
                debug_alerts: Some(false),
                battery_alerts: Some(false),
                detect_parking: Some(false),
                keep_n_sms: Some(5),
            })),
        });
        let resp = cmgr_response("REC UNREAD", "+36301234567", &set_cmd);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 2)
            .await;
        assert_eq!(service.cfg.phone_number.as_str(), "+36307654321");
        assert_eq!(service.cfg.sms_password.as_str(), "98765");
        assert_eq!(service.cfg.locator_poll_count, 15);
        assert_eq!(service.cfg.check_period_seconds, 300);
        assert!(!service.cfg.call_on_power);
        assert!(!service.cfg.debug_alerts);
        assert!(!service.cfg.battery_alerts);
        assert!(!service.cfg.detect_parking);
        assert_eq!(service.cfg.keep_n_sms, 5);
        assert_eq!(store.saved_configs.len(), 1);

        // Invalid set_config leaves configuration untouched and sends ConfigError reply.
        let bad_cmd = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "98765".to_string(),
            action: Some(Action::SetConfig(ConfigUpdate {
                debug_alerts: Some(true),
                locator_poll_count: Some(301),
                ..Default::default()
            })),
        });
        let resp = cmgr_response("REC UNREAD", "+36301234567", &bad_cmd);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 3)
            .await;
        assert!(!service.cfg.debug_alerts);
        assert_eq!(service.cfg.locator_poll_count, 15);
        assert_eq!(store.saved_configs.len(), 1);
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("AT+CMGS="))
        );
    }

    #[tokio::test]
    async fn test_handle_proto_park_and_service_reply_with_status() {
        use crate::protocol::{TataCommand, encode_command};

        let mut service = test_service();
        service.status.location = Some(Location {
            latitude: 47.0,
            longitude: 19.0,
            accuracy: 25.0,
            unix_timestamp_millis: 1_767_300_000_000,
        });
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();

        let park_cmd = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "12345".to_string(),
            action: Some(Action::SetPark(true)),
        });
        let resp = cmgr_response("REC UNREAD", "+36301234567", &park_cmd);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;
        assert!(service.status.park_location.is_some());
        assert_eq!(store.saved_statuses.len(), 1);
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("AT+CMGS="))
        );

        let clear_park_cmd = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "12345".to_string(),
            action: Some(Action::SetPark(false)),
        });
        let resp = cmgr_response("REC UNREAD", "+36301234567", &clear_park_cmd);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 2)
            .await;
        assert!(service.status.park_location.is_none());
        assert_eq!(store.saved_statuses.len(), 2);
        let sms_payload = client
            .sent_commands
            .iter()
            .find_map(|c| c.strip_suffix('\x1a'))
            .expect("expected SMS payload");
        let decoded = crate::protocol::decode_event(sms_payload).expect("valid ProtectorEvent");
        match decoded.payload {
            Some(Payload::Status(status)) => {
                assert!(status.car_location.is_some());
                assert!(status.park_location.is_none());
                assert_eq!(status.service_enabled, Some(true));
            }
            other => panic!("expected Status payload, got {:?}", other),
        }

        let svc_cmd = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "12345".to_string(),
            action: Some(Action::SetService(false)),
        });
        let resp = cmgr_response("REC UNREAD", "+36301234567", &svc_cmd);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);

        service
            .handle_sms(&mut client, &mut pico, &mut store, 3)
            .await;
        assert!(!service.cfg.service_enabled);
        assert_eq!(store.saved_configs.len(), 1);
        assert!(
            client
                .sent_commands
                .iter()
                .any(|c| c.starts_with("AT+CMGS="))
        );
    }

    #[tokio::test]
    async fn test_empty_phone_number_is_valid_state() {
        use crate::protocol::{TataCommand, encode_command};

        let mut service = test_service();
        service.cfg.phone_number = String::new();
        let mut pico = PicoMock {
            uptime_millis: 4 * 60 * 60 * 1000,
            ..Default::default()
        };
        let mut store = StoreMock::default();

        // Withheld/empty caller ID must hang up, never auto-answer when phone_number is empty.
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        let empty_caller = String::<30>::new();
        service
            .handle_incoming_call(&mut client, &mut pico, &empty_caller)
            .await;
        assert!(pico.sleep_calls.is_empty());
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "ATH\r");

        // Low battery must not attempt to send an SMS when phone_number is empty.
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"+CBC: 0,15,3600\r\n"));
        service
            .update_battery(&mut client, &mut pico, &mut store)
            .await;
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "AT+CBC\r");
        assert_eq!(service.status.last_battery_alert, 0);

        // Boot/theft call and debug SMS must be no-ops when phone_number is empty.
        let mut client = ClientMock::default();
        service.call_paired_phone(&mut client, &mut pico).await;
        service
            .send_debug_message(&mut client, &mut pico, EventType::ParkingDetected)
            .await;
        assert!(client.sent_commands.is_empty());

        // Setting then clearing phone_number via human SMS config is valid.
        let set_resp = cmgr_response(
            "REC UNREAD",
            "+36301234567",
            "$tATA/config/12345/phone:+36309999999/",
        );
        let mut client = ClientMock::default();
        push_read_unread(&mut client, set_resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 1)
            .await;
        assert_eq!(service.cfg.phone_number.as_str(), "+36309999999");

        let clear_resp = cmgr_response("REC UNREAD", "+36301234567", "$tATA/config/12345/phone:/");
        let mut client = ClientMock::default();
        push_read_unread(&mut client, clear_resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 2)
            .await;
        assert!(service.cfg.phone_number.is_empty());

        // Clearing phone_number via Protobuf SetConfig is also valid.
        service.cfg.phone_number = String::try_from("+36309999999").unwrap();
        let clear_proto = encode_command(&TataCommand {
            version: PROTOCOL_VERSION,
            password: "12345".to_string(),
            action: Some(Action::SetConfig(ConfigUpdate {
                phone_number: Some(alloc::string::String::new()),
                ..Default::default()
            })),
        });
        let proto_resp = cmgr_response("REC UNREAD", "+36301234567", &clear_proto);
        let mut client = ClientMock::default();
        push_read_unread(&mut client, proto_resp.as_bytes());
        push_sms_ok(&mut client);
        push_no_prune(&mut client);
        service
            .handle_sms(&mut client, &mut pico, &mut store, 3)
            .await;
        assert!(service.cfg.phone_number.is_empty());
    }

    #[tokio::test]
    async fn test_handle_charging_started_calls_with_cooldown_and_guards() {
        let mut service = test_service();
        service.cfg.call_on_power = true;
        let mut pico = PicoMock {
            uptime_millis: 1_767_271_200_000,
            ..Default::default()
        };

        // First VBUS rise dials paired phone and records cooldown timestamp.
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"")); // ATD
        service
            .handle_charging_started(&mut client, &mut pico, 10_000)
            .await;
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "ATD+36301234567,i;\r");
        assert!(service.active_call_deadline_ms().is_some());

        // While a call is active, another VBUS rise must not redial.
        let mut client = ClientMock::default();
        service
            .handle_charging_started(&mut client, &mut pico, 100_000)
            .await;
        assert!(client.sent_commands.is_empty());

        // Even after call ends, VBUS rise within 60 s cooldown must not redial.
        service.handle_call_ended();
        let mut client = ClientMock::default();
        service
            .handle_charging_started(&mut client, &mut pico, 10_000 + CHARGE_CALL_COOLDOWN_MS - 1)
            .await;
        assert!(client.sent_commands.is_empty());

        // After cooldown expires, VBUS rise dials again.
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b"")); // ATD
        service
            .handle_charging_started(&mut client, &mut pico, 10_000 + CHARGE_CALL_COOLDOWN_MS)
            .await;
        assert_eq!(client.sent_commands.len(), 1);
        assert_eq!(client.sent_commands[0], "ATD+36301234567,i;\r");

        // Disabled call_on_power suppresses charge-start call.
        service.handle_call_ended();
        service.cfg.call_on_power = false;
        let mut client = ClientMock::default();
        service
            .handle_charging_started(&mut client, &mut pico, 200_000)
            .await;
        assert!(client.sent_commands.is_empty());
    }

    #[tokio::test]
    async fn test_process_unread_sms_sweeps_multiple_and_prunes_once() {
        let mut service = test_service();
        service.status.location = Some(Location {
            latitude: 47.4979,
            longitude: 19.0402,
            accuracy: 10.0,
            unix_timestamp_millis: 1_767_271_200_000,
        });
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();
        let mut client = ClientMock::default();

        // list_unread_sms_indices: IRA -> AT+CMGL="REC UNREAD",1
        client.results.push_back(Ok(b""));
        client.results.push_back(Ok(
            b"+CMGL: 20,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/28,15:58:40+04\"\r\n$tATA/service off/12345\r\n+CMGL: 21,\"REC UNREAD\",\"+36301234567\",\"\",\"26/12/28,15:59:41+04\"\r\n$tATA/park on/12345\r\n",
        ));
        // handle_sms_inner(20) -> UCS2 + AT+CMGR=20,1 + mark-read AT+CMGR=20
        let sms20 = cmgr_response("REC UNREAD", "+36301234567", "$tATA/service off/12345");
        push_read_unread(&mut client, sms20.as_bytes());
        // handle_sms_inner(21) -> UCS2 + AT+CMGR=21,1 + mark-read AT+CMGR=21
        let sms21 = cmgr_response("REC UNREAD", "+36301234567", "$tATA/park on/12345");
        push_read_unread(&mut client, sms21.as_bytes());
        // Single prune_old_sms at the end
        push_no_prune(&mut client);

        let processed = service
            .process_unread_sms(&mut client, &mut pico, &mut store)
            .await;
        assert_eq!(processed, 2);
        assert!(!service.cfg.service_enabled);
        assert!(service.status.park_location.is_some());
        assert_eq!(store.saved_configs.len(), 1);
        assert_eq!(store.saved_statuses.len(), 1);
        assert_eq!(client.sent_commands.back().unwrap(), "AT+CPMS?\r");
    }

    #[tokio::test]
    async fn test_process_unread_sms_noop_when_empty() {
        let mut service = test_service();
        let mut pico = PicoMock::default();
        let mut store = StoreMock::default();
        let mut client = ClientMock::default();

        client.results.push_back(Ok(b"")); // AT+CSCS="IRA"
        client.results.push_back(Ok(b"")); // AT+CMGL="REC UNREAD",1 (empty)

        let processed = service
            .process_unread_sms(&mut client, &mut pico, &mut store)
            .await;
        assert_eq!(processed, 0);
        // Must not call AT+CPMS? when no unread messages were processed.
        assert_eq!(client.sent_commands.len(), 2);
    }

    #[tokio::test]
    async fn test_handle_ring_without_clip_recovers_caller_via_clcc() {
        let mut service = test_service();
        let mut pico = PicoMock::default();

        // Paired caller recovered via AT+CLCC -> answers after 2 s.
        let mut client = ClientMock::default();
        client
            .results
            .push_back(Ok(b"+CLCC: 1,1,4,0,0,\"+36301234567\",145,\"\"\r\n"));
        client.results.push_back(Ok(b"")); // ATA
        service
            .handle_ring_without_clip(&mut client, &mut pico)
            .await;
        assert_eq!(pico.sleep_calls.as_slice(), &[2000]);
        assert_eq!(client.sent_commands[0], "AT+CLCC\r");
        assert_eq!(client.sent_commands[1], "ATA\r");

        // Unknown caller recovered via AT+CLCC -> hangs up immediately.
        let mut client = ClientMock::default();
        client
            .results
            .push_back(Ok(b"+CLCC: 1,1,4,0,0,\"+36309999999\",145,\"\"\r\n"));
        client.results.push_back(Ok(b"")); // ATH
        service
            .handle_ring_without_clip(&mut client, &mut pico)
            .await;
        assert_eq!(client.sent_commands[0], "AT+CLCC\r");
        assert_eq!(client.sent_commands[1], "ATH\r");

        // No incoming call in AT+CLCC (e.g. already active or ended) -> no-op.
        let mut client = ClientMock::default();
        client.results.push_back(Ok(b""));
        service
            .handle_ring_without_clip(&mut client, &mut pico)
            .await;
        assert_eq!(client.sent_commands.len(), 1);
    }
}
