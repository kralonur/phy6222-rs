//! Hardware key matrix scanner (KSCAN) with up to 11 rows × 12 columns,
//! hardware debounce interval, ghost-key filtering, and blocking or async
//! event reporting.
//!
//! Only the chip's dedicated KSCAN row and column pins are accepted at compile
//! time via [`RowPin`] and [`ColPin`].

use crate::gpio::{AnyPin, Pin, Pull, SealedPin};
use crate::interrupt::typelevel::{Binding, Handler, Interrupt as TypeInterrupt};
use crate::interrupt::{Interrupt, InterruptExt, Priority};
use crate::pac::kscan::vals::Sense as PacSense;
use crate::{Peri, pac, peripherals};
use core::cell::Cell;
use core::future::poll_fn;
use core::marker::PhantomData;
use core::task::{Poll, Waker};
use critical_section::Mutex;
use embassy_hal_internal::drop::OnDrop;

/// Maximum number of hardware keyscan rows (`0..=10`).
pub const MAX_ROWS: usize = 11;
/// Maximum number of hardware keyscan columns (`0..=11`).
pub const MAX_COLS: usize = 12;

/// Key press active polarity.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Sense {
    /// Pressed key pulls the row high.
    High,
    /// Pressed key pulls the row low (standard active-low matrix with pull-ups).
    #[default]
    Low,
}

impl Sense {
    const fn to_pac(self) -> PacSense {
        match self {
            Self::High => PacSense::High,
            Self::Low => PacSense::Low,
        }
    }
}

/// Key transition type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum KeyEventKind {
    /// Key was released.
    Released,
    /// Key was pressed.
    Pressed,
}

/// A single key press or release event in the matrix.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct KeyEvent {
    /// Hardware row index (`0..11`).
    pub row: u8,
    /// Hardware column index (`0..12`).
    pub col: u8,
    /// Press or release transition.
    pub kind: KeyEventKind,
}

/// Keyscan configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Hardware scan/debounce interval register value (typically `20..=80`).
    pub interval: u8,
    /// Key press electrical sense polarity.
    pub sense: Sense,
    /// Ignore simultaneous multi-key presses in hardware.
    pub ignore_multi_key: bool,
    /// Filter 3-corner rectangle ghost keys in software.
    pub ghost_filter: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval: 50,
            sense: Sense::Low,
            ignore_multi_key: false,
            ghost_filter: true,
        }
    }
}

/// Snapshot of the full 11 × 12 hardware key matrix.
///
/// Bit `row` of `cols[col]` is set when key `(row, col)` is pressed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct MatrixState {
    /// Per-column 11-bit row bitmasks (`cols[0..12]`).
    pub cols: [u16; MAX_COLS],
}

impl MatrixState {
    /// Empty matrix (no keys pressed).
    pub const fn empty() -> Self {
        Self { cols: [0; MAX_COLS] }
    }

    /// Decodes the 6 hardware `MKC` registers (two 16-bit columns each).
    pub const fn from_mkc(mkc: [u32; 6]) -> Self {
        let mut cols = [0u16; MAX_COLS];
        let mask = (1u16 << MAX_ROWS) - 1;
        let mut i = 0;
        while i < 6 {
            cols[i * 2] = (mkc[i] as u16) & mask;
            cols[i * 2 + 1] = ((mkc[i] >> 16) as u16) & mask;
            i += 1;
        }
        Self { cols }
    }

    /// Returns `true` if `(row, col)` is currently pressed.
    pub const fn is_pressed(&self, row: u8, col: u8) -> bool {
        let (r, c) = (row as usize, col as usize);
        if r >= MAX_ROWS || c >= MAX_COLS {
            return false;
        }
        (self.cols[c] & (1u16 << r)) != 0
    }

