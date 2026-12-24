// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

/// The kernel only resizes the heap in these steps.
const STEP: u64 = 0x20_0000;
/// What the loader asks for when the kernel does not say how much memory is free.
const FALLBACK: u64 = 0x2000_0000;
/// What the system needs to record the gameplay of an application.
const RECORDING: u64 = 0x600_0000;

/// The memory of the process, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUse {
    pub total: u64,
    pub used: u64,
}

/// The settings in `hbloader` that limit the heap of programs that run as an applet. Zero is unset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapSettings {
    pub applet_heap_size: u64,
    pub applet_heap_reservation_size: u64,
}

impl MemoryUse {
    /// The size of the heap for programs. `recording` tells that the system records the gameplay.
    pub fn heap_size(self, recording: bool, applet: Option<HeapSettings>) -> u64 {
        let free = self.total.saturating_sub(self.used).saturating_sub(STEP);
        let mut size = match free & !(STEP - 1) {
            0 => FALLBACK,
            size => size,
        };
        if recording && size > RECORDING {
            size -= RECORDING;
        }
        let Some(settings) = applet else {
            return size;
        };
        // A value too large to round is above every limit.
        let round_up = |value: u64| value.checked_next_multiple_of(STEP).unwrap_or(u64::MAX);
        if settings.applet_heap_size != 0 {
            size.min(round_up(settings.applet_heap_size))
        } else {
            match round_up(settings.applet_heap_reservation_size) {
                reservation if reservation < size => size - reservation,
                _ => size,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMORY: MemoryUse = MemoryUse {
        total: 0x1C00_0000,
        used: 0x12_3000,
    };

    fn applet(applet_heap_size: u64, applet_heap_reservation_size: u64) -> Option<HeapSettings> {
        Some(HeapSettings {
            applet_heap_size,
            applet_heap_reservation_size,
        })
    }

    #[test]
    fn takes_whole_steps_of_the_free_memory() {
        assert_eq!(MEMORY.heap_size(false, None), 0x1BC0_0000);
        let exact = MemoryUse {
            used: STEP,
            ..MEMORY
        };
        assert_eq!(exact.heap_size(false, None), 0x1BC0_0000);
    }

    #[test]
    fn asks_for_a_fixed_size_without_free_memory() {
        assert_eq!(MemoryUse::default().heap_size(false, None), FALLBACK);
        let full = MemoryUse {
            total: STEP * 2,
            used: STEP,
        };
        assert_eq!(full.heap_size(false, None), FALLBACK);
        let overdrawn = MemoryUse { total: 1, used: 2 };
        assert_eq!(overdrawn.heap_size(true, None), FALLBACK - RECORDING);
    }

    #[test]
    fn leaves_room_for_recording() {
        assert_eq!(MEMORY.heap_size(true, None), 0x15C0_0000);
        let small = MemoryUse {
            total: RECORDING + STEP,
            used: 0,
        };
        assert_eq!(small.heap_size(true, None), RECORDING);
    }

    #[test]
    fn follows_the_settings_for_applets() {
        assert_eq!(MEMORY.heap_size(false, applet(0, 0)), 0x1BC0_0000);
        assert_eq!(MEMORY.heap_size(false, applet(0x860_0001, 0)), 0x880_0000);
        assert_eq!(MEMORY.heap_size(false, applet(u64::MAX, 0)), 0x1BC0_0000);
        assert_eq!(MEMORY.heap_size(false, applet(0, 0x860_0000)), 0x1360_0000);
        assert_eq!(MEMORY.heap_size(false, applet(0, 0x4000_0000)), 0x1BC0_0000);
        // The size wins over the reservation.
        assert_eq!(MEMORY.heap_size(false, applet(STEP, STEP)), STEP);
    }
}
