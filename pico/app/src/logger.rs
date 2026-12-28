//! Dual `defmt` global logger outputting encoded `defmt` frames to both:
//! - SEGGER RTT (`_SEGGER_RTT`), compatible with `probe-rs run` / `probe-rs attach`
//! - USB CDC-ACM (`/dev/ttyACM0`), decoded on the host with `defmt-print`

use core::cell::UnsafeCell;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use embassy_futures::join::join;
use embassy_futures::select::select;
use embassy_rp::Peri;
use embassy_rp::interrupt::typelevel::Binding;
use embassy_rp::peripherals::USB;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_usb::class::cdc_acm::{CdcAcmClass, State as CdcAcmState};
use embassy_usb::{Builder, Config as UsbConfig};

// ---------------------------------------------------------------------------
// SEGGER RTT control block & up-channel (matches `defmt-rtt` layout)
// ---------------------------------------------------------------------------

const RTT_BUF_SIZE: usize = 4096;
const MODE_MASK: u32 = 0b11;
const MODE_NON_BLOCKING_TRIM: u32 = 1;
const MODE_BLOCK_IF_FULL: u32 = 2;

#[repr(C)]
struct RttChannel {
    name: *const u8,
    buffer: *mut u8,
    size: u32,
    write: AtomicU32,
    read: AtomicU32,
    flags: AtomicU32,
}

impl RttChannel {
    /// Writes bytes to the RTT up-channel without ever spin-blocking inside `defmt`'s global
    /// critical section (blocking would lock out `UART0_IRQ` and overflow the 32-byte PL011 RX
    /// FIFO at 115200 baud). When a debugger is attached, bytes exceeding the 4 KiB ring's free
    /// space are trimmed cleanly rather than overwriting unread host data.
    fn write_all(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let write = self.write.load(Ordering::Acquire) as usize;
        if self.host_is_connected() {
            let read = self.read.load(Ordering::Relaxed) as usize;
            let available = rtt_available(read, write);
            if available > 0 {
                self.write_impl(bytes, write, available);
            }
        } else {
            // No debugger attached: overwrite ring so the latest 4 KiB are always available
            // if a probe attaches later.
            let mut rem = bytes;
            let mut cursor = write;
            while !rem.is_empty() {
                let n = self.write_impl(rem, cursor, RTT_BUF_SIZE);
                cursor = (cursor + n) % RTT_BUF_SIZE;
                rem = &rem[n..];
            }
        }
    }

    fn write_impl(&self, bytes: &[u8], cursor: usize, available: usize) -> usize {
        let len = bytes.len().min(available);
        unsafe {
            self.copy_wrapping(&bytes[..len], cursor);
        }
        self.write.store(
            (cursor.wrapping_add(len) % RTT_BUF_SIZE) as u32,
            Ordering::Release,
        );
        len
    }

    unsafe fn copy_wrapping(&self, bytes: &[u8], cursor: usize) {
        if cursor + bytes.len() > RTT_BUF_SIZE {
            let pivot = RTT_BUF_SIZE - cursor;
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), self.buffer.add(cursor), pivot);
                ptr::copy_nonoverlapping(
                    bytes.as_ptr().add(pivot),
                    self.buffer,
                    bytes.len() - pivot,
                );
            }
        } else {
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), self.buffer.add(cursor), bytes.len());
            }
        }
    }

    fn flush(&self) {
        if !self.host_is_connected() {
            return;
        }
        while self.read.load(Ordering::Relaxed) != self.write.load(Ordering::Relaxed) {}
    }

    fn host_is_connected(&self) -> bool {
        (self.flags.load(Ordering::Relaxed) & MODE_MASK) == MODE_BLOCK_IF_FULL
    }
}

const fn rtt_available(read: usize, write: usize) -> usize {
    if read > write {
        read - write - 1
    } else {
        RTT_BUF_SIZE - write - 1 + read
    }
}

#[repr(C)]
struct RttHeader {
    id: [u8; 16],
    max_up_channels: u32,
    max_down_channels: u32,
    up_channel: RttChannel,
}

unsafe impl Sync for RttHeader {}

struct RttBuffer {
    inner: UnsafeCell<[u8; RTT_BUF_SIZE]>,
}

impl RttBuffer {
    const fn new() -> Self {
        Self {
            inner: UnsafeCell::new([0; RTT_BUF_SIZE]),
        }
    }

    const fn get(&self) -> *mut u8 {
        self.inner.get() as *mut u8
    }
}

unsafe impl Sync for RttBuffer {}

#[unsafe(link_section = ".uninit.defmt-rtt.BUFFER")]
static RTT_BUFFER: RttBuffer = RttBuffer::new();

#[unsafe(link_section = ".data.defmt-rtt.NAME")]
static RTT_NAME: [u8; 6] = *b"defmt\0";