    /// Clears ghosted bits where two columns share two or more pressed rows
    /// (the classic 3-key matrix rectangle without per-key diodes).
    pub fn remove_ghost_keys(&mut self) {
        let mut ghost_mask = [0u16; MAX_COLS];
        for i in 0..MAX_COLS {
            for j in (i + 1)..MAX_COLS {
                let shared = self.cols[i] & self.cols[j];
                if shared.count_ones() >= 2 {
                    ghost_mask[i] |= shared;
                    ghost_mask[j] |= shared;
                }
            }
        }
        for c in 0..MAX_COLS {
            self.cols[c] &= !ghost_mask[c];
        }
    }

    /// Writes press/release transitions from `self` to `next` into `out` and
    /// returns the number of events written (up to `out.len()`).
    pub fn diff(&self, next: &Self, out: &mut [KeyEvent]) -> usize {
        let mut count = 0;
        for col in 0..MAX_COLS {
            let changed = self.cols[col] ^ next.cols[col];
            if changed == 0 {
                continue;
            }
            for row in 0..MAX_ROWS {
                let bit = 1u16 << row;
                if changed & bit != 0 {
                    if count >= out.len() {
                        return count;
                    }
                    out[count] = KeyEvent {
                        row: row as u8,
                        col: col as u8,
                        kind: if next.cols[col] & bit != 0 {
                            KeyEventKind::Pressed
                        } else {
                            KeyEventKind::Released
                        },
                    };
                    count += 1;
                }
            }
        }
        count
    }
}

pub(crate) trait SealedRowPin {
    const ROW: u8;
}

pub(crate) trait SealedColPin {
    const COL: u8;
}

/// A GPIO pin wired to a hardware KSCAN row input.
#[allow(private_bounds)]
pub trait RowPin: Pin + SealedRowPin {}

/// A GPIO pin wired to a hardware KSCAN column output.
#[allow(private_bounds)]
pub trait ColPin: Pin + SealedColPin {}

macro_rules! kscan_rows {
    ($($pin:ident => $row:expr;)*) => {$(
        impl SealedRowPin for peripherals::$pin {
            const ROW: u8 = $row;
        }
        impl RowPin for peripherals::$pin {}
    )*};
}

macro_rules! kscan_cols {
    ($($pin:ident => $col:expr;)*) => {$(
        impl SealedColPin for peripherals::$pin {
            const COL: u8 = $col;
        }
        impl ColPin for peripherals::$pin {}
    )*};
}

// SDK kscan.h KSCAN_ROW_GPIO[11] / KSCAN_COL_GPIO[12].
kscan_rows! {
    P0 => 0;
    P2 => 1;
    P15 => 2;
    P25 => 3;
    P10 => 4;
    P18 => 5;
    P23 => 6;
    P32 => 7;
    P34 => 8;
    P27 => 9;
    P7 => 10;
}

kscan_cols! {
    P1 => 0;
    P3 => 1;
    P14 => 2;
    P24 => 3;
    P9 => 4;
    P20 => 5;
    P33 => 6;
    P31 => 7;
    P26 => 8;
    P17 => 9;
    P16 => 10;
    P11 => 11;
}

/// Type-erased KSCAN row pin with its hardware row index (`0..11`).
pub struct AnyRowPin<'d> {
    pin: Peri<'d, AnyPin>,
    row: u8,
}

impl<'d> AnyRowPin<'d> {
    /// Wraps a KSCAN-capable row pin.
    pub fn new<P: RowPin>(pin: Peri<'d, P>) -> Self {
        Self {
            pin: pin.into(),
            row: P::ROW,
        }
    }

    /// Returns the hardware row index (`0..11`).
    pub const fn row(&self) -> u8 {
        self.row
    }
}

/// Type-erased KSCAN column pin with its hardware column index (`0..12`).
pub struct AnyColPin<'d> {
    pin: Peri<'d, AnyPin>,
    col: u8,
}

impl<'d> AnyColPin<'d> {
    /// Wraps a KSCAN-capable column pin.
    pub fn new<P: ColPin>(pin: Peri<'d, P>) -> Self {
        Self {
            pin: pin.into(),
            col: P::COL,
        }
    }