#[unsafe(no_mangle)]
static _SEGGER_RTT: RttHeader = RttHeader {
    id: *b"SEGGER RTT\0\0\0\0\0\0",
    max_up_channels: 1,
    max_down_channels: 0,
    up_channel: RttChannel {
        name: RTT_NAME.as_ptr(),
        buffer: RTT_BUFFER.get(),
        size: RTT_BUF_SIZE as u32,
        write: AtomicU32::new(0),
        read: AtomicU32::new(0),
        flags: AtomicU32::new(MODE_NON_BLOCKING_TRIM),
    },
};

// ---------------------------------------------------------------------------
// Frame-atomic ring buffer for USB CDC-ACM defmt streaming
// ---------------------------------------------------------------------------

const USB_BUF_SIZE: usize = 4096;
const USB_BUF_MASK: usize = USB_BUF_SIZE - 1;
const _: () = assert!(USB_BUF_SIZE.is_power_of_two());

const MAX_PACKET_SIZE: usize = 64;

struct UsbRing {
    buf: [u8; USB_BUF_SIZE],
    read: usize,
    write: usize,
    stage: usize,
    overflowed: bool,
}

impl UsbRing {
    const fn new() -> Self {
        Self {
            buf: [0; USB_BUF_SIZE],
            read: 0,
            write: 0,
            stage: 0,
            overflowed: false,
        }
    }

    fn start_frame(&mut self) {
        self.stage = self.write;
        self.overflowed = false;
    }

    fn stage_bytes(&mut self, bytes: &[u8]) {
        if self.overflowed || bytes.is_empty() {
            return;
        }
        let available = self
            .read
            .wrapping_add(USB_BUF_SIZE)
            .wrapping_sub(self.stage)
            .wrapping_sub(1)
            & USB_BUF_MASK;
        if bytes.len() > available {
            self.overflowed = true;
            return;
        }
        let first = (USB_BUF_SIZE - self.stage).min(bytes.len());
        self.buf[self.stage..self.stage + first].copy_from_slice(&bytes[..first]);
        if first < bytes.len() {
            let rest = bytes.len() - first;
            self.buf[..rest].copy_from_slice(&bytes[first..]);
        }
        self.stage = (self.stage + bytes.len()) & USB_BUF_MASK;
    }

    fn commit_frame(&mut self) -> bool {
        if !self.overflowed && self.stage != self.write {
            self.write = self.stage;
            true
        } else {
            false
        }
    }

    fn pop_chunk(&mut self, out: &mut [u8]) -> usize {
        let available = self
            .write
            .wrapping_add(USB_BUF_SIZE)
            .wrapping_sub(self.read)
            & USB_BUF_MASK;
        let len = available.min(out.len());
        if len == 0 {
            return 0;
        }
        let first = (USB_BUF_SIZE - self.read).min(len);
        out[..first].copy_from_slice(&self.buf[self.read..self.read + first]);
        if first < len {
            let rest = len - first;
            out[first..len].copy_from_slice(&self.buf[..rest]);
        }
        self.read = (self.read + len) & USB_BUF_MASK;
        len
    }
}

struct UsbRingCell(UnsafeCell<UsbRing>);
unsafe impl Sync for UsbRingCell {}

static USB_RING: UsbRingCell = UsbRingCell(UnsafeCell::new(UsbRing::new()));
static USB_SIGNAL: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static USB_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_usb_active(active: bool) {
    USB_ACTIVE.store(active, Ordering::Release);
    if !active {
        critical_section::with(|_| unsafe {
            let ring = &mut *USB_RING.0.get();
            ring.read = ring.write;
            ring.stage = ring.write;
            ring.overflowed = false;
        });
    }
}

fn pop_usb_chunk(out: &mut [u8]) -> usize {
    critical_section::with(|_| {
        // SAFETY: Both `Logger` (acquire..release) and `pop_usb_chunk` access `USB_RING`
        // exclusively inside a critical section.
        unsafe { (&mut *USB_RING.0.get()).pop_chunk(out) }
    })
}

// ---------------------------------------------------------------------------
// Global `defmt` logger teeing encoded frames to RTT + USB ring buffer
// ---------------------------------------------------------------------------

#[defmt::global_logger]
struct Logger;

struct DualEncoder {
    taken: AtomicBool,
    staging_usb: UnsafeCell<bool>,
    cs_restore: UnsafeCell<critical_section::RestoreState>,
    encoder: UnsafeCell<defmt::Encoder>,
}

unsafe impl Sync for DualEncoder {}

impl DualEncoder {
    const fn new() -> Self {
        Self {
            taken: AtomicBool::new(false),
            staging_usb: UnsafeCell::new(false),
            cs_restore: UnsafeCell::new(critical_section::RestoreState::invalid()),
            encoder: UnsafeCell::new(defmt::Encoder::new()),
        }
    }