    /// Returns the hardware column index (`0..12`).
    pub const fn col(&self) -> u8 {
        self.col
    }
}

/// Blocking mode marker for [`Kscan`].
pub struct Blocking;
/// Async (interrupt-driven) mode marker for [`Kscan`].
pub struct Async;

struct IrqState {
    pending: Mutex<Cell<Option<MatrixState>>>,
    waker: Mutex<Cell<Option<Waker>>>,
}

impl IrqState {
    const fn new() -> Self {
        Self {
            pending: Mutex::new(Cell::new(None)),
            waker: Mutex::new(Cell::new(None)),
        }
    }

    fn reset(&self) {
        let waker = critical_section::with(|cs| {
            self.pending.borrow(cs).set(None);
            self.waker.borrow(cs).take()
        });
        drop(waker);
    }

    fn publish(&self, state: MatrixState) -> Option<Waker> {
        critical_section::with(|cs| {
            self.pending.borrow(cs).set(Some(state));
            self.waker.borrow(cs).take()
        })
    }
}

static IRQ_STATE: IrqState = IrqState::new();

/// KSCAN interrupt handler for [`Kscan::new_async`]; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler {
    _p: (),
}

impl Handler<crate::interrupt::typelevel::KSCAN> for InterruptHandler {
    unsafe fn on_interrupt() {
        let state = read_hw_matrix();
        if let Some(waker) = IRQ_STATE.publish(state) {
            waker.wake();
        }
    }
}

fn read_hw_matrix() -> MatrixState {
    let k = pac::KSCAN;
    let mut raw = [0u32; 6];
    for (i, slot) in raw.iter_mut().enumerate() {
        *slot = k.mkc(i).read().0;
    }
    MatrixState::from_mkc(raw)
}