    fn acquire(&self) {
        let restore = unsafe { critical_section::acquire() };

        if self.taken.load(Ordering::Relaxed) {
            panic!("defmt logger taken reentrantly");
        }
        self.taken.store(true, Ordering::Relaxed);

        let stage_usb = USB_ACTIVE.load(Ordering::Acquire);
        unsafe {
            self.cs_restore.get().write(restore);
            self.staging_usb.get().write(stage_usb);
            let ring = &mut *USB_RING.0.get();
            if stage_usb {
                ring.start_frame();
            }

            let encoder = &mut *self.encoder.get();
            encoder.start_frame(|b| {
                _SEGGER_RTT.up_channel.write_all(b);
                if stage_usb {
                    ring.stage_bytes(b);
                }
            });
        }
    }

    unsafe fn write(&self, bytes: &[u8]) {
        unsafe {
            let stage_usb = *self.staging_usb.get();
            let ring = &mut *USB_RING.0.get();
            let encoder = &mut *self.encoder.get();
            encoder.write(bytes, |b| {
                _SEGGER_RTT.up_channel.write_all(b);
                if stage_usb {
                    ring.stage_bytes(b);
                }
            });
        }
    }

    unsafe fn flush(&self) {
        _SEGGER_RTT.up_channel.flush();
    }

    unsafe fn release(&self) {
        if !self.taken.load(Ordering::Relaxed) {
            panic!("defmt release out of context");
        }

        let committed = unsafe {
            let stage_usb = *self.staging_usb.get();
            let ring = &mut *USB_RING.0.get();
            let encoder = &mut *self.encoder.get();
            encoder.end_frame(|b| {
                _SEGGER_RTT.up_channel.write_all(b);
                if stage_usb {
                    ring.stage_bytes(b);
                }
            });
            let committed = if stage_usb {
                ring.commit_frame()
            } else {
                false
            };
            let restore = self.cs_restore.get().read();
            self.taken.store(false, Ordering::Relaxed);
            critical_section::release(restore);
            committed
        };

        if committed {
            USB_SIGNAL.signal(());
        }
    }
}

static ENCODER: DualEncoder = DualEncoder::new();

unsafe impl defmt::Logger for Logger {
    fn acquire() {
        ENCODER.acquire();
    }

    unsafe fn flush() {
        unsafe { ENCODER.flush() };
    }

    unsafe fn release() {
        unsafe { ENCODER.release() };
    }

    unsafe fn write(bytes: &[u8]) {
        unsafe { ENCODER.write(bytes) };
    }
}

// ---------------------------------------------------------------------------
// USB CDC-ACM runner (RP2040 / RP2350), dynamically gated on VBUS
// ---------------------------------------------------------------------------

/// Runs the USB CDC-ACM device and `defmt` log streamer until cancelled (e.g. when VBUS drops).
pub async fn run_usb_cdc<'d>(
    usb_peripheral: Peri<'d, USB>,
    irq: impl Binding<embassy_rp::interrupt::typelevel::USBCTRL_IRQ, InterruptHandler<USB>>,
) -> ! {
    let driver = Driver::new(usb_peripheral, irq);

    let mut config = UsbConfig::new(0xc0de, 0xcafe);
    config.manufacturer = Some("tATA");
    config.product = Some("tATA Pico defmt logger");
    config.serial_number = Some("tATA-pico");
    config.max_power = 100;
    config.max_packet_size_0 = MAX_PACKET_SIZE as u8;
    config.device_class = 0xEF;
    config.device_sub_class = 0x02;
    config.device_protocol = 0x01;
    config.composite_with_iads = true;

    let mut config_desc = [0u8; 256];
    let mut bos_desc = [0u8; 256];
    let mut control_buf = [0u8; 64];
    let mut cdc_state = CdcAcmState::new();

    let mut builder = Builder::new(
        driver,
        config,
        &mut config_desc,
        &mut bos_desc,
        &mut [],
        &mut control_buf,
    );

    let class = CdcAcmClass::new(&mut builder, &mut cdc_state, MAX_PACKET_SIZE as u16);
    let mut usb = builder.build();

    let (mut tx, mut rx, control) = class.split_with_control();

    let tx_fut = async {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        loop {
            tx.wait_connection().await;
            while !control.dtr() {
                control.control_changed().await;
            }
            let mut need_zlp = false;
            loop {
                if !control.dtr() {
                    break;
                }
                let n = pop_usb_chunk(&mut buf);
                if n == 0 {
                    if need_zlp {
                        if tx.write_packet(&[]).await.is_err() {
                            break;
                        }
                        need_zlp = false;
                    }
                    select(USB_SIGNAL.wait(), control.control_changed()).await;
                    continue;
                }
                if tx.write_packet(&buf[..n]).await.is_err() {
                    break;
                }
                need_zlp = n == MAX_PACKET_SIZE;
            }
        }
    };

    let rx_fut = async {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        loop {
            rx.wait_connection().await;
            while rx.read_packet(&mut buf).await.is_ok() {}
        }
    };

    join(usb.run(), join(tx_fut, rx_fut)).await;
    unreachable!()
}