/// Hardware key matrix scanner driver.
pub struct Kscan<'d, const R: usize, const C: usize, M = Blocking> {
    _p: Peri<'d, peripherals::KSCAN>,
    rows: [AnyRowPin<'d>; R],
    cols: [AnyColPin<'d>; C],
    ghost_filter: bool,
    last: MatrixState,
    _mode: PhantomData<M>,
}

impl<'d, const R: usize, const C: usize> Kscan<'d, R, C, Blocking> {
    /// Initializes KSCAN in polled mode with the given row and column pins.
    pub fn new(
        p: Peri<'d, peripherals::KSCAN>,
        rows: [AnyRowPin<'d>; R],
        cols: [AnyColPin<'d>; C],
        config: Config,
    ) -> Self {
        Self::init_inner(p, rows, cols, config, false)
    }
}

impl<'d, const R: usize, const C: usize> Kscan<'d, R, C, Async> {
    /// Initializes KSCAN with its NVIC interrupt bound for async scanning.
    pub fn new_async(
        p: Peri<'d, peripherals::KSCAN>,
        _irq: impl Binding<crate::interrupt::typelevel::KSCAN, InterruptHandler> + 'd,
        rows: [AnyRowPin<'d>; R],
        cols: [AnyColPin<'d>; C],
        config: Config,
    ) -> Self {
        Self::init_inner(p, rows, cols, config, true)
    }

    /// Waits asynchronously for the next hardware scan interrupt and returns
    /// the scanned matrix state (with ghost filtering applied if configured).
    pub async fn wait_matrix(&mut self) -> MatrixState {
        let _cleanup = OnDrop::new(|| drop(critical_section::with(|cs| IRQ_STATE.waker.borrow(cs).take())));
        let mut next = poll_fn(|cx| {
            critical_section::with(|cs| {
                if let Some(m) = IRQ_STATE.pending.borrow(cs).take() {
                    Poll::Ready(m)
                } else {
                    let slot = IRQ_STATE.waker.borrow(cs);
                    slot.set(Some(match slot.take() {
                        Some(old) if old.will_wake(cx.waker()) => old,
                        _ => cx.waker().clone(),
                    }));
                    Poll::Pending
                }
            })
        })
        .await;
        if self.ghost_filter {
            next.remove_ghost_keys();
        }
        next
    }

    /// Waits asynchronously until at least one key changes state, writing the
    /// events into `out` and returning the count.
    pub async fn wait_events(&mut self, out: &mut [KeyEvent]) -> usize {
        if out.is_empty() {
            return 0;
        }
        loop {
            let next = self.wait_matrix().await;
            let n = self.last.diff(&next, out);
            self.last = next;
            if n > 0 {
                return n;
            }
        }
    }
}

impl<'d, const R: usize, const C: usize, M> Kscan<'d, R, C, M> {
    fn init_inner(
        p: Peri<'d, peripherals::KSCAN>,
        rows: [AnyRowPin<'d>; R],
        cols: [AnyColPin<'d>; C],
        config: Config,
        enable_irq: bool,
    ) -> Self {
        Interrupt::KSCAN.disable();
        critical_section::with(|_| {
            pac::PCR.sw_clk1().modify(|w| w.set_kscan(true));
            pac::PCR.sw_reset2().modify(|w| w.set_kscan(false));
            pac::PCR.sw_reset2().modify(|w| w.set_kscan(true));
        });

        let k = pac::KSCAN;
        k.ctrl0().write_value(Default::default());
        k.mk_in_en().write_value(Default::default());
        pac::IOMUX.keyscan_in_en().modify(|w| *w &= !((1u32 << MAX_ROWS) - 1));
        pac::IOMUX.keyscan_out_en().modify(|w| *w &= !((1u32 << MAX_COLS) - 1));

        let pull = match config.sense {
            Sense::Low => Pull::UpStrong,
            Sense::High => Pull::Down,
        };

        let mut row_mask = 0u32;
        for r in &rows {
            r.pin.set_as_gpio();
            r.pin.set_pull(pull);
            row_mask |= 1u32 << r.row;
        }
        let mut col_mask = 0u32;
        for c in &cols {
            c.pin.set_as_gpio();
            c.pin.set_pull(pull);
            col_mask |= 1u32 << c.col;
        }

        pac::IOMUX.keyscan_in_en().modify(|w| *w |= row_mask);
        pac::IOMUX.keyscan_out_en().modify(|w| *w |= col_mask);
        k.mk_in_en().write(|w| {
            for r in &rows {
                w.set_row_enable(usize::from(r.row), true);
            }
        });

        IRQ_STATE.reset();
        if enable_irq {
            crate::interrupt::typelevel::KSCAN::set_priority(Priority::P2);
            crate::interrupt::typelevel::KSCAN::unpend();
            unsafe { crate::interrupt::typelevel::KSCAN::enable() };
        }

        k.ctrl0().write(|w| {
            for c in &cols {
                w.set_column_enable(usize::from(c.col), true);
            }
            w.set_ignore_multiple_keys(config.ignore_multi_key);
            w.set_sense(config.sense.to_pac());
            w.set_interval(config.interval);
            w.set_interrupt_enable(enable_irq);
            w.set_enable(true);
        });

        Self {
            _p: p,
            rows,
            cols,
            ghost_filter: config.ghost_filter,
            last: MatrixState::empty(),
            _mode: PhantomData,
        }
    }

    /// Reads the current hardware key matrix state (with ghost filtering if enabled).
    pub fn read_matrix(&self) -> MatrixState {
        let mut m = read_hw_matrix();
        if self.ghost_filter {
            m.remove_ghost_keys();
        }
        m
    }

    /// Polls the hardware matrix, updates internal state, and writes any
    /// press/release transitions into `out`.
    pub fn poll_events(&mut self, out: &mut [KeyEvent]) -> usize {
        let next = self.read_matrix();
        let n = self.last.diff(&next, out);
        self.last = next;
        n
    }
}

impl<const R: usize, const C: usize, M> Drop for Kscan<'_, R, C, M> {
    fn drop(&mut self) {
        Interrupt::KSCAN.disable();
        let k = pac::KSCAN;
        k.ctrl0().write_value(Default::default());
        k.mk_in_en().write_value(Default::default());
        pac::IOMUX.keyscan_in_en().modify(|w| *w &= !((1u32 << MAX_ROWS) - 1));
        pac::IOMUX.keyscan_out_en().modify(|w| *w &= !((1u32 << MAX_COLS) - 1));
        for r in &self.rows {
            r.pin.set_pull(Pull::None);
        }
        for c in &self.cols {
            c.pin.set_pull(Pull::None);
        }
        Interrupt::KSCAN.unpend();
        IRQ_STATE.reset();
        critical_section::with(|_| pac::PCR.sw_clk1().modify(|w| w.set_kscan(false)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_mkc_registers_into_12_columns() {
        let mkc = [
            0x0002_0001, // col0: row 0, col1: row 1
            0x0400_0008, // col2: row 3, col3: row 10
            0xFFFF_0000, // col5: masked to 11 rows (0x07FF)
            0,
            0,
            0x0001_0000, // col11: row 0
        ];
        let m = MatrixState::from_mkc(mkc);
        assert!(m.is_pressed(0, 0));
        assert!(m.is_pressed(1, 1));
        assert!(m.is_pressed(3, 2));
        assert!(m.is_pressed(10, 3));
        assert_eq!(m.cols[5], 0x07FF);
        assert!(m.is_pressed(0, 11));
        assert!(!m.is_pressed(11, 5));
        assert!(!m.is_pressed(0, 12));
    }

    #[test]
    fn ghost_filter_clears_rectangles_but_preserves_valid_pairs() {
        // Two keys in different rows/cols: no ghosting.
        let mut ok = MatrixState::empty();
        ok.cols[0] = (1 << 0) | (1 << 2);
        ok.cols[1] = 1 << 0; // only 1 shared row -> valid
        ok.remove_ghost_keys();
        assert!(ok.is_pressed(0, 0));
        assert!(ok.is_pressed(2, 0));
        assert!(ok.is_pressed(0, 1));

        // 4-corner ghost rectangle across cols 1 and 4, rows 2 and 5 + unrelated key at (row 0, col 1).
        let mut ghost = MatrixState::empty();
        ghost.cols[1] = (1 << 0) | (1 << 2) | (1 << 5);
        ghost.cols[4] = (1 << 2) | (1 << 5);
        ghost.remove_ghost_keys();
        assert!(ghost.is_pressed(0, 1)); // unrelated key preserved
        assert!(!ghost.is_pressed(2, 1));
        assert!(!ghost.is_pressed(5, 1));
        assert!(!ghost.is_pressed(2, 4));
        assert!(!ghost.is_pressed(5, 4));
    }

    #[test]
    fn diff_emits_presses_and_releases_bounded_by_output_slice() {
        let mut prev = MatrixState::empty();
        prev.cols[0] = 1 << 1;
        let mut next = MatrixState::empty();
        next.cols[0] = 1 << 2;
        next.cols[3] = 1 << 0;

        let mut events = [KeyEvent {
            row: 0,
            col: 0,
            kind: KeyEventKind::Released,
        }; 4];
        let n = prev.diff(&next, &mut events);
        assert_eq!(n, 3);
        assert_eq!(
            events[..3],
            [
                KeyEvent {
                    row: 1,
                    col: 0,
                    kind: KeyEventKind::Released
                },
                KeyEvent {
                    row: 2,
                    col: 0,
                    kind: KeyEventKind::Pressed
                },
                KeyEvent {
                    row: 0,
                    col: 3,
                    kind: KeyEventKind::Pressed
                },
            ]
        );

        // Truncates cleanly if buffer is smaller than event count.
        let mut small = [events[0]; 1];
        assert_eq!(prev.diff(&next, &mut small), 1);
    }
}
